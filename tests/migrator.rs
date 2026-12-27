//! The integration tests of Go for the migrator, on real databases. Every test says from which
//! one it comes; the others are the unit tests of Go that use a fake database.

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rustpackx_migration::{
    Direction, Error, Migration, MigrationError, MigrationStatus, Migrator, ProgressEvent, Result,
    Schema,
};
use sqlx::postgres::PgPoolOptions;
use support::Kind;
use support::migrations::{
    ADD_BIO, ALTER_USERS, AddBio, CREATE_POSTS, CREATE_USERS, CreatePosts, CreateUsers, register,
    rows, sql,
};
use support::server::{self, Server};

on_own_database!(postgres Postgres, mysql MySql, sqlite Sqlite: {
    alter_columns,
    alter_reuses_a_column_name,
    before_hook_stops_everything,
    commit_failure,
    custom_tracking_table,
    disable_transaction,
    dry_run_changes_nothing,
    failed_migration_is_atomic,
    failure_keeps_the_migrations_before_it,
    fresh,
    fresh_drops_views,
    hooks,
    install,
    mixed_name_formats,
    panic_releases_the_connection,
    progress,
    qualified_tracking_table,
    quoted_names,
    refresh,
    rollback_follows_the_batches,
    status_is_read_only,
    takes_over_from_sqlx,
    tracking_failure_undoes_the_migration,
    unregistered_migration_changes_nothing,
    up_status_rollback_reset,
});

/// The error of a migration, or a panic that shows what there is instead.
#[track_caller]
fn migration_error(result: Result<()>) -> MigrationError {
    match result {
        Err(Error::Migration(error)) => *error,
        other => panic!("not an error of a migration: {other:?}"),
    }
}

/// A list that a hook or a progress function can write to.
#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<String>>>);

impl Events {
    fn add(&self, event: String) {
        self.0.lock().expect("no panic").push(event);
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().expect("no panic"))
    }
}

/// Go: `TestUpStatusRollbackReset`.
async fn up_status_rollback_reset(t: &mut Server) {
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS, CREATE_POSTS]);

    m.up().await.expect("the first up");
    let first_batch = rows(&[(CREATE_USERS, 1), (CREATE_POSTS, 1)]);
    assert_eq!(t.tracked().await, first_batch);
    assert_eq!(t.db.columns("users").await, ["email", "id", "name"]);
    assert_eq!(t.db.columns("posts").await, ["id", "title", "user_id"]);
    assert!(t.db.has_index("users", "idx_users_name").await);

    // The unique index and the foreign key work, and so does ON DELETE CASCADE.
    let insert_ann = "INSERT INTO users (id, name, email) VALUES (1, 'Ann', 'ann@example.com')";
    t.db.execute(insert_ann).await;
    t.db.refuses("INSERT INTO users (name, email) VALUES ('Ann 2', 'ann@example.com')")
        .await;
    t.db.refuses("INSERT INTO posts (user_id, title) VALUES (99999, 'orphan')")
        .await;
    t.db.execute("INSERT INTO posts (user_id, title) VALUES (1, 'hello')")
        .await;
    t.db.execute("DELETE FROM users").await;
    assert_eq!(t.db.number("SELECT COUNT(*) FROM posts").await, 0);
    t.db.execute(insert_ann).await;

    // With nothing to do, it does nothing.
    m.up().await.expect("up again");
    assert_eq!(t.tracked().await, first_batch);

    // A migration that is added later is in the next batch.
    register(&mut m, &[ADD_BIO]);
    m.up().await.expect("the second batch");
    let both_batches = rows(&[(CREATE_USERS, 1), (CREATE_POSTS, 1), (ADD_BIO, 2)]);
    assert_eq!(t.tracked().await, both_batches);
    assert_eq!(t.db.columns("users").await, ["bio", "email", "id", "name"]);

    let status = m.status().await.expect("status");
    let short: Vec<_> = status
        .iter()
        .map(|s| (s.name.as_str(), s.applied, s.batch))
        .collect();
    let expected = [
        (CREATE_USERS, true, Some(1)),
        (CREATE_POSTS, true, Some(1)),
        (ADD_BIO, true, Some(2)),
    ];
    assert_eq!(short, expected);
    let now = match t.kind {
        Kind::Postgres => "SELECT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS')",
        Kind::MySql => "SELECT CAST(UTC_TIMESTAMP() AS CHAR)",
        Kind::Sqlite => "SELECT datetime('now')",
    };
    let now = t.db.texts(now).await.remove(0);
    for status in status {
        // In UTC, whatever the time zone of this computer is.
        let at = status.applied_at.expect("a time");
        assert_eq!(at.len(), "2026-12-27 13:20:48".len(), "{at}");
        assert_eq!(at[..11], now[..11], "{at} is not close to {now}");
        assert!(at <= now, "{at} is after {now}");
    }

    // Zero undoes only the last batch.
    m.rollback(0).await.expect("rollback of a batch");
    assert_eq!(t.tracked().await, first_batch);
    assert_eq!(t.db.columns("users").await, ["email", "id", "name"]);
    assert_eq!(t.db.number("SELECT COUNT(*) FROM users").await, 1);

    // A number undoes that many, also from two batches.
    m.up().await.expect("up after the rollback");
    assert_eq!(t.tracked().await, both_batches);
    m.rollback(2).await.expect("rollback of two");
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
    assert!(!t.has_table("posts").await);
    assert_eq!(t.db.columns("users").await, ["email", "id", "name"]);
    let status = m.status().await.expect("status after the rollback");
    assert!(status[0].applied && !status[1].applied && !status[2].applied);
    assert_eq!((status[2].batch, &status[2].applied_at), (None, &None));

    // Reset undoes everything, but keeps the tracking table.
    m.up().await.expect("up before the reset");
    m.reset().await.expect("reset");
    assert_eq!(t.tracked().await, []);
    assert!(!t.has_table("users").await);

    // There is nothing left to undo, and that is not an error.
    m.rollback(0).await.expect("rollback of nothing");
    m.rollback(3).await.expect("rollback of three of nothing");
    m.reset().await.expect("reset of nothing");
}

