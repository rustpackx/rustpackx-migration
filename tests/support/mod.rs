//! A connection to one of the three databases, with nothing in it yet.

#![allow(dead_code, reason = "not every test file uses everything")]

pub mod commands;
pub mod log;
pub mod migrations;
pub mod project;
pub mod server;

use rustpackx_migration::Schema;
use sqlx::{AssertSqlSafe, Connection, Row, raw_sql};
use sqlx::{MySqlConnection, PgConnection, SqliteConnection};

/// The addresses of docker-compose.yml. CI and other setups can change them.
fn url(variable: &str, default: &str) -> String {
    std::env::var(variable).unwrap_or_else(|_| default.to_owned())
}

pub fn postgres_url() -> String {
    url(
        "TEST_POSTGRES_URL",
        "postgres://postgres:test@127.0.0.1:5434/postgres",
    )
}

pub fn mysql_url() -> String {
    url("TEST_MYSQL_URL", "mysql://root:test@127.0.0.1:3308/mysql")
}

const HELP: &str = "no connection; start the databases with `docker compose up --detach --wait`";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Postgres,
    MySql,
    Sqlite,
}

pub enum TestDb {
    Postgres(PgConnection),
    MySql(MySqlConnection),
    Sqlite(SqliteConnection),
}

impl TestDb {
    /// `name` has to be different in every test, because they run at the same time. PostgreSQL
    /// gets a schema with that name, and MySQL a database.
    pub async fn new(kind: Kind, name: &str) -> Self {
        let mut db = match kind {
            Kind::Postgres => {
                Self::Postgres(PgConnection::connect(&postgres_url()).await.expect(HELP))
            }
            Kind::MySql => Self::MySql(MySqlConnection::connect(&mysql_url()).await.expect(HELP)),
            Kind::Sqlite => {
                let connection = SqliteConnection::connect("sqlite::memory:").await;
                Self::Sqlite(connection.expect("SQLite in memory"))
            }
        };
        let name = format!("test_{name}");
        match kind {
            Kind::Postgres => {
                db.execute(&format!("DROP SCHEMA IF EXISTS \"{name}\" CASCADE"))
                    .await;
                db.execute(&format!("CREATE SCHEMA \"{name}\"")).await;
                db.execute(&format!("SET search_path = \"{name}\"")).await;
            }
            Kind::MySql => {
                db.execute(&format!("DROP DATABASE IF EXISTS `{name}`"))
                    .await;
                db.execute(&format!("CREATE DATABASE `{name}`")).await;
                db.execute(&format!("USE `{name}`")).await;
            }
            Kind::Sqlite => {}
        }
        db
    }

    pub fn kind(&self) -> Kind {
        match self {
            Self::Postgres(_) => Kind::Postgres,
            Self::MySql(_) => Kind::MySql,
            Self::Sqlite(_) => Kind::Sqlite,
        }
    }

