//! Connections from a configuration, on the three databases.

mod support;

use std::time::{Duration, Instant};

use rustpackx_migration::database::{ConnectionConfig, Manager};
use rustpackx_migration::{Db, Error, Migrator};
use support::Kind;
use support::migrations::{CREATE_POSTS, CREATE_USERS, register, rows};
use support::server::{self, Server};

on_own_database!(postgres Postgres, mysql MySql, sqlite Sqlite: { runs_migrations, settings });

/// The connection to the database of a test.
fn config(kind: Kind, database: &str) -> ConnectionConfig {
    let database = database.to_owned();
    match kind {
        Kind::Postgres => {
            let options = server::postgres(&database);
            ConnectionConfig {
                driver: "postgres".to_owned(),
                host: options.get_host().to_owned(),
                port: options.get_port(),
                username: options.get_username().to_owned(),
                password: "test".to_owned(),
                database,
                ..ConnectionConfig::default()
            }
        }
        Kind::MySql => {
            let options = server::mysql(&database);
            ConnectionConfig {
                driver: "mysql".to_owned(),
                host: options.get_host().to_owned(),
                port: options.get_port(),
                username: options.get_username().to_owned(),
                password: "test".to_owned(),
                database,
                ..ConnectionConfig::default()
            }
        }
        Kind::Sqlite => sqlite(&server::sqlite_path(&database).display().to_string()),
    }
}

fn sqlite(database: &str) -> ConnectionConfig {
    ConnectionConfig {
        driver: "sqlite".to_owned(),
        database: database.to_owned(),
        ..ConnectionConfig::default()
    }
}

fn with_options(config: ConnectionConfig, options: &[(&str, &str)]) -> ConnectionConfig {
    let options = options.iter();
    ConnectionConfig {
        options: options
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        ..config
    }
}

fn manager(config: ConnectionConfig) -> Manager {
    let mut manager = Manager::new();
    manager.add_connection("main", config).expect("a driver");
    manager
}

async fn connect(config: ConnectionConfig) -> Result<Db, Error> {
    manager(config).default_connection().await
}

async fn execute(db: &Db, sql: &str) -> u64 {
    match db.execute(sql).await {
        Ok(count) => count,
        Err(error) => panic!("{error}\n{sql}"),
    }
}

/// Go: `TestSQLiteDriverOpen`, for all databases.
async fn runs_migrations(t: &mut Server) {
    let manager = manager(config(t.kind, &t.name));
    let mut migrator = Migrator::new(manager.default_connection().await.expect("connect"));
    register(&mut migrator, &[CREATE_USERS, CREATE_POSTS]);
    migrator.up().await.expect("up");
    assert_eq!(
        t.tracked().await,
        rows(&[(CREATE_USERS, 1), (CREATE_POSTS, 1)])
    );
    manager.close().await;
    let error = migrator.status().await.expect_err("it is closed");
    assert!(error.to_string().contains("closed pool"), "{error}");
}

/// The number of connections and their age.
async fn settings(t: &mut Server) {
    let mut config = config(t.kind, &t.name);
    if t.kind != Kind::Sqlite {
        // The lock needs a second connection.
        config.max_open_conns = 1;
        let mut migrator = Migrator::new(connect(config.clone()).await.expect("connect"));
        register(&mut migrator, &[CREATE_USERS]);
        let error = migrator.up().await.expect_err("only one connection");
        assert!(error.to_string().contains("max_connections"), "{error}");
        config.max_open_conns = 2;
        let mut migrator = Migrator::new(connect(config.clone()).await.expect("connect"));
        register(&mut migrator, &[CREATE_USERS]);
        migrator.up().await.expect("two connections");
        config.max_open_conns = 1;
    }

    // A temporary table exists only in its own connection.
    let is_same = async |lifetime: u64| {
        let config = ConnectionConfig {
            max_open_conns: 1,
            conn_max_lifetime: Duration::from_millis(lifetime),
            ..config.clone()
        };
        let db = connect(config).await.expect("connect");
        execute(&db, "CREATE TEMPORARY TABLE only_here (id INT)").await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        db.execute("DROP TABLE only_here").await.is_ok()
    };
    assert!(is_same(0).await);
    assert!(is_same(60_000).await);
    assert!(!is_same(1).await);
}