/// Go: `TestRefresh`.
async fn refresh(t: &mut Server) {
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS, CREATE_POSTS]);
    m.up().await.expect("the first batch");
    register(&mut m, &[ADD_BIO]);
    m.up().await.expect("the second batch");
    t.db.execute("INSERT INTO users (name, email, bio) VALUES ('Ann', 'ann@example.com', 'hi')")
        .await;

    m.refresh().await.expect("refresh");
    let one_batch = rows(&[(CREATE_USERS, 1), (CREATE_POSTS, 1), (ADD_BIO, 1)]);
    assert_eq!(t.tracked().await, one_batch);
    assert_eq!(t.db.number("SELECT COUNT(*) FROM users").await, 0);
    assert_eq!(t.db.columns("users").await, ["bio", "email", "id", "name"]);
}

/// Go: `TestFresh`.
async fn fresh(t: &mut Server) {
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    m.up().await.expect("the first batch");
    register(&mut m, &[CREATE_POSTS]);
    m.up().await.expect("the second batch");

    // Tables that no migration knows, one of them with a foreign key.
    t.db.execute("INSERT INTO users (id, name, email) VALUES (1, 'Ann', 'ann@example.com')")
        .await;
    t.db.execute("INSERT INTO posts (user_id, title) VALUES (1, 'hello')")
        .await;
    let id_type = match t.kind {
        Kind::Postgres => "BIGINT",
        Kind::MySql => "BIGINT UNSIGNED",
        Kind::Sqlite => "INTEGER",
    };
    t.db.execute("CREATE TABLE legacy_data (id INTEGER)").await;
    t.db.execute(&format!(
        "CREATE TABLE legacy_refs (user_id {id_type}, FOREIGN KEY (user_id) REFERENCES users (id))"
    ))
    .await;
    t.db.execute("INSERT INTO legacy_refs (user_id) VALUES (1)")
        .await;

    let one_batch = rows(&[(CREATE_USERS, 1), (CREATE_POSTS, 1)]);
    m.fresh().await.expect("fresh");
    assert_eq!(t.tracked().await, one_batch);
    assert!(!t.has_table("legacy_data").await && !t.has_table("legacy_refs").await);
    assert_eq!(t.db.number("SELECT COUNT(*) FROM users").await, 0);
    assert_eq!(t.db.number("SELECT COUNT(*) FROM posts").await, 0);
    assert!(t.db.has_index("users", "idx_users_name").await);

    // Foreign keys were switched off on one connection. That one may not be in the pool.
    for _ in 0..3 {
        let orphan = "INSERT INTO posts (user_id, title) VALUES (99999, 'orphan')";
        assert!(t.pool.execute(orphan).await.is_err(), "accepted {orphan}");
    }

    m.fresh().await.expect("fresh again");
    assert_eq!(t.tracked().await, one_batch);
}

/// Go: `TestFreshDropsViews`.
async fn fresh_drops_views(t: &mut Server) {
    let mut m = t.migrator();
    let view = "CREATE VIEW user_emails AS SELECT email FROM users";
    // The name looks like that of a table of SQLite itself, "sqlite_...".
    let table = "CREATE TABLE sqlitestats (id INTEGER)";
    register(&mut m, &[CREATE_USERS]);
    m.register("20260102000000_create_stats", sql(&[table], &[]))
        .expect("the table");
    m.register("20260103000000_create_view", sql(&[view], &[]))
        .expect("the view");
    m.up().await.expect("up");
    m.fresh().await.expect("fresh");
    m.fresh().await.expect("fresh again");
    assert_eq!(t.db.texts("SELECT email FROM user_emails").await.len(), 0);
}

/// Go: `TestHooks`, the first part.
async fn hooks(t: &mut Server) {
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS, CREATE_POSTS]);
    let events = Events::default();
    for hook in ["first", "second"] {
        let before = events.clone();
        m.before_migrate(move |name, direction| {
            let events = before.clone();
            async move {
                events.add(format!("{hook} before {direction} {name}"));
                Ok(())
            }
        });
        let after = events.clone();
        m.after_migrate(move |name, direction, duration| {
            let events = after.clone();
            async move {
                assert!(duration < Duration::from_secs(60), "{duration:?}");
                events.add(format!("{hook} after {direction} {name}"));
                Err(Error::other("an error after a migration does not stop it"))
            }
        });
    }
    let expected = |direction: &str, names: [&str; 2]| -> Vec<String> {
        names
            .iter()
            .flat_map(|name| {
                [
                    "first before",
                    "second before",
                    "first after",
                    "second after",
                ]
                .map(|hook| format!("{hook} {direction} {name}"))
            })
            .collect()
    };

    m.up().await.expect("up");
    assert_eq!(events.take(), expected("up", [CREATE_USERS, CREATE_POSTS]));
    m.rollback(0).await.expect("rollback");
    assert_eq!(
        events.take(),
        expected("down", [CREATE_POSTS, CREATE_USERS])
    );
    m.up().await.expect("up again");
    events.take();
    m.reset().await.expect("reset");
    assert_eq!(
        events.take(),
        expected("down", [CREATE_POSTS, CREATE_USERS])
    );
    assert_eq!(t.tracked().await, []);
}

