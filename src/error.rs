use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use crate::{Direction, duration};

/// What can go wrong.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The definition of a table is incomplete, or asks for something that the database does
    /// not have. Nothing of it has run.
    #[error("{0}")]
    InvalidSchema(String),

    /// The database refused a statement, or the connection to it failed.
    #[error("{}", describe(.0))]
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
    #[error("migration {migration:?}: commit: transaction failed: {}", describe(.source))]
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
    #[error("{action}: migration tracking table error: {}", describe(.source))]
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
    #[error("drop all tables: {sql}: {}", describe(.source))]
    DropAllTables {
        /// The statement that failed.
        sql: String,
        /// The error of the database.
        source: sqlx::Error,
    },

    /// Another process had the migration lock for too long.
    #[error(
        "could not acquire migration lock within {} (lock {key:?} is held by another process)",
        duration::show(*.timeout)
    )]
    LockTimeout {
        /// The name of the lock.
        key: String,
        /// How long it waited.
        timeout: Duration,
    },

    /// The migration lock could not be taken or released.
    #[error("migration lock: {action} {key:?}: {}", describe(.source))]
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

    /// The name of a seeder is empty.
    #[error("seeder name {0:?}: invalid seeder name")]
    InvalidSeederName(String),

    /// Two seeders have the same name.
    #[error("seeder name {0:?}: duplicate seeder name")]
    DuplicateSeeder(String),

    /// There is no seeder with this name.
    #[error("seeder name {0:?}: seeder not found")]
    SeederNotFound(String),

    /// A seeder depends on this one, but it is not registered. Nothing ran.
    #[error("dependency {0:?}: seeder not found")]
    DependencyNotFound(String),

    /// Seeders depend on each other. The names are in the order of the circle, and the first one
    /// is also the last. Nothing ran.
    #[error("{}: circular seeder dependency", .0.join(" -> "))]
    CircularDependency(Vec<String>),

    /// A seeder failed. Those before it did run.
    #[error("seeder {seeder:?}: {source}")]
    Seeder {
        /// The name of the seeder.
        seeder: String,
        /// The error that it returned.
        source: Box<Error>,
    },

    /// A seeder has no method [`rollback`](crate::seeder::Seeder::rollback).
    #[error("seeder {0:?} does not support rollback")]
    RollbackNotSupported(String),

    /// A seeder could not be rolled back.
    #[error("seeder {seeder:?} rollback: {source}")]
    SeederRollback {
        /// The name of the seeder.
        seeder: String,
        /// The error that it returned.
        source: Box<Error>,
    },

    /// [`Runner::truncate`](crate::seeder::Runner::truncate) could not empty a table.
    #[error("truncate table {table:?}: {}", describe(.source))]
    Truncate {
        /// The name of the table.
        table: String,
        /// The error of the database.
        source: sqlx::Error,
    },

    /// The records for [`Db::create_many`](crate::Db::create_many) do not fit together, or there
    /// are none. Nothing was inserted.
    #[error("{0}")]
    InvalidRecords(String),

    /// The database refused some records of [`Db::create_many`](crate::Db::create_many). Those
    /// before them were inserted.
    #[error("batch [{start}:{end}] failed: {}", describe(.source))]
    CreateMany {
        /// The first record that was refused together with others, starting at 0.
        start: usize,
        /// The first record after those.
        end: usize,
        /// The error of the database.
        source: sqlx::Error,
    },

    /// The configuration cannot be read, or something in it is wrong or missing.
    #[error("{0}")]
    InvalidConfig(String),

    /// The file with the configuration could not be opened.
    #[error("failed to read config file {}: {source}", .path.display())]
    ReadConfig {
        /// The file.
        path: PathBuf,
        /// Why that did not work.
        source: std::io::Error,
    },

    /// There is no connection with this name.
    #[error("connection {0:?}: connection not found")]
    ConnectionNotFound(String),

    /// The database could not be reached, or did not accept the user.
    #[error("connection {connection:?}: database connection failed: {}", describe(.source))]
    ConnectionFailed {
        /// The name of the connection.
        connection: String,
        /// The error of the database.
        source: sqlx::Error,
    },

    /// A connection has an unknown driver, or one whose feature is not enabled.
    #[error(
        "connection {connection:?}: driver {driver:?}: database driver not found; it needs the \
         feature of rustpackx-migration for that database"
    )]
    DriverNotFound {
        /// The name of the connection.
        connection: String,
        /// The name of the driver.
        driver: String,
    },

    /// A [`Manager`](crate::database::Manager) without connections has no default one.
    #[error("no default connection set")]
    NoDefaultConnection,

    /// The SQL of a dry-run could not be written.
    #[error("dry-run: {0}")]
    DryRun(#[source] std::io::Error),

    /// An error of your own, from [`Error::other`].
    #[error(transparent)]
    Other(Box<dyn std::error::Error + Send + Sync>),
}

impl Error {
    /// Makes an error out of a text or any other error, for a migration, a seeder or a hook that
    /// fails for a reason of its own.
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
        write!(f, "\n  Cause: {}", self.cause)
    }
}

impl std::error::Error for MigrationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}

/// SQLx adds "at line 270" to an error of PostgreSQL, which is a line in the source code of
/// PostgreSQL. Without that, it is easier to find the problem.
fn describe(error: &sqlx::Error) -> String {
    #[cfg(feature = "postgres")]
    if let Some(error) = postgres_error(error) {
        return error.message().to_owned();
    }
    error.to_string()
}

#[cfg(feature = "postgres")]
fn postgres_error(error: &sqlx::Error) -> Option<&sqlx::postgres::PgDatabaseError> {
    error.as_database_error()?.try_downcast_ref()
}

#[cfg(feature = "postgres")]
fn position(error: &Error) -> Option<usize> {
    use sqlx::postgres::PgErrorPosition;

    let Error::Database(error) = error else {
        return None;
    };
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