/// The same migration does the same as in Go, whatever SQLx changes in a connection.
#[tokio::test]
async fn mysql_keeps_the_settings_of_the_server() {
    let mut t = Server::new(Kind::MySql, "manager_session").await;
    t.db.execute("CREATE TABLE seen (name VARCHAR(20), value TEXT)")
        .await;
    let read = "INSERT INTO seen SELECT 'mode', @@sql_mode UNION ALL SELECT 'zone', @@time_zone \
                UNION ALL SELECT 'charset', @@character_set_client \
                UNION ALL SELECT 'collation', @@collation_connection";
    let seen = "SELECT value FROM seen ORDER BY name";

    let main = config(Kind::MySql, &t.name);
    execute(&connect(main.clone()).await.expect("connect"), read).await;
    let mut found = t.db.texts(seen).await;
    let collation = found.remove(1);
    assert!(collation.starts_with("utf8mb4_"), "{collation}");
    let server = "SELECT 'utf8mb4' UNION ALL SELECT @@global.sql_mode UNION ALL \
                  SELECT @@global.time_zone";
    assert_eq!(found, t.db.texts(server).await);
    let db = connect(main.clone()).await.expect("connect");
    execute(&db, "CREATE TABLE count (id INT)").await;

    // Go: `TestMySQLDriver_BuildDSN_WithOptions`.
    t.db.execute("DELETE FROM seen").await;
    let options = [
        ("charset", "utf8mb4,utf8"),
        ("collation", "utf8mb4_bin"),
        ("loc", "Local"),
        ("parseTime", "true"),
    ];
    let db = connect(with_options(main, &options)).await;
    execute(&db.expect("connect"), read).await;
    assert_eq!(t.db.texts(seen).await[..2], ["utf8mb4", "utf8mb4_bin"]);
    t.remove().await;
}

/// Go: `TestPostgresDriver_BuildDSN_CustomSSLMode`. The servers of the tests show whether the
/// option arrives: that of PostgreSQL has no encryption, and that of MySQL needs it.
#[tokio::test]
async fn sslmode() {
    let t = Server::new(Kind::Postgres, "manager_ssl").await;
    let postgres = config(Kind::Postgres, &t.name);
    for (mode, works) in [("disable", true), ("prefer", true), ("require", false)] {
        let result = connect(with_options(postgres.clone(), &[("sslmode", mode)])).await;
        assert_eq!(result.is_ok(), works, "{mode}: {result:?}");
    }
    let result = connect(with_options(postgres, &[("sslmode", "maybe")])).await;
    let error = result.expect_err("no such mode").to_string();
    let expected = "connection \"main\": options.sslmode: ";
    assert!(error.starts_with(expected), "{error}");
    t.remove().await;

    let mysql = config(Kind::MySql, "mysql");
    for (mode, works) in [
        ("preferred", true),
        ("required", true),
        ("verify_ca", false),
    ] {
        let result = connect(with_options(mysql.clone(), &[("sslmode", mode)])).await;
        assert_eq!(result.is_ok(), works, "{mode}: {result:?}");
    }
}

/// Go: the tests `TestSQLiteDriver_BuildDSN*` and `TestSQLiteDSN_PathWithParameters`.
#[tokio::test]
async fn sqlite_options() {
    let folder = support::project::empty_folder("manager_sqlite");
    let path = |name: &str| folder.join(name).display().to_string();
    let uri = |name: &str| format!("file:{}", path(name).replace('\\', "/"));
    // Whether foreign keys are checked, and how long a connection waits.
    let settings = async |config: ConnectionConfig| {
        let db = connect(config).await.expect("connect");
        execute(&db, "CREATE TABLE seen (keys INTEGER, wait INTEGER)").await;
        let read = "INSERT INTO seen SELECT foreign_keys, timeout \
                    FROM pragma_foreign_keys, pragma_busy_timeout";
        execute(&db, read).await;
        for (keys, wait) in [(0, 5000), (1, 5000), (1, 70), (0, 70)] {
            let sql = format!("DELETE FROM seen WHERE keys = {keys} AND wait = {wait}");
            if execute(&db, &sql).await == 1 {
                return (keys, wait);
            }
        }
        panic!("other settings");
    };
    let both = "foreign_keys(1)&_pragma=busy_timeout(70)";
    let cases = [
        (sqlite(&path("a.db")), (0, 5000)),
        (
            sqlite(&(path("b.db") + "?_pragma=foreign_keys(1)")),
            (1, 5000),
        ),
        (
            with_options(sqlite(&path("c.db")), &[("_pragma", both)]),
            (1, 70),
        ),
        (
            with_options(
                sqlite(&(path("d.db") + "?_pragma=busy_timeout=70")),
                &[("_pragma", "foreign_keys = 1")],
            ),
            (1, 70),
        ),
        (
            sqlite(&(uri("e.db") + "?mode=rwc&_pragma=busy_timeout(70)")),
            (0, 70),
        ),
        (
            with_options(sqlite(":memory:"), &[("_pragma", both)]),
            (1, 70),
        ),
    ];
    for (config, expected) in cases {
        let name = config.database.clone();
        assert_eq!(settings(config).await, expected, "{name}");
    }
    let mut files: Vec<_> = std::fs::read_dir(&folder)
        .expect("the folder")
        .map(|file| file.expect("a file").file_name())
        .collect();
    files.sort();
    assert_eq!(files, ["a.db", "b.db", "c.db", "d.db", "e.db"]);

    for (config, expected) in [
        (
            sqlite(&(path("x.db") + "?cache=shared")),
            "cache: not supported; this database has _pragma",
        ),
        (
            with_options(sqlite(&path("x.db")), &[("_pragma", "foreign_keys")]),
            "_pragma: \"foreign_keys\" has to look like foreign_keys(1)",
        ),
    ] {
        let error = connect(config).await.expect_err(expected).to_string();
        assert_eq!(error, format!("connection \"main\": options.{expected}"));
    }
}

