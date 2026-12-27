//! Fills tables with data: [`Seeder`], the [`Runner`] that runs them in the right order, and
//! [`factory`] for made-up data.
//!
//! ```no_run
//! # #[cfg(feature = "postgres")]
//! # async fn example(pool: sqlx::PgPool) -> rustpackx_migration::Result<()> {
//! use rustpackx_migration::seeder::{Registry, Runner, Seeder};
//! use rustpackx_migration::{Db, Result, record};
//!
//! struct UserSeeder;
//!
//! impl Seeder for UserSeeder {
//!     async fn run(&self, db: &Db) -> Result<()> {
//!         let ann = record! { "name" => "Ann", "email" => "ann@example.com" };
//!         db.create_many("users", [ann]).await
//!     }
//! }
//!
//! let mut registry = Registry::new();
//! registry.register("UserSeeder", UserSeeder)?;
//! Runner::new(registry, pool).run_all().await
//! # }
//! ```

mod create_many;
pub mod factory;
#[cfg(feature = "postgres")]
mod postgres;
mod record;
mod registry;
mod runner;

use std::any::type_name;
use std::fmt;

pub use record::{Record, Value};
pub use registry::Registry;
pub use runner::Runner;

use crate::migration::BoxFuture;
use crate::{Db, Error, Result};

/// Puts data in the database.
///
/// ```
/// use rustpackx_migration::seeder::Seeder;
/// use rustpackx_migration::{Db, Result, record};
///
/// pub struct PostSeeder;
///
/// impl Seeder for PostSeeder {
///     async fn run(&self, db: &Db) -> Result<()> {
///         let posts = [
///             record! { "title" => "Hello", "user_id" => 1 },
///             record! { "title" => "Hello again", "user_id" => 1 },
///         ];
///         db.create_many("posts", posts).await
///     }
///
///     // Everything below is optional.
///
///     fn depends_on(&self) -> &[&str] {
///         &["UserSeeder"]
///     }
///
///     fn tags(&self) -> &[&str] {
///         &["demo"]
///     }
///
///     async fn rollback(&self, db: &Db) -> Result<()> {
///         db.execute("DELETE FROM posts").await?;
///         Ok(())
///     }
/// }
/// ```
pub trait Seeder: Send + Sync {
    /// Adds the data.
    fn run(&self, db: &Db) -> impl Future<Output = Result<()>> + Send;

    /// The names of the seeders that have to run before this one.
    fn depends_on(&self) -> &[&str] {
        &[]
    }

    /// The groups that this seeder belongs to, for [`Runner::run_by_tag`].
    fn tags(&self) -> &[&str] {
        &[]
    }

    /// Removes the data, for [`Runner::rollback`]. A seeder without this method cannot be rolled
    /// back, which is [`Error::RollbackNotSupported`].
    fn rollback(&self, db: &Db) -> impl Future<Output = Result<()>> + Send {
        let _ = db;
        // The runner puts the name of the seeder here instead.
        async { Err(Error::RollbackNotSupported(type_name::<Self>().to_owned())) }
    }
}

/// A [`Seeder`] of any type. That trait itself cannot be a `dyn`, because of its `async fn`.
pub(crate) trait AnySeeder: Send + Sync {
    fn run<'a>(&'a self, db: &'a Db) -> BoxFuture<'a, Result<()>>;
    fn rollback<'a>(&'a self, db: &'a Db) -> BoxFuture<'a, Result<()>>;
    fn depends_on(&self) -> &[&str];
    fn tags(&self) -> &[&str];
}

impl<S: Seeder> AnySeeder for S {
    fn run<'a>(&'a self, db: &'a Db) -> BoxFuture<'a, Result<()>> {
        Box::pin(Seeder::run(self, db))
    }

    fn rollback<'a>(&'a self, db: &'a Db) -> BoxFuture<'a, Result<()>> {
        Box::pin(Seeder::rollback(self, db))
    }

    fn depends_on(&self) -> &[&str] {
        Seeder::depends_on(self)
    }

    fn tags(&self) -> &[&str] {
        Seeder::tags(self)
    }
}

/// Seeders with their names, for [`Registry::register_all`]. The macro
/// [`seeders!`](crate::seeders!) makes this list.
#[derive(Default)]
pub struct Seeders(pub(crate) Vec<(String, Box<dyn AnySeeder>)>);

impl Seeders {
    /// An empty list.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a seeder. The name is checked when the list is registered.
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, seeder: impl Seeder + 'static) -> Self {
        self.0.push((name.into(), Box::new(seeder)));
        self
    }
}

impl fmt::Debug for Seeders {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(name, _)| name))
            .finish()
    }
}

/// Lists the seeders of a folder. It goes into the `mod.rs` of that folder, and has a line for
/// every file: the name of the file, and the seeder in it.
///
/// ```ignore
/// // database/seeders/mod.rs
/// rustpackx_migration::seeders![
///     user_seeder::UserSeeder,
///     post_seeder::PostSeeder,
/// ];
/// ```
///
/// It writes `mod user_seeder;` and so on, and a function `all` that returns the
/// [`Seeders`](crate::seeder::Seeders):
///
/// ```ignore
/// mod seeders;
///
/// registry.register_all(seeders::all())?;
/// ```
///
/// The name of a seeder is that of its type, such as `UserSeeder`.
#[macro_export]
macro_rules! seeders {
    ($($module:ident :: $seeder:ident),* $(,)?) => {
        $(mod $module;)*

        /// All seeders of this folder.
        #[must_use]
        pub fn all() -> $crate::seeder::Seeders {
            $crate::seeder::Seeders::new()
                $(.with(::core::stringify!($seeder), $module::$seeder))*
        }
    };
}