    pub fn schema(&mut self) -> Schema<'_> {
        match self {
            Self::Postgres(connection) => connection.into(),
            Self::MySql(connection) => connection.into(),
            Self::Sqlite(connection) => connection.into(),
        }
    }

    pub async fn try_execute(&mut self, sql: &str) -> Result<(), sqlx::Error> {
        let sql = raw_sql(AssertSqlSafe(sql));
        match self {
            Self::Postgres(connection) => sql.execute(connection).await.map(|_| ()),
            Self::MySql(connection) => sql.execute(connection).await.map(|_| ()),
            Self::Sqlite(connection) => sql.execute(connection).await.map(|_| ()),
        }
    }

    #[track_caller]
    pub fn execute(&mut self, sql: &str) -> impl Future<Output = ()> {
        let caller = std::panic::Location::caller();
        async move {
            if let Err(error) = self.try_execute(sql).await {
                panic!("{caller}: {error}\n{sql}");
            }
        }
    }

    /// Runs SQL that the database has to refuse.
    #[track_caller]
    pub fn refuses(&mut self, sql: &str) -> impl Future<Output = ()> {
        let caller = std::panic::Location::caller();
        async move {
            assert!(
                self.try_execute(sql).await.is_err(),
                "{caller}: accepted {sql}"
            );
        }
    }

    pub async fn number(&mut self, sql: &str) -> i64 {
        let query = raw_sql(AssertSqlSafe(sql));
        let number = match self {
            Self::Postgres(c) => query.fetch_one(c).await.and_then(|row| row.try_get(0)),
            Self::MySql(c) => query.fetch_one(c).await.and_then(|row| row.try_get(0)),
            Self::Sqlite(c) => query.fetch_one(c).await.and_then(|row| row.try_get(0)),
        };
        number.unwrap_or_else(|error| panic!("{error}\n{sql}"))
    }

    /// The first column of all rows, as text.
    pub async fn texts(&mut self, sql: &str) -> Vec<String> {
        let query = raw_sql(AssertSqlSafe(sql));
        let texts: Result<Vec<String>, _> = match self {
            Self::Postgres(c) => query
                .fetch_all(c)
                .await
                .and_then(|r| r.iter().map(|r| r.try_get(0)).collect()),
            Self::MySql(c) => query
                .fetch_all(c)
                .await
                .and_then(|r| r.iter().map(|r| r.try_get(0)).collect()),
            Self::Sqlite(c) => query
                .fetch_all(c)
                .await
                .and_then(|r| r.iter().map(|r| r.try_get(0)).collect()),
        };
        texts.unwrap_or_else(|error| panic!("{error}\n{sql}"))
    }

    /// Asks the database itself, and not the library.
    pub async fn columns(&mut self, table: &str) -> Vec<String> {
        let table = self.text_literal(table);
        let sql = match self.kind() {
            Kind::Postgres => format!(
                "SELECT column_name::text FROM information_schema.columns \
                 WHERE table_schema = current_schema() AND table_name = {table} ORDER BY 1"
            ),
            Kind::MySql => format!(
                "SELECT CAST(column_name AS CHAR) FROM information_schema.columns \
                 WHERE table_schema = DATABASE() AND table_name = {table} ORDER BY 1"
            ),
            Kind::Sqlite => format!("SELECT name FROM pragma_table_info({table}) ORDER BY 1"),
        };
        self.texts(&sql).await
    }

    pub async fn has_index(&mut self, table: &str, index: &str) -> bool {
        let (table, index) = (self.text_literal(table), self.text_literal(index));
        let sql = match self.kind() {
            Kind::Postgres => format!(
                "SELECT COUNT(*) FROM pg_indexes WHERE schemaname = current_schema() \
                 AND tablename = {table} AND indexname = {index}"
            ),
            Kind::MySql => format!(
                "SELECT COUNT(*) FROM information_schema.statistics \
                 WHERE table_schema = DATABASE() AND table_name = {table} AND index_name = {index}"
            ),
            Kind::Sqlite => format!(
                "SELECT COUNT(*) FROM sqlite_master \
                 WHERE type = 'index' AND tbl_name = {table} AND name = {index}"
            ),
        };
        self.number(&sql).await > 0
    }

    /// Quotes a text without the help of the library.
    pub fn text_literal(&self, text: &str) -> String {
        let text = text.replace('\'', "''");
        if self.kind() == Kind::MySql {
            format!("'{}'", text.replace('\\', r"\\"))
        } else {
            format!("'{text}'")
        }
    }

    /// Quotes a name without the help of the library.
    pub fn name(&self, name: &str) -> String {
        if self.kind() == Kind::MySql {
            format!("`{}`", name.replace('`', "``"))
        } else {
            format!("\"{}\"", name.replace('"', "\"\""))
        }
    }
}

/// Makes a test for each database out of every function: `postgres::name`, `mysql::name` and
/// `sqlite::name`.
#[macro_export]
macro_rules! on_every_database {
    ($($test:ident),* $(,)?) => {
        $crate::on_every_database!(@ postgres Postgres $($test)*);
        $crate::on_every_database!(@ mysql MySql $($test)*);
        $crate::on_every_database!(@ sqlite Sqlite $($test)*);
    };
    (@ $module:ident $kind:ident $($test:ident)*) => {
        mod $module {
            $(
                #[tokio::test]
                async fn $test() {
                    let db = $crate::support::TestDb::new(
                        $crate::support::Kind::$kind,
                        stringify!($test),
                    );
                    super::$test(&mut db.await).await;
                }
            )*
        }
    };
}