/// Go ignores an option that its driver does not know, or sends it to the server.
#[tokio::test]
async fn refuses_unknown_options() {
    for (kind, known) in [
        (Kind::Postgres, "sslmode"),
        (Kind::MySql, "sslmode, charset and collation"),
        (Kind::Sqlite, "_pragma"),
    ] {
        let config = with_options(config(kind, "x"), &[("speed", "high")]);
        let error = connect(config).await.expect_err("an unknown option");
        let expected =
            format!("connection \"main\": options.speed: not supported; this database has {known}");
        assert_eq!(error.to_string(), expected);
    }
}

/// Go: `TestConnection_DriverOpenFails`. A pool of SQLx tries for 30 seconds when a server
/// refuses connections, and then does not say why.
#[tokio::test]
async fn says_at_once_why_there_is_no_connection() {
    let start = Instant::now();
    for kind in [Kind::Postgres, Kind::MySql] {
        let config = ConnectionConfig {
            port: 1,
            ..config(kind, "x")
        };
        let error = connect(config).await.expect_err("there is no server");
        let is_refused = matches!(&error, Error::ConnectionFailed { source: sqlx::Error::Io(error), .. }
            if error.kind() == std::io::ErrorKind::ConnectionRefused);
        assert!(is_refused, "{error:?}");
        let expected = "connection \"main\": database connection failed: ";
        assert!(error.to_string().starts_with(expected), "{error}");
    }
    assert!(start.elapsed() < Duration::from_secs(15));

    let config = ConnectionConfig {
        password: "wrong".to_owned(),
        ..config(Kind::Postgres, "postgres")
    };
    let error = connect(config).await.expect_err("the wrong password");
    assert!(error.to_string().contains("password authentication failed"));
}

/// Go: `TestAddConnection*`, `TestConnection_*`, `TestSetDefault*`, `TestDefault_NoDefault` and
/// the properties 21 and 22.
#[tokio::test]
async fn finds_connections_by_name() {
    let mut manager = Manager::new();
    let error = manager.default_connection().await.expect_err("nothing yet");
    assert!(matches!(error, Error::NoDefaultConnection), "{error:?}");
    assert_eq!(error.to_string(), "no default connection set");
    manager.close().await;

    let error = manager.add_connection("a", ConnectionConfig::default());
    let error = error.expect_err("no driver").to_string();
    assert_eq!(error, "connection \"a\": driver is required");

    for name in ["b", "a"] {
        let config = sqlite(":memory:");
        manager.add_connection(name, config).expect("a driver");
    }
    let create = "CREATE TABLE t (id INTEGER)";
    let insert = "INSERT INTO t VALUES (1)";
    let b = manager.connection("b").await.expect("b");
    execute(&b, create).await;

    // The first is the default, and everyone gets the same database.
    let default = manager.default_connection().await.expect("b");
    execute(&default, insert).await;
    let a = manager.connection("a").await.expect("a");
    a.execute(insert).await.expect_err("another database");
    manager.set_default("a").expect("a");
    let default = manager.default_connection().await.expect("a");
    default.execute(insert).await.expect_err("that is a");

    let expected = "connection \"c\": connection not found";
    let error = manager.set_default("c").expect_err("there is no c");
    assert!(matches!(&error, Error::ConnectionNotFound(name) if name == "c"));
    assert_eq!(error.to_string(), expected);
    let error = manager.connection("c").await.expect_err("there is no c");
    assert_eq!(error.to_string(), expected);

    // After closing, this is a new database in memory.
    manager.close().await;
    b.execute(insert).await.expect_err("it is closed");
    let b = manager.connection("b").await.expect("b");
    execute(&b, create).await;

    manager
        .add_connection(
            "d",
            ConnectionConfig {
                driver: "mongo".to_owned(),
                ..ConnectionConfig::default()
            },
        )
        .expect("the driver is not checked yet");
    let error = manager.connection("d").await.expect_err("no such driver");
    assert!(
        matches!(&error, Error::DriverNotFound { driver, .. } if driver == "mongo"),
        "{error:?}"
    );
    let expected = "connection \"d\": driver \"mongo\": database driver not found";
    assert!(error.to_string().starts_with(expected), "{error}");
}

/// Two tasks that ask at the same time do not get two databases.
#[tokio::test]
async fn shares_a_connection() {
    let mut manager = Manager::new();
    let config = ConnectionConfig {
        driver: "sqlite3".to_owned(),
        ..sqlite(":memory:")
    };
    manager.add_connection("a", config).expect("a driver");
    let (one, two) = tokio::join!(manager.connection("a"), manager.connection("a"));
    execute(&one.expect("a"), "CREATE TABLE t (id INTEGER)").await;
    execute(&two.expect("a"), "INSERT INTO t VALUES (1)").await;
}

#[test]
fn the_password_is_not_in_logs() {
    let config = ConnectionConfig {
        password: "hidden".to_owned(),
        ..config(Kind::Postgres, "shop")
    };
    let manager = manager(config.clone());
    for text in [format!("{config:?}"), format!("{manager:?}")] {
        assert!(text.contains("shop") && !text.contains("hidden"), "{text}");
    }
}
