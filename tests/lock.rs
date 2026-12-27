//! The lock that keeps two processes from migrating at the same time: `lock_test.go` of Go, the
//! integration test and the unit tests, on real databases. SQLite has no lock.

mod support;

use std::io::{self, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustpackx_migration::{Error, Migration, Migrator, Result, Schema};
use support::Kind;
use support::migrations::{
    ADD_BIO, AddBio, CREATE_POSTS, CREATE_USERS, CreatePosts, CreateUsers, Sql, register, rows, sql,
};
use support::server::{self, Server};

on_own_database!(postgres Postgres, mysql MySql: {
    concurrent_up_runs_each_migration_once,
    every_operation_waits_for_the_lock,
    lock_is_free_after_a_failure,
    lock_is_free_when_the_future_is_dropped,
    lock_is_held_until_the_end,
    lock_timeout,
    lost_lock_is_logged_and_not_returned,
    needs_two_connections,
    refresh_keeps_the_lock,
    release_after_the_session_ended,
    tables_have_their_own_lock,
});

/// Counts how often the migration runs, and makes it slow.
struct Counted<M> {
    migration: M,
    runs: Arc<AtomicUsize>,
    delay: Duration,
}

impl<M: Migration> Migration for Counted<M> {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(self.delay).await;
        self.migration.up(s).await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        self.migration.down(s).await
    }
}

/// How many sessions of this database have a lock of the migrator.
async fn locks(t: &mut Server) -> i64 {
    let sql = match t.kind {
        Kind::Postgres => {
            "SELECT COUNT(*) FROM pg_locks WHERE locktype = 'advisory' AND granted \
             AND database = (SELECT oid FROM pg_database WHERE datname = current_database())"
        }
        _ => {
            "SELECT CAST(IS_USED_LOCK(CONCAT(DATABASE(), ':go-migration:migrations')) IS NOT NULL \
             AS SIGNED)"
        }
    };
    t.db.number(sql).await
}

/// SQL that ends the session with the lock, and so releases the lock.
fn end_session(kind: Kind) -> Sql {
    match kind {
        Kind::Postgres => sql(
            &[
                "SELECT pg_terminate_backend(pid) FROM pg_locks WHERE locktype = 'advisory' \
               AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
            ],
            &[],
        ),
        _ => sql(
            &[
                "SET @session = IS_USED_LOCK(CONCAT(DATABASE(), ':go-migration:migrations'))",
                "SET @kill = CONCAT('KILL ', @session)",
                "PREPARE kill_it FROM @kill",
                "EXECUTE kill_it",
            ],
            &[],
        ),
    }
}

/// Go: `TestConcurrentUpAppliesEachMigrationOnce`.
async fn concurrent_up_runs_each_migration_once(t: &mut Server) {
    const INSERT_ADMIN: &str = "20240101000010_insert_admin_user";
    let runs: [Arc<AtomicUsize>; 4] = Default::default();
    let migrator = |pool: rustpackx_migration::Db| {
        let mut m = Migrator::new(pool);
        let slow = Duration::from_millis(300);
        let none = Duration::ZERO;
        let counted = |index: usize, delay| (runs[index].clone(), delay);
        let insert = "INSERT INTO users (name, email) VALUES ('admin', 'admin@example.com')";
        macro_rules! add {
            ($name:expr, $migration:expr, $index:expr, $delay:expr) => {
                let (runs, delay) = counted($index, $delay);
                let migration = $migration;
                m.register(
                    $name,
                    Counted {
                        migration,
                        runs,
                        delay,
                    },
                )
                .expect($name);
            };
        }
        add!(CREATE_USERS, CreateUsers, 0, slow);
        add!(CREATE_POSTS, CreatePosts, 1, none);
        add!(ADD_BIO, AddBio, 2, none);
        add!(INSERT_ADMIN, sql(&[insert], &[]), 3, none);
        m
    };
    let (one, two) = (migrator(t.pool.clone()), migrator(t.peer(2).await));
    let results = tokio::join!(one.up(), two.up());
    results.0.expect("the first process");
    results.1.expect("the second process");

    for runs in &runs {
        assert_eq!(runs.load(Ordering::SeqCst), 1);
    }
    let all = [CREATE_USERS, CREATE_POSTS, ADD_BIO, INSERT_ADMIN].map(|name| (name, 1));
    assert_eq!(t.tracked().await, rows(&all));
    assert_eq!(t.db.number("SELECT COUNT(*) FROM users").await, 1);
}