/// Go: `TestHooks`, the second part, and `TestReset_BeforeHookError_Aborts`.
async fn before_hook_stops_everything(t: &mut Server) {
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS, CREATE_POSTS]);
    m.before_migrate(|name, _| async move {
        if name == CREATE_POSTS {
            return Err(Error::other("the hook says no"));
        }
        Ok(())
    });
    let error = m.up().await.expect_err("the hook says no");
    assert!(
        matches!(&error, Error::BeforeHook { migration, .. } if migration == CREATE_POSTS),
        "{error:?}"
    );
    let text = format!("before hook for {CREATE_POSTS:?}: the hook says no");
    assert_eq!(error.to_string(), text);
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
    assert!(t.has_table("users").await && !t.has_table("posts").await);

    let mut all = t.migrator();
    register(&mut all, &[CREATE_USERS, CREATE_POSTS]);
    all.up().await.expect("up without the hook");
    let error = m.reset().await.expect_err("the hook says no");
    assert!(matches!(error, Error::BeforeHook { .. }), "{error:?}");
    assert!(t.has_table("users").await && t.has_table("posts").await);
}

/// Go: `TestFailedMigrationIsAtomic`.
async fn failed_migration_is_atomic(t: &mut Server) {
    const FAILING: &str = "20240101000004_failing_insert";
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    m.up().await.expect("up");

    let insert = "INSERT INTO users (name, email) VALUES ('Tx', 'tx@example.com')";
    let bad = "INSERT INTO no_such_table (x) VALUES (1)";
    m.register(FAILING, sql(&[insert, bad], &[]))
        .expect(FAILING);
    let error = migration_error(m.up().await);
    assert_eq!(
        (error.name.as_str(), error.direction),
        (FAILING, Direction::Up)
    );
    assert_eq!(error.sql.as_deref(), Some(bad));
    assert!(matches!(error.cause, Error::Database(_)), "{error:?}");
    let text = error.to_string();
    let start = format!("migration {FAILING:?} up failed\n  SQL: {bad}\n");
    assert!(
        text.starts_with(&start) && text.contains("\n  Cause: "),
        "{text}"
    );
    assert_eq!(t.db.number("SELECT COUNT(*) FROM users").await, 0);
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));

    // A table that was created before the error is gone, except on MySQL. The error is not that
    // of a statement, so there is no SQL in it.
    migration!(
        HalfDone,
        |s| {
            s.create("half_done", |bp| _ = bp.string("x", 10).nullable())
                .await?;
            Err(Error::other("boom"))
        },
        |_s| Ok(())
    );
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    m.register("20240101000005_failing_create", HalfDone)
        .expect("register");
    let error = migration_error(m.up().await);
    assert!(matches!(&error.cause, Error::Other(e) if e.to_string() == "boom"));
    assert_eq!(error.sql, None);
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
    assert_eq!(t.has_table("half_done").await, t.kind == Kind::MySql);
}

/// Go: `TestUp_FailureStopsSubsequent` and `TestRollback_FailureStopsFurtherRollback`.
async fn failure_keeps_the_migrations_before_it(t: &mut Server) {
    const FIRST: &str = "20260101000000_first";
    const SECOND: &str = "20260102000000_second";
    const THIRD: &str = "20260103000000_third";
    let create = |table: &str| format!("CREATE TABLE {table} (id INTEGER)");
    let drop = |table: &str| format!("DROP TABLE {table}");
    let mut m = t.migrator();
    m.register(FIRST, sql(&[&create("first")], &[&drop("first")]))
        .expect(FIRST);
    m.register(SECOND, sql(&[&create("first")], &[]))
        .expect(SECOND);
    m.register(THIRD, sql(&[&create("third")], &[]))
        .expect(THIRD);
    assert_eq!(migration_error(m.up().await).name, SECOND);
    assert_eq!(t.tracked().await, rows(&[(FIRST, 1)]));
    assert!(!t.has_table("third").await);

    let mut m = t.migrator();
    m.register(FIRST, sql(&[], &[&drop("first")])).expect(FIRST);
    m.register(SECOND, sql(&[&create("second")], &[&drop("missing")]))
        .expect(SECOND);
    m.register(THIRD, sql(&[&create("third")], &[&drop("third")]))
        .expect(THIRD);
    m.up().await.expect("up");
    let error = migration_error(m.reset().await);
    assert_eq!(
        (error.name.as_str(), error.direction),
        (SECOND, Direction::Down)
    );
    assert_eq!(t.tracked().await, rows(&[(FIRST, 1), (SECOND, 2)]));
    assert!(t.has_table("first").await && !t.has_table("third").await);
}

