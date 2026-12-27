use std::fmt;
use std::time::Duration;

use crate::Direction;

/// What can go wrong.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The definition of a table is incomplete, or asks for something that the database does
    /// not have. Nothing of it has run.
    #[error("{0}")]
    InvalidSchema(String),

    /// The database refused a statement, or the connection to it failed.
    #[error(transparent)]
    Database(#[from] sqlx::Error),

    /// A migration failed.
    #[error(transparent)]
    Migration(Box<MigrationError>),

    /// A hook of [`Migrator::before_migrate`](crate::Migrator::before_migrate) returned an error,
    /// so its migration did not run.
    #[error("before hook for {migration:?}: {source}")]
    BeforeHook {
        /// The name of the migration.
        migration: String,
        /// The error of the hook.
        source: Box<Error>,
    },

    /// The transaction of a migration could not be saved, so nothing of it was.
    #[error("migration {migration:?}: commit: transaction failed: {source}")]
    TransactionFailed {
        /// The name of the migration.
        migration: String,
        /// The error of the database.
        source: sqlx::Error,
    },

    /// The name of a migration does not have the right form.
    #[error(
        "migration name {0:?}: invalid migration name (expected YYYYMMDDHHMMSS_description or \
         YYYY_MM_DD_HHMMSS_RRRR_description)"
    )]
    InvalidMigrationName(String),

    /// Two migrations have the same name.
    #[error("migration name {0:?}: duplicate migration name")]
    DuplicateMigration(String),

    /// A migration has to be rolled back, but it is not registered. Nothing was rolled back.
    #[error("migration name {0:?}: migration not found")]
    MigrationNotFound(String),

    /// The table that remembers which migrations ran cannot be used.
    #[error("{action}: migration tracking table error: {source}")]
    TrackingTable {
        /// What was tried.
        action: String,
        /// The error of the database.
        source: sqlx::Error,
    },

    /// A dry-run needs the table that remembers which migrations ran, and does not create it.
    #[error(
        "dry-run: migration tracking table {0:?} does not exist; run migrate:install \
         (Migrator::install) first"
    )]
    TrackingTableMissing(String),

    /// [`Migrator::fresh`](crate::Migrator::fresh) could not drop everything.
    #[error("drop all tables: {sql}: {source}")]
    DropAllTables {
        /// The statement that failed.
        sql: String,
        /// The error of the database.
        source: sqlx::Error,
    },

    /// Another process had the migration lock for too long.
    #[error(
        "could not acquire migration lock within {timeout:?} (lock {key:?} is held by another \
         process)"
    )]
    LockTimeout {
        /// The name of the lock.
        key: String,
        /// How long it waited.
        timeout: Duration,
    },

    /// The migration lock could not be taken or released.
    #[error("migration lock: {action} {key:?}: {source}")]
    Lock {
        /// What was tried.
        action: &'static str,
        /// The name of the lock.
        key: String,
        /// The error of the database.
        source: sqlx::Error,
    },

    /// The pool has one connection, and the migration lock needs one of its own.
    #[error(
        "migration lock: the connection pool is limited to 1 connection, but the lock needs its \
         own connection in addition to the one running migrations; set max_connections to at \
         least 2 or disable locking (without_lock / --no-lock)"
    )]
    PoolTooSmall,

    /// The SQL of a dry-run could not be written.
    #[error("dry-run: {0}")]
    DryRun(#[source] std::io::Error),

    /// An error of your own, from [`Error::other`].
    #[error(transparent)]
    Other(Box<dyn std::error::Error + Send + Sync>),
}

impl Error {
    /// Makes an error out of a text or any other error, for a migration or a hook that fails for
    /// a reason of its own.
    ///
    /// ```
    /// use rustpackx_migration::{Error, Migration, Result, Schema};
    ///
    /// struct DropOldUsers;
    ///
    /// impl Migration for DropOldUsers {
    ///     async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
    ///         if !s.has_table("users").await? {
    ///             return Err(Error::other("run the import first"));
    ///         }
    ///         s.drop("old_users").await
    ///     }
    ///
    ///     async fn down(&self, _: &mut Schema<'_>) -> Result<()> {
    ///         let days: i32 = "30".parse().map_err(Error::other)?;
    ///         Err(Error::other(format!("restore the backup of {days} days ago")))
    ///     }
    /// }
    /// ```
    pub fn other(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::Other(error.into())
    }
}

