#[cfg(feature = "mysql")]
use sqlx::MySqlPool;
#[cfg(feature = "postgres")]
use sqlx::PgPool;
#[cfg(feature = "sqlite")]
use sqlx::SqlitePool;
use sqlx::{AssertSqlSafe, raw_sql};

use crate::Result;
use crate::connection::{PoolConnection, Transaction, for_database};
use crate::schema::grammar::{self, Grammar};

/// A pool of connections to PostgreSQL, MySQL or SQLite. It is made from a pool of SQLx, and
/// shares its connections:
///
/// ```no_run
/// # #[cfg(feature = "postgres")]
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// use rustpackx_migration::Db;
/// use sqlx::PgPool;
///
/// let db = Db::from(PgPool::connect("postgres://localhost/shop").await?);
/// db.execute("DELETE FROM sessions").await?;
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct Db(Pool);

#[derive(Debug, Clone)]
enum Pool {
    #[cfg(feature = "postgres")]
    Postgres(PgPool),
    #[cfg(feature = "mysql")]
    MySql(MySqlPool),
    #[cfg(feature = "sqlite")]
    Sqlite(SqlitePool),
}

impl Db {
    /// Runs SQL that works on this database, and returns how many rows it changed. It has no
    /// parameters; for rows, use [`create_many`](Self::create_many), and for anything else the pool
    /// itself with [`postgres`](Self::postgres),
    /// [`mysql`](Self::mysql) or [`sqlite`](Self::sqlite). Never put input of a user in it.
    pub async fn execute(&self, sql: &str) -> Result<u64> {
        Ok(self.run(sql).await?)
    }

    pub(crate) async fn run(&self, sql: &str) -> sqlx::Result<u64> {
        let sql = raw_sql(AssertSqlSafe(sql));
        Ok(for_database!(&self.0, Pool(pool) => sql.execute(pool).await?.rows_affected()))
    }

    pub(crate) fn grammar(&self) -> &'static dyn Grammar {
        match self.0 {
            #[cfg(feature = "postgres")]
            Pool::Postgres(_) => &grammar::PostgresGrammar,
            #[cfg(feature = "mysql")]
            Pool::MySql(_) => &grammar::MySqlGrammar,
            #[cfg(feature = "sqlite")]
            Pool::Sqlite(_) => &grammar::SqliteGrammar,
        }
    }

    pub(crate) fn max_connections(&self) -> u32 {
        for_database!(&self.0, Pool(pool) => pool.options().get_max_connections())
    }

    pub(crate) async fn close(&self) {
        for_database!(&self.0, Pool(pool) => pool.close().await);
    }

    pub(crate) async fn acquire(&self) -> sqlx::Result<PoolConnection> {
        Ok(match &self.0 {
            #[cfg(feature = "postgres")]
            Pool::Postgres(pool) => PoolConnection::Postgres(pool.acquire().await?),
            #[cfg(feature = "mysql")]
            Pool::MySql(pool) => PoolConnection::MySql(pool.acquire().await?),
            #[cfg(feature = "sqlite")]
            Pool::Sqlite(pool) => PoolConnection::Sqlite(pool.acquire().await?),
        })
    }

    pub(crate) async fn begin(&self) -> sqlx::Result<Transaction> {
        Ok(match &self.0 {
            #[cfg(feature = "postgres")]
            Pool::Postgres(pool) => Transaction::Postgres(pool.begin().await?),
            #[cfg(feature = "mysql")]
            Pool::MySql(pool) => Transaction::MySql(pool.begin().await?),
            #[cfg(feature = "sqlite")]
            Pool::Sqlite(pool) => Transaction::Sqlite(pool.begin().await?),
        })
    }

    /// The pool of SQLx, or `None` when this is another database.
    #[cfg(feature = "postgres")]
    pub fn postgres(&self) -> Option<&PgPool> {
        match &self.0 {
            Pool::Postgres(pool) => Some(pool),
            #[cfg(any(feature = "mysql", feature = "sqlite"))]
            _ => None,
        }
    }

    /// The pool of SQLx, or `None` when this is another database.
    #[cfg(feature = "mysql")]
    pub fn mysql(&self) -> Option<&MySqlPool> {
        match &self.0 {
            Pool::MySql(pool) => Some(pool),
            #[cfg(any(feature = "postgres", feature = "sqlite"))]
            _ => None,
        }
    }

    /// The pool of SQLx, or `None` when this is another database.
    #[cfg(feature = "sqlite")]
    pub fn sqlite(&self) -> Option<&SqlitePool> {
        match &self.0 {
            Pool::Sqlite(pool) => Some(pool),
            #[cfg(any(feature = "mysql", feature = "postgres"))]
            _ => None,
        }
    }
}

#[cfg(feature = "postgres")]
impl From<PgPool> for Db {
    fn from(pool: PgPool) -> Self {
        Self(Pool::Postgres(pool))
    }
}

#[cfg(feature = "mysql")]
impl From<MySqlPool> for Db {
    fn from(pool: MySqlPool) -> Self {
        Self(Pool::MySql(pool))
    }
}

#[cfg(feature = "sqlite")]
impl From<SqlitePool> for Db {
    fn from(pool: SqlitePool) -> Self {
        Self(Pool::Sqlite(pool))
    }
}