/// Go: `TestDisableTransaction`, `TestUp_NoTransactionMigration_RecordsOnDBAfterSuccess`.
async fn disable_transaction(t: &mut Server) {
    const INDEX: &str = "20240101000006_non_transactional_index";
    const FAILURE: &str = "20240101000007_non_transactional_failure";
    let (create, drop) = match t.kind {
        Kind::Postgres => (
            "CREATE INDEX CONCURRENTLY idx_users_email_name ON users (email, name)",
            "DROP INDEX CONCURRENTLY idx_users_email_name",
        ),
        Kind::MySql => (
            "CREATE INDEX idx_users_email_name ON users (email, name)",
            "DROP INDEX idx_users_email_name ON users",
        ),
        Kind::Sqlite => (
            "CREATE INDEX idx_users_email_name ON users (email, name)",
            "DROP INDEX idx_users_email_name",
        ),
    };
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    m.up().await.expect("up");

    let index = sql(&[create], &[drop]);
    if t.kind == Kind::Postgres {
        let mut in_transaction = t.migrator();
        register(&mut in_transaction, &[CREATE_USERS]);
        in_transaction.register(INDEX, index.clone()).expect(INDEX);
        // This statement is refused in a transaction.
        migration_error(in_transaction.up().await);
        assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
    }

    let mut index = index;
    index.without_transaction = true;
    m.register(INDEX, index).expect(INDEX);
    m.up().await.expect("up without a transaction");
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1), (INDEX, 2)]));
    assert!(t.db.has_index("users", "idx_users_email_name").await);
    m.rollback(0).await.expect("rollback without a transaction");
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
    assert!(!t.db.has_index("users", "idx_users_email_name").await);

    // What a migration did before it failed stays, but it does not count as applied.
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    let mut failure = sql(
        &[
            "INSERT INTO users (name, email) VALUES ('Kept', 'kept@example.com')",
            "DROP TABLE missing",
        ],
        &[],
    );
    failure.without_transaction = true;
    m.register(FAILURE, failure).expect(FAILURE);
    let error = migration_error(m.up().await);
    assert_eq!(error.sql.as_deref(), Some("DROP TABLE missing"));
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
    assert_eq!(t.db.number("SELECT COUNT(*) FROM users").await, 1);
}

/// Go: `TestAlterColumns`.
async fn alter_columns(t: &mut Server) {
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS, ALTER_USERS]);
    m.up().await.expect("up");
    assert_eq!(
        t.tracked().await,
        rows(&[(CREATE_USERS, 1), (ALTER_USERS, 1)])
    );
    assert_eq!(
        t.db.columns("users").await,
        ["email", "handle", "id", "name"]
    );
    m.rollback(0).await.expect("rollback of both");
    assert!(!t.has_table("users").await);

    // In two batches, so that only the change is undone.
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    m.up().await.expect("up users");
    t.db.execute("INSERT INTO users (name, email) VALUES ('Bob', 'bob@example.com')")
        .await;
    register(&mut m, &[ALTER_USERS]);
    m.up().await.expect("up alter");
    m.rollback(0).await.expect("rollback alter");
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
    assert_eq!(t.db.columns("users").await, ["email", "id", "name"]);
    assert_eq!(t.db.texts("SELECT name FROM users").await, ["Bob"]);
}

/// Go: `TestAlterReusesColumnName`, in a migration.
async fn alter_reuses_a_column_name(t: &mut Server) {
    migration!(
        CreateItems,
        |s| s
            .create("items", |bp| {
                bp.id();
                bp.string("status", 20).nullable();
                bp.string("name", 20).nullable();
            })
            .await,
        |_s| Ok(())
    );
    migration!(
        AlterItems,
        |s| s
            .alter("items", |bp| {
                bp.drop_column("status");
                bp.integer("status").nullable();
                bp.rename_column("name", "old_name");
                bp.text("name").nullable();
            })
            .await,
        |_s| Ok(())
    );
    let mut m = t.migrator();
    m.register("20260101000000_create", CreateItems)
        .expect("create");
    m.register("20260102000000_alter", AlterItems)
        .expect("alter");
    m.up().await.expect("up");
    let columns = t.db.columns("items").await;
    assert_eq!(columns, ["id", "name", "old_name", "status"]);
}

/// Go: `TestDryRun`, `TestDryRun_TrackingTableMissing_ErrorsWithoutDDL` and
/// `TestDryRun_SkipsHooks`. `tests/dry_run.rs` checks what it writes.
async fn dry_run_changes_nothing(t: &mut Server) {
    let mut dry = t.migrator().with_dry_run(std::io::sink());
    register(&mut dry, &[CREATE_USERS, CREATE_POSTS]);
    dry.before_migrate(|_, _| async { Err(Error::other("a hook ran before")) });
    dry.after_migrate(|_, _, _| async { panic!("a hook ran after") });

    for result in [
        dry.up().await,
        dry.rollback(0).await,
        dry.reset().await,
        dry.refresh().await,
    ] {
        let missing = matches!(&result, Err(Error::TrackingTableMissing(t)) if t == "migrations");
        assert!(missing, "{result:?}");
    }
    dry.install().await.expect("install in a dry-run");
    dry.fresh().await.expect("fresh needs no tracking table");
    assert!(!t.has_table("migrations").await && !t.has_table("users").await);

    t.migrator().install().await.expect("install");
    dry.up().await.expect("up in a dry-run");
    assert!(!t.has_table("users").await && !t.has_table("posts").await);
    assert_eq!(t.tracked().await, []);
    let status = dry.status().await.expect("status");
    assert!(status.iter().all(|status| !status.applied), "{status:?}");

    let mut real = t.migrator();
    register(&mut real, &[CREATE_USERS, CREATE_POSTS]);
    real.up().await.expect("up");
    dry.rollback(0).await.expect("rollback in a dry-run");
    dry.reset().await.expect("reset in a dry-run");
    dry.refresh().await.expect("refresh in a dry-run");
    dry.fresh().await.expect("fresh in a dry-run");
    let tracked = t.tracked().await;
    assert_eq!(tracked, rows(&[(CREATE_USERS, 1), (CREATE_POSTS, 1)]));
    assert!(t.has_table("users").await && t.has_table("posts").await);
}

