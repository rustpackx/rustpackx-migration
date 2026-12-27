//! A new, empty database for every test, and pools of connections to it. PostgreSQL has a lock for
//! each database, so tests in one database would wait for each other.

#![allow(dead_code, reason = "not every test file uses everything")]

use std::path::PathBuf;
use std::time::Duration;

use rustpackx_migration::{Db, Migrator};
use sqlx::mysql::{MySqlConnectOptions, MySqlPoolOptions};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{ConnectOptions, Connection, MySqlConnection, PgConnection};

use super::{HELP, Kind, TestDb, mysql_url, postgres_url};

pub struct Server {
    pub kind: Kind,
    pub name: String,
    /// Looks at the database without the library.
    pub db: TestDb,
    pub pool: Db,
}

impl Server {
    /// `name` has to be different in every test, because they run at the same time.
    pub async fn new(kind: Kind, name: &str) -> Self {
        let name = format!("own_{name}");
        let mut admin = admin(kind).await;
        match kind {
            Kind::Postgres => {
                admin
                    .execute(&format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)"))
                    .await;
                admin.execute(&format!("CREATE DATABASE \"{name}\"")).await;
            }
            Kind::MySql => {
                admin
                    .execute(&format!("DROP DATABASE IF EXISTS `{name}`"))
                    .await;
                admin.execute(&format!("CREATE DATABASE `{name}`")).await;
            }
            Kind::Sqlite => {
                let path = sqlite_path(&name);
                if path.exists() {
                    std::fs::remove_file(&path).expect("remove the database of the last run");
                }
            }
        }
        let db = Self::connect(kind, &name).await;
        // One connection is what most people use for SQLite. The others need two: one for the
        // lock.
        let pool = pool(kind, &name, if kind == Kind::Sqlite { 1 } else { 2 }).await;
        Self {
            kind,
            name,
            db,
            pool,
        }
    }

    /// A connection that does not come from the pool.
    pub async fn connect(kind: Kind, name: &str) -> TestDb {
        match kind {
            Kind::Postgres => TestDb::Postgres(postgres(name).connect().await.expect(HELP)),
            Kind::MySql => TestDb::MySql(mysql(name).connect().await.expect(HELP)),
            Kind::Sqlite => TestDb::Sqlite(sqlite(name).connect().await.expect("SQLite")),
        }
    }

    pub fn migrator(&self) -> Migrator {
        Migrator::new(self.pool.clone())
    }

    /// Another pool to the same database, like that of another process.
    pub async fn peer(&self, max_connections: u32) -> Db {
        pool(self.kind, &self.name, max_connections).await
    }

    /// Whether a table exists, without the queries of the library.
    pub async fn has_table(&mut self, table: &str) -> bool {
        let table = self.db.text_literal(table);
        let sql = match self.kind {
            Kind::Postgres => format!(
                "SELECT COUNT(*) FROM pg_tables WHERE schemaname = current_schema() \
                 AND tablename = {table}"
            ),
            Kind::MySql => format!(
                "SELECT COUNT(*) FROM information_schema.tables \
                 WHERE table_schema = DATABASE() AND table_name = {table}"
            ),
            Kind::Sqlite => {
                format!(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = {table}"
                )
            }
        };
        self.db.number(&sql).await > 0
    }

    /// The names and batches in the table `migrations`.
    pub async fn tracked(&mut self) -> Vec<(String, i64)> {
        self.tracked_in("migrations").await
    }

    /// `table` is already quoted, if it has to be.
    pub async fn tracked_in(&mut self, table: &str) -> Vec<(String, i64)> {
        let batch = match self.kind {
            Kind::MySql => "CAST(batch AS CHAR)",
            _ => "CAST(batch AS TEXT)",
        };
        let sql = |column: &str| format!("SELECT {column} FROM {table} ORDER BY migration");
        let names = self.db.texts(&sql("migration")).await;
        let batches = self.db.texts(&sql(batch)).await;
        let batches = batches.iter().map(|batch| batch.parse().expect("a batch"));
        names.into_iter().zip(batches).collect()
    }

    /// Drops the database. The pools of the test can still be open.
    pub async fn remove(self) {
        let mut admin = admin(self.kind).await;
        let name = &self.name;
        match self.kind {
            Kind::Postgres => {
                admin
                    .execute(&format!("DROP DATABASE \"{name}\" WITH (FORCE)"))
                    .await;
            }
            Kind::MySql => admin.execute(&format!("DROP DATABASE `{name}`")).await,
            Kind::Sqlite => {}
        }
    }
}

/// A connection that is not in the database of a test.
async fn admin(kind: Kind) -> TestDb {
    match kind {
        Kind::Postgres => {
            TestDb::Postgres(PgConnection::connect(&postgres_url()).await.expect(HELP))
        }
        Kind::MySql => TestDb::MySql(MySqlConnection::connect(&mysql_url()).await.expect(HELP)),
        Kind::Sqlite => TestDb::new(Kind::Sqlite, "admin").await,
    }
}

pub fn postgres(database: &str) -> PgConnectOptions {
    let options: PgConnectOptions = postgres_url().parse().expect("TEST_POSTGRES_URL");
    options.database(database)
}

pub fn mysql(database: &str) -> MySqlConnectOptions {
    let options: MySqlConnectOptions = mysql_url().parse().expect("TEST_MYSQL_URL");
    options.database(database)
}

pub fn sqlite_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.db"))
}

/// With foreign keys, which SQLx switches on by default.
fn sqlite(name: &str) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(sqlite_path(name))
        .create_if_missing(true)
}

async fn pool(kind: Kind, name: &str, max_connections: u32) -> Db {
    // Shorter than the 30 seconds of SQLx, so that a test that needs one connection too many
    // fails sooner.
    let timeout = Duration::from_secs(15);
    match kind {
        Kind::Postgres => PgPoolOptions::new()
            .max_connections(max_connections)
            .acquire_timeout(timeout)
            .connect_with(postgres(name))
            .await
            .expect(HELP)
            .into(),
        Kind::MySql => MySqlPoolOptions::new()
            .max_connections(max_connections)
            .acquire_timeout(timeout)
            .connect_with(mysql(name))
            .await
            .expect(HELP)
            .into(),
        Kind::Sqlite => SqlitePoolOptions::new()
            .max_connections(max_connections)
            .acquire_timeout(timeout)
            .connect_with(sqlite(name))
            .await
            .expect("SQLite")
            .into(),
    }
}

/// Makes a test for each database out of every function, with a database of its own:
/// `postgres::name`, and so on.
#[macro_export]
macro_rules! on_own_database {
    ($($module:ident $kind:ident),*: $tests:tt) => {
        $($crate::on_own_database!(@ $module $kind $tests);)*
    };
    (@ $module:ident $kind:ident { $($test:ident),* $(,)? }) => {
        mod $module {
            $(
                #[tokio::test]
                async fn $test() {
                    let mut server = $crate::support::server::Server::new(
                        $crate::support::Kind::$kind,
                        stringify!($test),
                    )
                    .await;
                    super::$test(&mut server).await;
                    server.remove().await;
                }
            )*
        }
    };
}
