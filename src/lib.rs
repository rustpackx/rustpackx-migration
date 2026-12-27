#![doc = include_str!("../README.md")]

#[cfg(not(any(feature = "mysql", feature = "postgres", feature = "sqlite")))]
compile_error!("enable at least one of the features `postgres`, `mysql` and `sqlite`");

#[cfg(feature = "cli")]
pub mod cli;
#[cfg(feature = "cli")]
pub mod config;
mod connection;
pub mod database;
mod db;
#[cfg(doctest)]
mod documentation;
mod dry_run;
mod duration;
mod error;
mod migration;
mod migrator;
pub mod schema;
pub mod seeder;

pub use db::Db;
pub use error::{Error, MigrationError, Result};
pub use migration::{Direction, Migration, Migrations};
pub use migrator::{MigrationLock, MigrationStatus, Migrator, ProgressEvent};
pub use schema::Schema;