async fn install(t: &mut Server) {
    let m = t.migrator();
    m.install().await.expect("install");
    assert_eq!(t.tracked().await, []);
    t.db.execute("INSERT INTO migrations (migration, batch) VALUES ('20260101000000_a', 1)")
        .await;
    m.install().await.expect("install again");
    assert_eq!(t.tracked().await, rows(&[("20260101000000_a", 1)]));
}

/// Go: `TestCustomTrackingTable`.
async fn custom_tracking_table(t: &mut Server) {
    let mut m = t.migrator().with_table_name("schema_migrations");
    register(&mut m, &[CREATE_USERS]);
    m.up().await.expect("up");
    let expected = rows(&[(CREATE_USERS, 1)]);
    assert_eq!(t.tracked_in("schema_migrations").await, expected);
    assert!(!t.has_table("migrations").await);
    m.fresh().await.expect("fresh");
    assert_eq!(t.tracked_in("schema_migrations").await, expected);
}

/// Go: `TestQualifiedTrackingTable`, which skips SQLite. The tracking table is in another schema,
/// which `fresh` does not clear.
async fn qualified_tracking_table(t: &mut Server) {
    let other = format!("{}_other", t.name);
    let path = server::sqlite_path(&other);
    match t.kind {
        Kind::Postgres => t.db.execute(&format!("CREATE SCHEMA {other}")).await,
        Kind::MySql => {
            t.db.execute(&format!("DROP DATABASE IF EXISTS {other}"))
                .await;
            t.db.execute(&format!("CREATE DATABASE {other}")).await;
        }
        Kind::Sqlite => {
            let attach = format!("ATTACH DATABASE '{}' AS {other}", path.display());
            t.db.execute(&attach).await;
            t.db.execute(&format!("DROP TABLE IF EXISTS {other}.migrations"))
                .await;
            // `fresh` closes a connection, so every new one needs it.
            let options = sqlx::sqlite::SqlitePoolOptions::new()
                .max_connections(1)
                .after_connect(move |connection, _| {
                    let attach = attach.clone();
                    Box::pin(async move {
                        let attach = sqlx::raw_sql(sqlx::AssertSqlSafe(attach));
                        attach.execute(connection).await.map(|_| ())
                    })
                });
            let own = format!("sqlite://{}", server::sqlite_path(&t.name).display());
            t.pool = options.connect(&own).await.expect("SQLite").into();
        }
    }
    let table = format!("{other}.migrations");
    let mut m = t.migrator().with_table_name(&table);
    register(&mut m, &[CREATE_USERS, CREATE_POSTS]);
    let status = m.status().await.expect("status before up");
    assert!(status.iter().all(|status| !status.applied));

    m.up().await.expect("up");
    assert!(!t.has_table("migrations").await && !t.has_table(&table).await);
    assert!(t.has_table("users").await && t.has_table("posts").await);
    let one_batch = rows(&[(CREATE_USERS, 1), (CREATE_POSTS, 1)]);
    assert_eq!(t.tracked_in(&table).await, one_batch);
    let status = m.status().await.expect("status");
    assert!(status.iter().all(|status| status.batch == Some(1)));

    m.rollback(1).await.expect("rollback");
    assert_eq!(t.tracked_in(&table).await, rows(&[(CREATE_USERS, 1)]));
    m.up().await.expect("up again");
    let two_batches = rows(&[(CREATE_USERS, 1), (CREATE_POSTS, 2)]);
    assert_eq!(t.tracked_in(&table).await, two_batches);

    m.fresh().await.expect("fresh");
    assert!(t.has_table("users").await && t.has_table("posts").await);
    assert_eq!(t.tracked_in(&table).await, one_batch);
    if t.kind == Kind::MySql {
        t.db.execute(&format!("DROP DATABASE {other}")).await;
    }
}

/// Go: `TestStatusIsReadOnly`.
async fn status_is_read_only(t: &mut Server) {
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS, CREATE_POSTS]);
    let status = m.status().await.expect("status");
    assert_eq!(status.len(), 2);
    for status in status {
        let MigrationStatus {
            applied,
            batch,
            applied_at,
            ..
        } = &status;
        assert_eq!((*applied, batch, applied_at), (false, &None, &None));
    }
    assert!(!t.has_table("migrations").await);
}

/// The SQL in the documentation, for a database that had the migrations of SQLx before.
async fn takes_over_from_sqlx(t: &mut Server) {
    // The table of SQLx 0.9, without the columns that nothing here reads.
    t.db.execute(
        "CREATE TABLE _sqlx_migrations (
            version BIGINT PRIMARY KEY, description TEXT NOT NULL, success BOOLEAN NOT NULL
        )",
    )
    .await;
    t.db.execute(
        "INSERT INTO _sqlx_migrations (version, description, success) VALUES
            (20240101000001, 'create users table', true),
            (20240101000002, 'create posts table', false)",
    )
    .await;
    t.db.execute("CREATE TABLE users (id BIGINT PRIMARY KEY)")
        .await;

    let page = include_str!("../docs/migrations/registering-migrations.md");
    let (_, section) = page
        .split_once("### From the migrations of SQLx")
        .expect("the section");
    let (_, sql) = section.split_once("```sql\n").expect("the SQL");
    let (sql, _) = sql.split_once("```").expect("the end of the SQL");
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    m.install().await.expect("install");
    t.db.execute(sql.trim()).await;

    // The table `users` exists, so running the first one again would fail.
    m.up().await.expect("nothing to do");
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
}

