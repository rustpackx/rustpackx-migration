---
title: Concurrency and locking
description: Why several servers can start at the same time, and how to deploy.
---

# Concurrency and locking

Everything that changes the database takes a lock first. When three servers start and all call
`up()`, one of them migrates. The others wait, and then find nothing to do.

| Takes the lock | Does not |
|---|---|
| `up`, `rollback`, `reset`, `refresh`, `fresh`, `install`, also in a dry-run | `status` |
| `db:seed`, `db:seed:rollback` and `db:seed:truncate` on the command line | A `Runner` for seeders in your own code |

| Database | The lock |
|---|---|
| PostgreSQL | An advisory lock, `pg_try_advisory_lock` |
| MySQL | `GET_LOCK`, with the name of the database in it |
| SQLite | None, because only one process can write to the file at a time |

The lock belongs to a connection. When a process disappears, its connection closes and the database
releases the lock. The Go version uses the same lock, so it also waits.

## Settings

```rust
use std::time::Duration;

use rustpackx_migration::{Db, Migrator};

fn patient(pool: impl Into<Db>) -> Migrator {
    // The default is 30 seconds. Zero means to try it once.
    Migrator::new(pool).with_lock_timeout(Duration::from_secs(300))
}

fn alone(pool: impl Into<Db>) -> Migrator {
    // Only when a single process ever migrates.
    Migrator::new(pool).without_lock()
}
```

After that time you get `Error::LockTimeout`. On the command line these are `--lock-timeout 5m` and
`--no-lock`.

## What the pool needs

The lock has a connection of its own, so the pool needs **at least two**. With one, you get
`Error::PoolTooSmall`, and nothing runs.

On PostgreSQL, a tool such as PgBouncer can give every transaction another connection. The lock does
not work then, so let the migrations connect to the database itself.

## Your own work

Use the same lock for other work that should not run at the same time as a migration, such as
seeders in your own code:

```rust
use rustpackx_migration::seeder::Runner;
use rustpackx_migration::{Migrator, Result};

async fn seed(migrator: &Migrator, seeders: &Runner) -> Result<()> {
    let lock = migrator.lock().await?;
    let result = seeders.run_all().await;
    lock.release().await?;
    result
}
```

Do not call `up()` while you have the lock, because it waits for the same one.

## How to deploy

- **Every server migrates when it starts.** This is the simplest. The user of the database needs the
  right to change tables, and a migration that fails stops all new servers.
- **One step before the servers start**, such as a job in Kubernetes. When it fails, the old version
  keeps running. `migrator migrate` does this, and the servers can wait with
  [`migrate:status --check`](migration-status.md#on-the-command-line).

In both, the old version still runs while the tables change. So do not drop or rename a column in the
same release in which the code stops using it. Do that in the next one.
