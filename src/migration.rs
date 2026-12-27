use std::fmt;
use std::pin::Pin;

use crate::{Result, Schema};

/// One change of the database, and how to undo it.
///
/// ```
/// use rustpackx_migration::{Migration, Result, Schema};
///
/// pub struct CreateUsersTable;
///
/// impl Migration for CreateUsersTable {
///     async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
///         s.create("users", |bp| {
///             bp.id();
///             bp.string("name", 255);
///             bp.string("email", 255).unique();
///             bp.boolean("active").default(true);
///             bp.timestamps();
///         })
///         .await
///     }
///
///     async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
///         s.drop("users").await
///     }
/// }
/// ```
pub trait Migration: Send + Sync {
    /// Makes the change.
    fn up(&self, s: &mut Schema<'_>) -> impl Future<Output = Result<()>> + Send;

    /// Undoes the change.
    fn down(&self, s: &mut Schema<'_>) -> impl Future<Output = Result<()>> + Send;

    /// Return `true` to run without a transaction, for a statement that does not work in one,
    /// such as `CREATE INDEX CONCURRENTLY` on PostgreSQL. When such a migration fails, what it did
    /// before that stays.
    fn disable_transaction(&self) -> bool {
        false
    }
}

/// Whether a migration is applied or rolled back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// It is applied.
    Up,
    /// It is rolled back.
    Down,
}

impl Direction {
    /// `"up"` or `"down"`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
        }
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

pub(crate) type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A [`Migration`] of any type. That trait itself cannot be a `dyn`, because of its `async fn`.
pub(crate) trait AnyMigration: Send + Sync {
    fn run<'a>(
        &'a self,
        direction: Direction,
        schema: &'a mut Schema<'_>,
    ) -> BoxFuture<'a, Result<()>>;

    fn disable_transaction(&self) -> bool;
}

impl<M: Migration> AnyMigration for M {
    fn run<'a>(
        &'a self,
        direction: Direction,
        schema: &'a mut Schema<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        match direction {
            Direction::Up => Box::pin(self.up(schema)),
            Direction::Down => Box::pin(self.down(schema)),
        }
    }

    fn disable_transaction(&self) -> bool {
        Migration::disable_transaction(self)
    }
}

/// Migrations with their names, for [`Migrator::register_all`](crate::Migrator::register_all).
/// The macro [`migrations!`](crate::migrations!) makes this list.
#[derive(Default)]
pub struct Migrations(pub(crate) Vec<(String, Box<dyn AnyMigration>)>);

impl Migrations {
    /// An empty list.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a migration. The name is checked when the list is registered.
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, migration: impl Migration + 'static) -> Self {
        self.0.push((name.into(), Box::new(migration)));
        self
    }

    /// Adds a migration with the name of its module, which starts with an extra `m`.
    #[doc(hidden)]
    #[must_use]
    pub fn with_module(self, module: &str, migration: impl Migration + 'static) -> Self {
        self.with(module.strip_prefix('m').unwrap_or(module), migration)
    }
}

impl fmt::Debug for Migrations {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(name, _)| name))
            .finish()
    }
}

/// Lists the migrations of a folder. It goes into the `mod.rs` of that folder, and has a line for
/// every file: the name of the file, and the migration in it.
///
/// ```ignore
/// // database/migrations/mod.rs
/// rustpackx_migration::migrations![
///     m2026_12_27_132048_7950_create_users_table::CreateUsersTable,
///     m2026_12_28_090000_1234_create_posts_table::CreatePostsTable,
/// ];
/// ```
///
/// It writes `mod m2026_12_27_132048_7950_create_users_table;` and so on, and a function `all`
/// that returns the [`Migrations`]:
///
/// ```ignore
/// mod migrations;
///
/// migrator.register_all(migrations::all())?;
/// ```
///
/// The name of a migration is that of its file without the `m`, which is only there because a
/// module in Rust cannot start with a digit.
#[macro_export]
macro_rules! migrations {
    ($($module:ident :: $migration:ident),* $(,)?) => {
        $(mod $module;)*

        /// All migrations of this folder.
        #[must_use]
        pub fn all() -> $crate::Migrations {
            $crate::Migrations::new()
                $(.with_module(::core::stringify!($module), $module::$migration))*
        }
    };
}