/// Go: `TestMixedNameFormats` and `TestMixedNameFormats_RollbackReversesUp`.
async fn mixed_name_formats(t: &mut Server) {
    const JANUARY: &str = "2026_01_01_000000_0001_b_second";
    const MARCH: &str = "20260301000000_a_first";
    const APRIL: &str = "2026_04_01_000000_0001_c_third";
    let events = Events::default();
    let ran = events.clone();
    let mut m = t
        .migrator()
        .with_progress(move |event| ran.add(event.name.clone()));
    for name in [MARCH, APRIL, JANUARY] {
        m.register(name, sql(&[], &[])).expect(name);
    }
    m.up().await.expect("up");
    assert_eq!(events.take(), [JANUARY, MARCH, APRIL]);
    m.rollback(0).await.expect("rollback of the batch");
    assert_eq!(events.take(), [APRIL, MARCH, JANUARY]);
    m.up().await.expect("up again");
    events.take();
    m.rollback(2).await.expect("rollback of two");
    assert_eq!(events.take(), [APRIL, MARCH]);
    m.reset().await.expect("reset");
    assert_eq!(events.take(), [JANUARY]);
}

/// Go: `TestRollbackFollowsTheBatches`. A migration that was merged late has an older time than
/// its parent, which an earlier batch applied.
async fn rollback_follows_the_batches(t: &mut Server) {
    const PARENT: &str = "20260103000000_create_parents";
    const CHILD: &str = "20260102000000_create_children";
    migration!(
        CreateParents,
        |s| s.create("parents", |bp| _ = bp.id()).await,
        |s| s.drop("parents").await
    );
    migration!(
        CreateChildren,
        |s| s
            .create("children", |bp| {
                bp.id();
                bp.big_integer("parent_id").unsigned().nullable();
                bp.foreign("parent_id").references("id").on("parents");
            })
            .await,
        |s| s.drop("children").await
    );

    let mut m = t.migrator();
    m.register(PARENT, CreateParents).expect(PARENT);
    m.up().await.expect("the first batch");
    m.register(CHILD, CreateChildren).expect(CHILD);
    m.up().await.expect("the second batch");
    assert_eq!(t.tracked().await, rows(&[(CHILD, 2), (PARENT, 1)]));

    m.rollback(1).await.expect("rollback");
    assert!(t.has_table("parents").await && !t.has_table("children").await);
    m.up().await.expect("up again");
    m.reset().await.expect("reset");
    assert_eq!(t.tracked().await, []);
}

/// Go: `TestReset_UnregisteredMigrationChangesNothing`.
async fn unregistered_migration_changes_nothing(t: &mut Server) {
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS, CREATE_POSTS]);
    m.up().await.expect("up");

    let mut without_users = t.migrator();
    register(&mut without_users, &[CREATE_POSTS]);
    for result in [
        without_users.reset().await,
        without_users.rollback(0).await,
        without_users.rollback(2).await,
        without_users.refresh().await,
    ] {
        let missing = matches!(&result, Err(Error::MigrationNotFound(n)) if n == CREATE_USERS);
        assert!(missing, "{result:?}");
    }
    assert!(t.has_table("users").await && t.has_table("posts").await);
    assert_eq!(t.tracked().await.len(), 2);

    // It is not in the way when it is not one of those to undo, and `status` leaves it out.
    without_users.rollback(1).await.expect("rollback of posts");
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
    let status = without_users.status().await.expect("status");
    assert_eq!(status.len(), 1);
}

/// Go: `TestPanicReleasesConnection` and `TestUp_PanicEndsTheTransaction`.
async fn panic_releases_the_connection(t: &mut Server) {
    migration!(
        Panics,
        |s| {
            s.create("half", |bp| _ = bp.id()).await?;
            panic!("boom")
        },
        |_s| Ok(())
    );
    let mut m = t.migrator();
    m.register("20260101000000_panic", Panics)
        .expect("register");
    let panicked = tokio::spawn(async move { m.up().await }).await;
    assert!(panicked.is_err_and(|error| error.is_panic()));

    // The lock is free again, and so are all connections, of which there is one on SQLite.
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    m.up().await.expect("up after the panic");
    assert_eq!(t.tracked().await, rows(&[(CREATE_USERS, 1)]));
    assert_eq!(t.has_table("half").await, t.kind == Kind::MySql);
}

/// Go: `TestUp_RecordFailure_RollsBackMigrationTx` and
/// `TestRollback_RemoveFailure_RollsBackMigrationTx`. The migration breaks the tracking table.
async fn tracking_failure_undoes_the_migration(t: &mut Server) {
    const NAME: &str = "20260101000000_break_tracking";
    let break_it = "ALTER TABLE migrations RENAME TO hidden";
    let create = "CREATE TABLE made (id INTEGER)";
    let mut m = t.migrator();
    m.register(NAME, sql(&[create, break_it], &[])).expect(NAME);
    let error = m.up().await.expect_err("there is no tracking table");
    let action = format!("record migration {NAME:?}");
    assert!(
        matches!(&error, Error::TrackingTable { action: a, .. } if *a == action),
        "{error:?}"
    );
    assert!(error.to_string().starts_with(&action), "{error}");
    if t.kind == Kind::MySql {
        // MySQL saved both changes already.
        t.db.execute("ALTER TABLE hidden RENAME TO migrations")
            .await;
        t.db.execute("DROP TABLE made").await;
    }
    assert!(t.has_table("migrations").await && !t.has_table("made").await);
    assert_eq!(t.tracked().await, []);

    let mut m = t.migrator();
    let undo = sql(&[create], &["DROP TABLE made", break_it]);
    m.register(NAME, undo).expect(NAME);
    m.up().await.expect("up");
    let error = m.rollback(0).await.expect_err("there is no tracking table");
    assert!(error.to_string().starts_with("remove migration"), "{error}");
    if t.kind != Kind::MySql {
        assert!(t.has_table("made").await);
        assert_eq!(t.tracked().await, rows(&[(NAME, 1)]));
    }
}

