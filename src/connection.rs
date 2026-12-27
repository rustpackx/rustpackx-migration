//! The connections of the three databases behind one type. Which variants exist depends on the
//! features.

use sqlx::{AssertSqlSafe, Row, query, raw_sql};
#[cfg(feature = "mysql")]
use sqlx::{MySql, MySqlConnection};
#[cfg(feature = "postgres")]
use sqlx::{PgConnection, Postgres};
#[cfg(feature = "sqlite")]
use sqlx::{Sqlite, SqliteConnection};

/// Runs the same code for every database. The code can use methods that all of them have, such as
/// `sql.execute(..)`, although the types are different.
macro_rules! for_database {
    ($value:expr, $type:ident($inner:pat) => $code:expr) => {
        match $value {
            #[cfg(feature = "postgres")]
            $type::Postgres($inner) => $code,
            #[cfg(feature = "mysql")]
            $type::MySql($inner) => $code,
            #[cfg(feature = "sqlite")]
            $type::Sqlite($inner) => $code,
        }
    };
}
pub(crate) use for_database;

/// A borrowed connection, which can be in a transaction.
#[derive(Debug)]
pub(crate) enum Connection<'c> {
    #[cfg(feature = "postgres")]
    Postgres(&'c mut PgConnection),
    #[cfg(feature = "mysql")]
    MySql(&'c mut MySqlConnection),
    #[cfg(feature = "sqlite")]
    Sqlite(&'c mut SqliteConnection),
}

/// A migration that ran, as the tracking table has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Record {
    pub(crate) name: String,
    pub(crate) batch: i64,
    pub(crate) created_at: Option<String>,
}

// Everything without parameters uses `raw_sql` and not `query`, which prepares the statement
// first. MySQL cannot prepare every statement, such as CREATE TRIGGER, and PostgreSQL prepares
// only one at a time.
//
// The values are read with `try_get_unchecked`, because the databases do not agree on the types:
// MySQL can give the name of a table as bytes, and a batch has 32 bits on PostgreSQL.
impl Connection<'_> {
    pub(crate) async fn execute(&mut self, sql: &str) -> sqlx::Result<()> {
        let sql = raw_sql(AssertSqlSafe(sql));
        for_database!(self, Connection(connection) => _ = sql.execute(&mut **connection).await?);
        Ok(())
    }

    /// The first column of the only row.
    pub(crate) async fn number(&mut self, sql: &str) -> sqlx::Result<i64> {
        let sql = raw_sql(AssertSqlSafe(sql));
        for_database!(self, Connection(connection) => {
            sql.fetch_one(&mut **connection).await?.try_get_unchecked(0)
        })
    }

    /// The first column of all rows.
    pub(crate) async fn texts(&mut self, sql: &str) -> sqlx::Result<Vec<String>> {
        let sql = raw_sql(AssertSqlSafe(sql));
        for_database!(self, Connection(connection) => {
            let rows = sql.fetch_all(&mut **connection).await?;
            rows.iter().map(|row| row.try_get_unchecked(0)).collect()
        })
    }

    /// The name, the batch and the time of migrations.
    pub(crate) async fn records(&mut self, sql: &str) -> sqlx::Result<Vec<Record>> {
        let sql = raw_sql(AssertSqlSafe(sql));
        for_database!(self, Connection(connection) => {
            let rows = sql.fetch_all(&mut **connection).await?;
            rows.iter()
                .map(|row| {
                    Ok(Record {
                        name: row.try_get_unchecked(0)?,
                        batch: row.try_get_unchecked(1)?,
                        created_at: row.try_get_unchecked(2)?,
                    })
                })
                .collect()
        })
    }

    /// Runs a statement with a name as its first parameter, and a batch as its second one if it
    /// has that.
    pub(crate) async fn execute_with(
        &mut self,
        sql: &str,
        name: &str,
        batch: Option<i64>,
    ) -> sqlx::Result<()> {
        for_database!(self, Connection(connection) => {
            // It runs once, so there is no reason to keep it prepared.
            let mut sql = query(AssertSqlSafe(sql)).persistent(false).bind(name);
            if let Some(batch) = batch {
                sql = sql.bind(batch);
            }
            sql.execute(&mut **connection).await?;
        });
        Ok(())
    }

    /// Runs a query of a lock, and says whether it worked. PostgreSQL answers with a boolean, and
    /// MySQL with 1, 0 or `NULL`.
    #[cfg_attr(
        not(any(feature = "mysql", feature = "postgres")),
        expect(unused_variables, reason = "SQLite has no lock")
    )]
    pub(crate) async fn answer(&mut self, sql: &'static str, key: &str) -> sqlx::Result<bool> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres(connection) => {
                let sql = query(sql).persistent(false).bind(key);
                let row = sql.fetch_one(&mut **connection).await?;
                Ok(row.try_get_unchecked::<Option<bool>, _>(0)? == Some(true))
            }
            #[cfg(feature = "mysql")]
            Self::MySql(connection) => {
                let sql = query(sql).persistent(false).bind(key);
                let row = sql.fetch_one(&mut **connection).await?;
                Ok(row.try_get_unchecked::<Option<i64>, _>(0)? == Some(1))
            }
            #[cfg(feature = "sqlite")]
            Self::Sqlite(_) => Ok(true),
        }
    }
}

/// A connection of a pool, which goes back to it in the end.
#[derive(Debug)]
pub(crate) enum PoolConnection {
    #[cfg(feature = "postgres")]
    Postgres(sqlx::pool::PoolConnection<Postgres>),
    #[cfg(feature = "mysql")]
    MySql(sqlx::pool::PoolConnection<MySql>),
    #[cfg(feature = "sqlite")]
    Sqlite(sqlx::pool::PoolConnection<Sqlite>),
}

impl PoolConnection {
    pub(crate) fn get(&mut self) -> Connection<'_> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres(connection) => Connection::Postgres(connection),
            #[cfg(feature = "mysql")]
            Self::MySql(connection) => Connection::MySql(connection),
            #[cfg(feature = "sqlite")]
            Self::Sqlite(connection) => Connection::Sqlite(connection),
        }
    }

    /// Closes the connection instead of giving it back, also when the future is dropped.
    pub(crate) fn close_on_drop(&mut self) {
        for_database!(self, PoolConnection(connection) => connection.close_on_drop());
    }

    pub(crate) async fn close(self) -> sqlx::Result<()> {
        for_database!(self, PoolConnection(connection) => connection.close().await)
    }
}

/// A transaction, which is rolled back when it is dropped.
#[derive(Debug)]
pub(crate) enum Transaction {
    #[cfg(feature = "postgres")]
    Postgres(sqlx::Transaction<'static, Postgres>),
    #[cfg(feature = "mysql")]
    MySql(sqlx::Transaction<'static, MySql>),
    #[cfg(feature = "sqlite")]
    Sqlite(sqlx::Transaction<'static, Sqlite>),
}

impl Transaction {
    pub(crate) fn get(&mut self) -> Connection<'_> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres(transaction) => Connection::Postgres(transaction),
            #[cfg(feature = "mysql")]
            Self::MySql(transaction) => Connection::MySql(transaction),
            #[cfg(feature = "sqlite")]
            Self::Sqlite(transaction) => Connection::Sqlite(transaction),
        }
    }

    pub(crate) async fn commit(self) -> sqlx::Result<()> {
        for_database!(self, Transaction(transaction) => transaction.commit().await)
    }

    pub(crate) async fn rollback(self) -> sqlx::Result<()> {
        for_database!(self, Transaction(transaction) => transaction.rollback().await)
    }
}
