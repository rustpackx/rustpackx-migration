use super::{AnySeeder, Registry};
use crate::{Db, Error, Result};

/// Runs seeders, each one after those that it depends on. What it does goes to the log, with
/// [`tracing`](https://docs.rs/tracing).
///
/// It does not take the lock of the migrations. When a migration can run at the same time, take
/// it yourself with [`Migrator::lock`](crate::Migrator::lock).
#[derive(Debug)]
pub struct Runner {
    registry: Registry,
    db: Db,
}

impl Runner {
    /// Takes a `PgPool`, `MySqlPool`, `SqlitePool` or [`Db`].
    pub fn new(registry: Registry, db: impl Into<Db>) -> Self {
        Self {
            registry,
            db: db.into(),
        }
    }

    /// Runs all seeders, in alphabetical order, but each one after those that it depends on. It
    /// stops when one fails.
    ///
    /// Nothing remembers which seeders ran, so the next time they all run again.
    pub async fn run_all(&self) -> Result<()> {
        self.run_each(self.registry.resolve(self.registry.names())?)
            .await
    }

    /// Runs one seeder, after all that it depends on.
    pub async fn run(&self, name: &str) -> Result<()> {
        self.registry.get(name)?;
        self.run_each(self.registry.resolve([name])?).await
    }

    /// Runs the seeders with this tag, after all that they depend on, whether those have the tag
    /// or not. It is not an error when no seeder has the tag.
    pub async fn run_by_tag(&self, tag: &str) -> Result<()> {
        self.run_each(self.registry.resolve(self.registry.with_tag(tag))?)
            .await
    }

    async fn run_each(&self, seeders: Vec<(&str, &dyn AnySeeder)>) -> Result<()> {
        if seeders.is_empty() {
            tracing::info!("No seeders to run");
        }
        for (name, seeder) in seeders {
            tracing::info!("Running seeder: {name}");
            if let Err(error) = seeder.run(&self.db).await {
                tracing::error!("Seeder {name} failed: {error}");
                return Err(Error::Seeder {
                    seeder: name.to_owned(),
                    source: Box::new(error),
                });
            }
            tracing::info!("Seeder {name} completed");
        }
        Ok(())
    }

    /// Removes the data of one seeder, but not that of the seeders it depends on. The seeder needs
    /// a method [`rollback`](super::Seeder::rollback).
    pub async fn rollback(&self, name: &str) -> Result<()> {
        let seeder = self.registry.get(name)?;
        tracing::info!("Rolling back seeder: {name}");
        match seeder.rollback(&self.db).await {
            Ok(()) => {
                tracing::info!("Seeder {name} rolled back");
                Ok(())
            }
            Err(Error::RollbackNotSupported(_)) => {
                Err(Error::RollbackNotSupported(name.to_owned()))
            }
            Err(error) => {
                tracing::error!("Seeder {name} rollback failed: {error}");
                Err(Error::SeederRollback {
                    seeder: name.to_owned(),
                    source: Box::new(error),
                })
            }
        }
    }

    /// Deletes all rows of a table, with `DELETE FROM`. An `id` that counts up does not start at 1
    /// again.
    pub async fn truncate(&self, table: &str) -> Result<()> {
        let sql = format!("DELETE FROM {}", self.db.grammar().quote(table));
        self.db.run(&sql).await.map_err(|source| Error::Truncate {
            table: table.to_owned(),
            source,
        })?;
        tracing::info!("Table {table} truncated");
        Ok(())
    }
}