/// Go: `TestExecuteInTransaction_CommitFailure_ReturnsTransactionFailed`. A foreign key that is
/// checked at the end makes the commit fail. MySQL has nothing like that.
async fn commit_failure(t: &mut Server) {
    const NAME: &str = "20260101000000_deferred";
    if t.kind == Kind::MySql {
        return;
    }
    let mut m = t.migrator();
    let up = sql(
        &[
            "CREATE TABLE parents (id INTEGER PRIMARY KEY)",
            "CREATE TABLE children (parent_id INTEGER REFERENCES parents (id) \
             DEFERRABLE INITIALLY DEFERRED)",
            "INSERT INTO children (parent_id) VALUES (1)",
        ],
        &[],
    );
    m.register(NAME, up).expect(NAME);
    let error = m.up().await.expect_err("there is no parent");
    assert!(
        matches!(&error, Error::TransactionFailed { migration, .. } if migration == NAME),
        "{error:?}"
    );
    assert!(!t.has_table("children").await);
    assert_eq!(t.tracked().await, []);

    // The connection works again.
    let mut m = t.migrator();
    register(&mut m, &[CREATE_USERS]);
    m.up().await.expect("up after the failure");
}

/// Go: `TestPropertyProgress_*`.
async fn progress(t: &mut Server) {
    let events: Arc<Mutex<Vec<ProgressEvent>>> = Arc::default();
    let all = events.clone();
    let mut m = t
        .migrator()
        .with_progress(move |event| all.lock().expect("no panic").push(event.clone()));
    register(&mut m, &[CREATE_USERS, CREATE_POSTS, ADD_BIO]);
    let take = || {
        let events = std::mem::take(&mut *events.lock().expect("no panic"));
        let short = events
            .into_iter()
            .map(|e| (e.name, e.index, e.total, e.direction));
        short.collect::<Vec<_>>()
    };
    let expected = |names: [&str; 3], direction: Direction| {
        let events = names.iter().enumerate();
        events
            .map(|(index, name)| ((*name).to_owned(), index, 3, direction))
            .collect::<Vec<_>>()
    };

    let (up, down) = (
        expected([CREATE_USERS, CREATE_POSTS, ADD_BIO], Direction::Up),
        expected([ADD_BIO, CREATE_POSTS, CREATE_USERS], Direction::Down),
    );
    m.up().await.expect("up");
    assert_eq!(take(), up);
    m.up().await.expect("up with nothing to do");
    assert_eq!(take(), []);
    m.refresh().await.expect("refresh");
    assert_eq!(take(), [&down[..], &up[..]].concat());
    m.with_dry_run(std::io::sink())
        .reset()
        .await
        .expect("reset in a dry-run");
    assert_eq!(take(), down);
}

/// Go: `TestQuotedIdentifiers`, except the part about seeders.
async fn quoted_names(t: &mut Server) {
    const TABLE: &str = "odd\"tab`le's";
    const COLUMN: &str = "we\"ird col`'s";
    const OTHER: &str = "an\"other`'s";
    const TRACKING: &str = "track\"ing`'s";
    const CREATE: &str = "20240201000001_create_odd_table";
    const ALTER: &str = "20240201000002_alter_odd_table";
    migration!(
        CreateOdd,
        |s| {
            let before = s.has_table(TABLE).await?;
            s.create(TABLE, |bp| {
                bp.id();
                bp.string(COLUMN, 50);
                bp.index([COLUMN]);
            })
            .await?;
            let after = [
                s.has_table(TABLE).await?,
                s.has_column(TABLE, COLUMN).await?,
            ];
            assert_eq!((before, after), (false, [true, true]));
            Ok(())
        },
        |s| s.drop_if_exists(TABLE).await
    );
    migration!(
        AlterOdd,
        |s| s
            .alter(TABLE, |bp| _ = bp.string(OTHER, 20).nullable())
            .await,
        |s| s.alter(TABLE, |bp| bp.drop_column(OTHER)).await
    );

    let mut m = t.migrator().with_table_name(TRACKING);
    m.register(CREATE, CreateOdd).expect(CREATE);
    m.register(ALTER, AlterOdd).expect(ALTER);
    m.up().await.expect("up");
    let tracking = t.db.name(TRACKING);
    let both = rows(&[(CREATE, 1), (ALTER, 1)]);
    assert_eq!(t.db.columns(TABLE).await, [OTHER, "id", COLUMN]);
    assert_eq!(t.tracked_in(&tracking).await, both);
    assert!(!t.has_table("migrations").await);
    let status = m.status().await.expect("status");
    assert!(status.iter().all(|status| status.batch == Some(1)));

    m.rollback(1).await.expect("rollback");
    assert_eq!(t.db.columns(TABLE).await, ["id", COLUMN]);
    assert_eq!(t.tracked_in(&tracking).await, rows(&[(CREATE, 1)]));
    m.reset().await.expect("reset");
    assert!(!t.has_table(TABLE).await);
    m.up().await.expect("up again");
    m.fresh().await.expect("fresh");
    assert_eq!(t.db.columns(TABLE).await, [OTHER, "id", COLUMN]);
    assert_eq!(t.tracked_in(&tracking).await, both);
}