/// Go: `TestLockTimeout`, `TestLock_TimeoutSingleAttempt` and `TestLock_AcquiredAfterRetry`.
async fn lock_timeout(t: &mut Server) {
    let lock = t.migrator().lock().await.expect("the lock");
    let peer = t.peer(2).await;
    let waiter = |timeout: u64| {
        let timeout = Duration::from_millis(timeout);
        let mut m = Migrator::new(peer.clone()).with_lock_timeout(timeout);
        register(&mut m, &[CREATE_USERS]);
        m
    };

    let start = Instant::now();
    let error = waiter(500).up().await.expect_err("the lock is taken");
    let waited = start.elapsed();
    assert!(waited >= Duration::from_millis(500), "{waited:?}");
    let expected = "could not acquire migration lock within 500ms (lock \
                    \"go-migration:migrations\" is held by another process)";
    assert_eq!(error.to_string(), expected);
    assert!(matches!(error, Error::LockTimeout { .. }), "{error:?}");
    assert!(!t.has_table("migrations").await && !t.has_table("users").await);

    // Zero tries it once.
    let start = Instant::now();
    let error = waiter(0).up().await.expect_err("the lock is taken");
    assert!(matches!(error, Error::LockTimeout { .. }), "{error:?}");
    assert!(start.elapsed() < Duration::from_millis(400));

    // `status` does not need the lock.
    let status = waiter(0).status().await.expect("status");
    assert!(status.len() == 1 && !status[0].applied);

    // The lock is released while the other one waits.
    let waiting = waiter(20_000);
    let release = async {
        tokio::time::sleep(Duration::from_millis(350)).await;
        lock.release().await
    };
    let (up, released) = tokio::join!(waiting.up(), release);
    released.expect("release");
    up.expect("up after the release");
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
}

/// Go: `TestUp_AcquiresLockBeforeTrackingTableDDL`, `TestFresh_AcquiresLockBeforeDropping`.
async fn every_operation_waits_for_the_lock(t: &mut Server) {
    let mut m = Migrator::new(t.peer(2).await).with_lock_timeout(Duration::ZERO);
    register(&mut m, &[CREATE_USERS]);
    let lock = t.migrator().lock().await.expect("the lock");
    t.db.execute("CREATE TABLE keep_me (id INTEGER)").await;
    for (operation, result) in [
        ("install", m.install().await),
        ("up", m.up().await),
        ("rollback", m.rollback(0).await),
        ("reset", m.reset().await),
        ("refresh", m.refresh().await),
        ("fresh", m.fresh().await),
    ] {
        let waited = matches!(result, Err(Error::LockTimeout { .. }));
        assert!(waited, "{operation}: {result:?}");
    }
    assert!(t.has_table("keep_me").await && !t.has_table("migrations").await);

    m = m.without_lock();
    m.up().await.expect("up without the lock");
    lock.release().await.expect("release");
}

/// The lock is there in every migration of a `fresh` and a `refresh`, and gone afterwards.
async fn lock_is_held_until_the_end(t: &mut Server) {
    let watcher = Arc::new(tokio::sync::Mutex::new(
        Server::connect(t.kind, &t.name).await,
    ));
    let held: Arc<Mutex<Vec<bool>>> = Arc::default();
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS, CREATE_POSTS]);
    let (kind, name) = (t.kind, t.name.clone());
    let seen = held.clone();
    m.before_migrate(move |_, _| {
        let (watcher, seen, name) = (watcher.clone(), seen.clone(), name.clone());
        async move {
            // Another process tries to take it.
            let key = "go-migration:migrations";
            let sql = match kind {
                Kind::Postgres => format!(
                    "SELECT CASE WHEN pg_try_advisory_lock(hashtext('{key}')) THEN 1 ELSE 0 END::bigint"
                ),
                _ => format!("SELECT GET_LOCK('{name}:{key}', 0)"),
            };
            let taken = watcher.lock().await.number(&sql).await == 0;
            seen.lock().expect("no panic").push(taken);
            Ok(())
        }
    });
    m.up().await.expect("up");
    m.refresh().await.expect("refresh");
    m.fresh().await.expect("fresh");
    assert_eq!(*held.lock().expect("no panic"), [true; 8]);
    assert_eq!(locks(t).await, 0);
}