/// Which migration failed, and where.
///
/// ```
/// # use rustpackx_migration::{Error, Migrator};
/// # async fn example(migrator: Migrator) {
/// if let Err(Error::Migration(error)) = migrator.up().await {
///     eprintln!("{} failed at {:?}", error.name, error.sql);
/// }
/// # }
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub struct MigrationError {
    /// The name of the migration.
    pub name: String,
    /// Whether it was applied or rolled back.
    pub direction: Direction,
    /// The statement that the database refused. `None` when the migration failed for another
    /// reason.
    pub sql: Option<String>,
    /// Where the problem is in that statement, as the number of the character, starting at 1.
    /// Only PostgreSQL gives it, and not for every error.
    pub position: Option<usize>,
    /// The error that the migration returned.
    pub cause: Error,
}

impl MigrationError {
    pub(crate) fn new(
        name: &str,
        direction: Direction,
        failed_sql: Option<String>,
        cause: Error,
    ) -> Self {
        Self {
            name: name.to_owned(),
            direction,
            // The migration can ignore an error of the database, and fail for another reason.
            sql: failed_sql.filter(|_| matches!(cause, Error::Database(_))),
            position: position(&cause),
            cause,
        }
    }
}

/// How much of a statement an error shows, in bytes.
const MAX_SQL_LENGTH: usize = 500;

impl fmt::Display for MigrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "migration {:?} {} failed", self.name, self.direction)?;
        if let Some(sql) = &self.sql {
            let shown = &sql[..sql.floor_char_boundary(MAX_SQL_LENGTH)];
            write!(f, "\n  SQL: {shown}")?;
            if shown.len() < sql.len() {
                f.write_str("... [truncated]")?;
            }
        }
        if let Some(position) = self.position {
            write!(f, "\n  Position: character {position}")?;
        }
        match postgres_error(&self.cause) {
            // SQLx adds "at line 270" to it, which is a line in the source code of PostgreSQL.
            Some(error) => write!(f, "\n  Cause: {}", error.message()),
            None => write!(f, "\n  Cause: {}", self.cause),
        }
    }
}

impl std::error::Error for MigrationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}

#[cfg(feature = "postgres")]
fn postgres_error(error: &Error) -> Option<&sqlx::postgres::PgDatabaseError> {
    match error {
        Error::Database(sqlx::Error::Database(error)) => error.try_downcast_ref(),
        _ => None,
    }
}

#[cfg(not(feature = "postgres"))]
fn postgres_error(_: &Error) -> Option<&dyn sqlx::error::DatabaseError> {
    None
}

#[cfg(feature = "postgres")]
fn position(error: &Error) -> Option<usize> {
    use sqlx::postgres::PgErrorPosition;

    match postgres_error(error)?.position()? {
        PgErrorPosition::Original(position) => Some(position),
        // In a statement that the database made itself, such as in a function.
        PgErrorPosition::Internal { .. } => None,
    }
}

#[cfg(not(feature = "postgres"))]
fn position(_: &Error) -> Option<usize> {
    None
}

/// A `Result` with the [`Error`] of this library.
pub type Result<T, E = Error> = std::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(sql: &str) -> MigrationError {
        let cause = Error::Database(sqlx::Error::PoolClosed);
        MigrationError::new(
            "20260101000000_a",
            Direction::Up,
            Some(sql.to_owned()),
            cause,
        )
    }

    #[test]
    fn shows_500_bytes_of_a_long_statement() {
        let whole = "x".repeat(500);
        let text = failed(&whole).to_string();
        assert!(
            text.contains(&format!("\n  SQL: {whole}\n  Cause: ")),
            "{text}"
        );

        let text = failed(&format!("{whole}y")).to_string();
        let expected = format!("\n  SQL: {whole}... [truncated]\n  Cause: ");
        assert!(text.contains(&expected), "{text}");

        // The 500th byte is in the middle of a character.
        let sql = format!("{}é and more", "x".repeat(499));
        let error = failed(&sql);
        let expected = format!("\n  SQL: {}... [truncated]\n", "x".repeat(499));
        assert!(error.to_string().contains(&expected), "{error}");
        assert_eq!(error.sql, Some(sql));
    }

    #[test]
    fn shows_only_a_statement_that_failed() {
        let sql = Some("SELECT 1".to_owned());
        let cause = Error::other("boom");
        let error = MigrationError::new("20260101000000_a", Direction::Down, sql, cause);
        assert_eq!(error.sql, None);
        let expected = "migration \"20260101000000_a\" down failed\n  Cause: boom";
        assert_eq!(error.to_string(), expected);
    }

    #[test]
    fn the_cause_can_be_found() {
        let error = Error::Migration(Box::new(failed("SELECT 1")));
        let source = std::error::Error::source(&error).expect("a source");
        assert!(matches!(source.downcast_ref(), Some(Error::Database(_))));
    }
}