/// Go: `TestPostgresErrorPosition`.
#[tokio::test]
async fn postgres_error_position() {
    let t = Server::new(Kind::Postgres, "postgres_error_position").await;
    for (query, position) in [
        ("CREATE TABLE x (a nope)", 19),
        ("CREATE TABLE x (\n  a nope\n)", 22),
        // In characters, and not in bytes.
        ("CREATE TABLE \"é\" (a nope)", 21),
    ] {
        let mut m = t.migrator();
        m.register("20260101000000_create", sql(&[query], &[]))
            .expect("register");
        let error = migration_error(m.up().await);
        assert_eq!(error.position, Some(position), "{query}: {error}");
        // Without the line that SQLx adds, which is one in the source code of PostgreSQL.
        let end = format!(
            "\n  SQL: {query}\n  Position: character {position}\n  Cause: type \"nope\" does not exist"
        );
        assert!(error.to_string().ends_with(&end), "{error}");
    }
    let mut m = t.migrator();
    m.register("20260101000000_drop", sql(&["DROP TABLE missing"], &[]))
        .expect("register");
    let error = migration_error(m.up().await);
    assert_eq!(error.position, None);
    assert!(!error.to_string().contains("Position"), "{error}");
    t.remove().await;
}

/// Go: `TestPostgresSearchPath`.
#[tokio::test]
async fn postgres_search_path() {
    let mut t = Server::new(Kind::Postgres, "postgres_search_path").await;
    t.db.execute("CREATE SCHEMA \"Gomig tenant\"").await;
    t.db.execute("CREATE TABLE keep_me (id INTEGER)").await;
    let migrator = async |search_path: &str| {
        let options = server::postgres(&t.name).options([("search_path", search_path)]);
        let pool = PgPoolOptions::new().max_connections(2);
        Migrator::new(pool.connect_with(options).await.expect("a pool"))
    };
    let tables = "SELECT schemaname || '.' || tablename FROM pg_tables \
                  WHERE schemaname IN ('public', 'Gomig tenant') ORDER BY 1";

    let mut m = migrator("\"Gomig tenant\"").await;
    // The second one uses `has_column` itself.
    register(&mut m, &[CREATE_USERS, ADD_BIO]);
    m.up().await.expect("up");
    let expected = [
        "Gomig tenant.migrations",
        "Gomig tenant.users",
        "public.keep_me",
    ];
    assert_eq!(t.db.texts(tables).await, expected);

    // A dry-run finds the tracking table.
    let mut dry = migrator("\"Gomig tenant\"")
        .await
        .with_dry_run(std::io::sink());
    register(&mut dry, &[CREATE_USERS]);
    dry.up().await.expect("up in a dry-run");

    t.db.execute("CREATE TABLE \"Gomig tenant\".leftover (id INTEGER)")
        .await;
    m.fresh().await.expect("fresh");
    assert_eq!(t.db.texts(tables).await, expected);

    // Without a schema that exists it fails, and drops nothing.
    let error = migrator("missing").await.fresh().await;
    assert!(
        matches!(&error, Err(Error::DropAllTables { .. })),
        "{error:?}"
    );
    assert_eq!(t.db.texts(tables).await, expected);
    t.remove().await;
}

/// Go: `TestStatus_TableExistsCheckError`, `TestEnsureTable_Error`.
#[tokio::test]
async fn postgres_without_permission() {
    let mut t = Server::new(Kind::Postgres, "postgres_without_permission").await;
    t.db.execute("DROP ROLE IF EXISTS own_reader").await;
    t.db.execute("CREATE ROLE own_reader").await;
    let options = server::postgres(&t.name).options([("role", "own_reader")]);
    let pool = PgPoolOptions::new().connect_with(options).await;
    let m = Migrator::new(pool.expect("a pool"));
    let error = m.up().await.expect_err("it cannot create a table");
    let text = error.to_string();
    let start = "ensure tracking table \"migrations\": migration tracking table error: ";
    assert!(text.starts_with(start), "{text}");
    assert!(matches!(error, Error::TrackingTable { .. }), "{error:?}");

    // `status` needs no permission to create anything.
    assert_eq!(m.status().await.expect("status"), []);
    t.migrator().install().await.expect("install");
    t.db.execute("GRANT INSERT ON migrations TO own_reader")
        .await;
    let error = m.status().await.expect_err("it cannot read the table");
    assert!(error.to_string().starts_with("get applied migrations: "));
    t.remove().await;
}

/// A migrator can be shared between tasks, and used in one that moves to another thread.
#[test]
fn everything_is_send() {
    fn is_send_and_sync<T: Send + Sync>() {}
    fn is_send<T: Send>(_: T) {}
    is_send_and_sync::<Migrator>();
    is_send_and_sync::<Error>();

    #[allow(dead_code, reason = "it only has to compile")]
    fn futures(migrator: &Migrator, schema: &mut Schema<'_>) {
        is_send(migrator.up());
        is_send(migrator.rollback(0));
        is_send(migrator.reset());
        is_send(migrator.refresh());
        is_send(migrator.fresh());
        is_send(migrator.install());
        is_send(migrator.status());
        is_send(migrator.lock());
        is_send(CreateUsers.up(schema));
        is_send(CreatePosts.down(schema));
        is_send(AddBio.up(schema));
    }
}