/// Go: `TestRefresh_HoldsOneLockAcrossBothPhases`. Another process waits for the lock from the
/// first migration on, and gets it as soon as it is free.
async fn refresh_keeps_the_lock(t: &mut Server) {
    let events: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    m.up().await.expect("up");

    let other = Arc::new(Mutex::new(Some(Server::connect(t.kind, &t.name).await)));
    let wait_for_lock = match t.kind {
        Kind::Postgres => "SELECT pg_advisory_lock(hashtext('go-migration:migrations'))",
        _ => "SELECT GET_LOCK(CONCAT(DATABASE(), ':go-migration:migrations'), 20)",
    };
    let (task, finished) = tokio::sync::oneshot::channel();
    let task = Arc::new(Mutex::new(Some(task)));
    let ran = events.clone();
    m.before_migrate(move |_, direction| {
        ran.lock().expect("no panic").push(direction.to_string());
        if let Some(mut other) = other.lock().expect("no panic").take() {
            let ran = ran.clone();
            let waiting = tokio::spawn(async move {
                other.execute(wait_for_lock).await;
                ran.lock().expect("no panic").push("other".to_owned());
            });
            let task = task.lock().expect("no panic").take();
            task.expect("one time").send(waiting).expect("the test");
        }
        async {
            // Until the other process waits.
            tokio::time::sleep(Duration::from_millis(300)).await;
            Ok(())
        }
    });
    m.refresh().await.expect("refresh");
    finished.await.expect("a task").await.expect("the lock");
    assert_eq!(*events.lock().expect("no panic"), ["down", "up", "other"]);
}

/// Go: `TestLockRequiresTwoConnections`, `TestLock_WithoutLockRunsNoQueries`.
async fn needs_two_connections(t: &mut Server) {
    let single = t.peer(1).await;
    let mut m = Migrator::new(single.clone());
    register(&mut m, &[CREATE_USERS, CREATE_POSTS]);
    let error = m.up().await.expect_err("the pool has one connection");
    assert!(matches!(error, Error::PoolTooSmall), "{error:?}");
    assert!(!t.has_table("migrations").await);

    // One connection is enough for everything without the lock.
    let mut m = Migrator::new(single).without_lock();
    register(&mut m, &[CREATE_USERS, CREATE_POSTS]);
    m.up().await.expect("up");
    m.fresh().await.expect("fresh");
    m.refresh().await.expect("refresh");
    m.rollback(1).await.expect("rollback");
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
}

/// Go: `TestUp_ReleasesLockOnFailure`.
async fn lock_is_free_after_a_failure(t: &mut Server) {
    let mut m = t.migrator();
    m.register("20260101000000_fails", sql(&["DROP TABLE missing"], &[]))
        .expect("register");
    m.up().await.expect_err("there is no such table");
    assert_eq!(locks(t).await, 0);
}

/// Go: `TestLock_ContextCancelled`. In Rust a future is cancelled when it is dropped.
async fn lock_is_free_when_the_future_is_dropped(t: &mut Server) {
    let runs = Arc::new(AtomicUsize::new(0));
    let mut m = t.migrator();
    let slow = Counted {
        migration: CreateUsers,
        runs: runs.clone(),
        delay: Duration::from_secs(60),
    };
    m.register(CREATE_USERS, slow).expect("register");
    let cancelled = tokio::time::timeout(Duration::from_millis(700), m.up()).await;
    assert!(cancelled.is_err() && runs.load(Ordering::SeqCst) == 1);

    // The connection is closed in the background.
    let mut other = Migrator::new(t.peer(2).await).with_lock_timeout(Duration::from_secs(10));
    register(&mut other, &[CREATE_USERS]);
    other
        .up()
        .await
        .expect("up after the other one was cancelled");

    // The same for a lock that is not released.
    drop(t.migrator().lock().await.expect("the lock"));
    let lock = other.lock().await.expect("the lock again");
    lock.release().await.expect("release");
}

/// What `tracing` wrote.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("no panic").write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Log {
    /// Catches what this thread logs, for as long as the guard exists.
    fn start() -> (Self, tracing::subscriber::DefaultGuard) {
        let log = Self::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::ERROR)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        (log, tracing::subscriber::set_default(subscriber))
    }

    /// The lines of this library.
    fn lines(&self) -> Vec<String> {
        let text = String::from_utf8(self.0.lock().expect("no panic").clone());
        let text = text.expect("a text");
        let ours = text
            .lines()
            .filter(|line| line.contains("rustpackx_migration"));
        ours.map(str::to_owned).collect()
    }
}

