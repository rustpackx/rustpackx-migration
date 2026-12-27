//! Creates and changes tables.

mod blueprint;
mod column;
mod default_value;
mod foreign_key;
pub(crate) mod grammar;
mod index;

pub use blueprint::Blueprint;
pub use column::ColumnDefinition;
pub use default_value::DefaultValue;
pub use foreign_key::ForeignKeyDefinition;
pub use index::IndexDefinition;

#[cfg(feature = "mysql")]
use sqlx::MySqlConnection;
#[cfg(feature = "postgres")]
use sqlx::PgConnection;
#[cfg(feature = "sqlite")]
use sqlx::SqliteConnection;

use crate::Result;
use crate::connection::Connection;
use crate::dry_run::DryRun;
use grammar::Grammar;

/// Creates and changes tables on one connection, which can be in a transaction. The SQL fits the
/// database of the connection.
///
/// ```
/// # #[cfg(feature = "sqlite")]
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> Result<(), Box<dyn std::error::Error>> {
/// use rustpackx_migration::Schema;
/// use sqlx::{Connection, SqliteConnection};
///
/// let mut connection = SqliteConnection::connect("sqlite::memory:").await?;
/// let mut transaction = connection.begin().await?;
///
/// let mut schema = Schema::from(&mut *transaction);
/// schema
///     .create("users", |bp| {
///         bp.id();
///         bp.string("email", 255).unique();
///         bp.timestamps();
///     })
///     .await?;
/// assert!(schema.has_column("users", "email").await?);
///
/// transaction.commit().await?;
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "sqlite"))]
/// # fn main() {}
/// ```
///
/// A migration gets its `Schema` from the [`Migrator`](crate::Migrator).
///
/// PostgreSQL and SQLite undo everything when the transaction is rolled back. MySQL saves every
/// change of a table at once.
///
/// A name can contain any character, also a dot: `create("app.users", ...)` makes a table that is
/// called `app.users`, not a table in the schema `app`.
///
/// In a dry-run (see [`Migrator::with_dry_run`](crate::Migrator::with_dry_run)) nothing runs. The
/// SQL is written to the output instead, and [`has_table`](Self::has_table) and
/// [`has_column`](Self::has_column) are always `false`.
#[derive(Debug)]
pub struct Schema<'c> {
    target: Target<'c>,
    grammar: &'static dyn Grammar,
    /// The last statement that the database refused.
    failed_sql: Option<String>,
}

/// The kind of a database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// PostgreSQL.
    Postgres,
    /// MySQL.
    MySql,
    /// SQLite.
    Sqlite,
}

