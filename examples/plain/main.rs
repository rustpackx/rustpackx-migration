//! A program without a web framework, that migrates its database, fills it, and reads it.
//!
//! ```sh
//! cargo run --example plain --features sqlite
//! ```
//!
//! The database is only in memory, so it starts from nothing every time.

#[path = "../migrations/mod.rs"]
mod migrations;
mod seeders;

use std::error::Error;

use rustpackx_migration::Migrator;
use rustpackx_migration::seeder::{Registry, Runner};
use sqlx::sqlite::SqlitePoolOptions;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // Every connection to `:memory:` has a database of its own, so there can be only one.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;

    let mut migrator = Migrator::new(pool.clone());
    migrator.register_all(migrations::all())?;
    migrator.up().await?;
    for migration in migrator.status().await? {
        println!("{} ran: {}", migration.name, migration.applied);
    }

    let mut registry = Registry::new();
    registry.register_all(seeders::all())?;
    Runner::new(registry, pool.clone()).run_all().await?;

    let todos: Vec<(String, bool)> = sqlx::query_as("SELECT title, done FROM todos ORDER BY id")
        .fetch_all(&pool)
        .await?;
    for (title, done) in todos {
        println!("[{}] {title}", if done { 'x' } else { ' ' });
    }
    Ok(())
}