/// Go: `TestUp_UnlockFailureIsLoggedNotReturned`.
async fn lost_lock_is_logged_and_not_returned(t: &mut Server) {
    let (log, _guard) = Log::start();
    let mut m = t.migrator();
    m.register("20260101000000_end_session", end_session(t.kind))
        .expect("register");
    m.up().await.expect("the migration itself worked");
    assert_eq!(t.tracked().await.len(), 1);
    let lines = log.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let expected = "ERROR rustpackx_migration::migrator: migration lock: release \
                    \"go-migration:migrations\": ";
    assert!(lines[0].contains(expected), "{lines:?}");
}

/// Go: `TestLock_UnlockFailureDiscardsConnection`.
async fn release_after_the_session_ended(t: &mut Server) {
    let m = t.migrator();
    let lock = m.lock().await.expect("the lock");
    let mut end = Migrator::new(t.peer(2).await).without_lock();
    end.register("20260101000000_end_session", end_session(t.kind))
        .expect("register");
    end.up().await.expect("end the session");
    let error = lock.release().await.expect_err("the session is gone");
    assert!(matches!(error, Error::Lock { .. }), "{error:?}");

    // The pool does not have the broken connection.
    let lock = m.lock().await.expect("the lock again");
    lock.release().await.expect("release");
}

/// Go: `TestAfterHookError_IsLogged`.
#[tokio::test]
async fn after_hook_error_is_logged() {
    let (log, _guard) = Log::start();
    let t = Server::new(Kind::Sqlite, "after_hook_error").await;
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    m.after_migrate(|_, _, _| async { Err(Error::other("notify failed")) });
    m.up().await.expect("up");
    let lines = log.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let expected = format!("after hook for {CREATE_USERS:?} (up): notify failed");
    assert!(lines[0].ends_with(&expected), "{lines:?}");
}

/// The lock has the name of the tracking table in it.
async fn tables_have_their_own_lock(t: &mut Server) {
    let lock = t.migrator().lock().await.expect("the lock");
    let other = Migrator::new(t.peer(2).await)
        .with_table_name("other_migrations")
        .with_lock_timeout(Duration::ZERO);
    other.up().await.expect("up with another table");
    lock.release().await.expect("release");
}

/// Go: `TestMySQLLongDatabaseName`. The name of the lock is longer than the 64 characters that
/// MySQL allows.
#[tokio::test]
async fn mysql_long_database_name() {
    const NAME: &str = "a_database_with_a_name_of_more_than_forty_characters";
    let t = Server::new(Kind::MySql, NAME).await;
    let lock = t.migrator().lock().await.expect("the lock");
    let peer = Migrator::new(t.peer(2).await).with_lock_timeout(Duration::ZERO);
    let error = peer.up().await.expect_err("the lock is taken");
    assert!(matches!(error, Error::LockTimeout { .. }), "{error:?}");
    lock.release().await.expect("release");
    peer.up().await.expect("up after the release");
    t.remove().await;
}

/// Go: `TestLock_SQLiteGrammarRunsNoQueries`. With one connection it would wait forever.
#[tokio::test]
async fn sqlite_has_no_lock() {
    let t = Server::new(Kind::Sqlite, "sqlite_has_no_lock").await;
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    let one = m.lock().await.expect("no lock");
    let two = m.lock().await.expect("no lock");
    m.up().await.expect("up");
    one.release().await.expect("release");
    two.release().await.expect("release");
}

/// Two databases on one server do not wait for each other.
#[tokio::test]
async fn databases_have_their_own_lock() {
    for kind in [Kind::Postgres, Kind::MySql] {
        let one = Server::new(kind, "lock_of_database_one").await;
        let two = Server::new(kind, "lock_of_database_two").await;
        let lock = one.migrator().lock().await.expect("the lock");
        let other = two.migrator().with_lock_timeout(Duration::ZERO);
        other.up().await.expect("up in the other database");
        lock.release().await.expect("release");
        one.remove().await;
        two.remove().await;
    }
}

/// The lock connection of a pool that is closed.
#[tokio::test]
async fn no_connection_for_the_lock() {
    let t = Server::new(Kind::Postgres, "no_connection_for_the_lock").await;
    let pool = sqlx::PgPool::connect_with(server::postgres(&t.name)).await;
    let pool = pool.expect("a pool");
    let m = Migrator::new(pool.clone());
    pool.close().await;
    let error = m.up().await.expect_err("the pool is closed");
    let start = "migration lock: acquire \"go-migration:migrations\": ";
    assert!(error.to_string().starts_with(start), "{error}");
    t.remove().await;
}