#[derive(Debug)]
enum Target<'c> {
    Database(Connection<'c>),
    DryRun(&'c DryRun),
}

impl<'c> Schema<'c> {
    /// Creates a table with its indexes and foreign keys.
    pub async fn create(&mut self, table: &str, define: impl FnOnce(&mut Blueprint)) -> Result<()> {
        let statements = {
            let mut blueprint = Blueprint::new(table);
            define(&mut blueprint);
            self.grammar.compile_create(&blueprint)?
        };
        self.execute_all(statements).await
    }

    /// Changes a table that exists.
    ///
    /// ```
    /// # use rustpackx_migration::{Result, Schema};
    /// # async fn up(s: &mut Schema<'_>) -> Result<()> {
    /// s.alter("users", |bp| {
    ///     bp.string("phone", 20).nullable();
    ///     bp.rename_column("name", "full_name");
    ///     bp.drop_column("age");
    /// })
    /// .await
    /// # }
    /// ```
    ///
    /// The order is always: new columns, drops and renames, the primary key, indexes, foreign
    /// keys. Only a column that takes a name that was dropped or renamed before it comes after
    /// the drops and renames.
    pub async fn alter(&mut self, table: &str, define: impl FnOnce(&mut Blueprint)) -> Result<()> {
        let statements = {
            let mut blueprint = Blueprint::new(table);
            define(&mut blueprint);
            self.grammar.compile_alter(&blueprint)?
        };
        self.execute_all(statements).await
    }

    /// Drops a table. It is an error when the table does not exist.
    pub async fn drop(&mut self, table: &str) -> Result<()> {
        let sql = self.grammar.compile_drop(table);
        self.execute(sql).await
    }

    /// Drops a table if it exists.
    pub async fn drop_if_exists(&mut self, table: &str) -> Result<()> {
        let sql = self.grammar.compile_drop_if_exists(table);
        self.execute(sql).await
    }

    /// Changes the name of a table.
    pub async fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let sql = self.grammar.compile_rename(from, to);
        self.execute(sql).await
    }

    /// Whether there is a table with this name. On PostgreSQL it looks in the current schema
    /// only, the first one in the `search_path`. Views count on PostgreSQL and MySQL.
    pub async fn has_table(&mut self, table: &str) -> Result<bool> {
        let sql = self.grammar.compile_has_table(table);
        self.exists(sql).await
    }

    /// Whether the table has a column with this name. It is `false` when there is no such table.
    pub async fn has_column(&mut self, table: &str, column: &str) -> Result<bool> {
        let sql = self.grammar.compile_has_column(table, column);
        self.exists(sql).await
    }

    /// Runs your own SQL, for everything that has no method here. Never put input of a user in
    /// it.
    ///
    /// ```
    /// # use rustpackx_migration::{Result, Schema};
    /// # async fn up(s: &mut Schema<'_>) -> Result<()> {
    /// s.raw_exec("CREATE VIEW active_users AS SELECT * FROM users WHERE active").await
    /// # }
    /// ```
    pub async fn raw_exec(&mut self, sql: &str) -> Result<()> {
        self.execute(sql.to_owned()).await
    }

    /// Which database this is, for a migration that needs other SQL on each. It also knows in a
    /// dry-run.
    ///
    /// ```
    /// # use rustpackx_migration::{Result, Schema};
    /// use rustpackx_migration::schema::Dialect;
    ///
    /// # async fn up(s: &mut Schema<'_>) -> Result<()> {
    /// let sql = match s.dialect() {
    ///     // MySQL cannot leave rows out of an index.
    ///     Dialect::MySql => "CREATE INDEX jobs_due_at ON jobs (done_at, due_at)",
    ///     _ => "CREATE INDEX jobs_due_at ON jobs (due_at) WHERE done_at IS NULL",
    /// };
    /// s.raw_exec(sql).await
    /// # }
    /// ```
    pub fn dialect(&self) -> Dialect {
        self.grammar.dialect()
    }

    async fn execute_all(&mut self, statements: Vec<String>) -> Result<()> {
        for sql in statements {
            self.execute(sql).await?;
        }
        Ok(())
    }

    async fn execute(&mut self, sql: String) -> Result<()> {
        match &mut self.target {
            Target::Database(connection) => {
                let result = connection.execute(&sql).await;
                self.remember_failure(result, sql)
            }
            Target::DryRun(output) => output.statement(&sql),
        }
    }

    /// Runs a query that counts something, and says whether it found any.
    async fn exists(&mut self, sql: String) -> Result<bool> {
        match &mut self.target {
            Target::Database(connection) => {
                let result = connection.number(&sql).await;
                Ok(self.remember_failure(result, sql)? > 0)
            }
            Target::DryRun(output) => output.statement(&sql).map(|()| false),
        }
    }

    fn remember_failure<T>(&mut self, result: sqlx::Result<T>, sql: String) -> Result<T> {
        if result.is_err() {
            self.failed_sql = Some(sql);
        }
        Ok(result?)
    }

    pub(crate) fn dry_run(output: &'c DryRun, grammar: &'static dyn Grammar) -> Self {
        Self {
            target: Target::DryRun(output),
            grammar,
            failed_sql: None,
        }
    }

    pub(crate) fn into_failed_sql(self) -> Option<String> {
        self.failed_sql
    }
}

impl<'c> From<Connection<'c>> for Schema<'c> {
    fn from(connection: Connection<'c>) -> Self {
        let grammar: &'static dyn Grammar = match connection {
            #[cfg(feature = "postgres")]
            Connection::Postgres(_) => &grammar::PostgresGrammar,
            #[cfg(feature = "mysql")]
            Connection::MySql(_) => &grammar::MySqlGrammar,
            #[cfg(feature = "sqlite")]
            Connection::Sqlite(_) => &grammar::SqliteGrammar,
        };
        Self {
            target: Target::Database(connection),
            grammar,
            failed_sql: None,
        }
    }
}

#[cfg(feature = "postgres")]
impl<'c> From<&'c mut PgConnection> for Schema<'c> {
    fn from(connection: &'c mut PgConnection) -> Self {
        Connection::Postgres(connection).into()
    }
}

#[cfg(feature = "mysql")]
impl<'c> From<&'c mut MySqlConnection> for Schema<'c> {
    fn from(connection: &'c mut MySqlConnection) -> Self {
        Connection::MySql(connection).into()
    }
}

#[cfg(feature = "sqlite")]
impl<'c> From<&'c mut SqliteConnection> for Schema<'c> {
    fn from(connection: &'c mut SqliteConnection) -> Self {
        Connection::Sqlite(connection).into()
    }
}
