---
title: Running migrations
description: Run what did not run yet, show the SQL first, and follow the progress.
---

# Running migrations

```rust,ignore
// src/main.rs
#[path = "../database/migrations/mod.rs"]
mod migrations;

use rustpackx_migration::Migrator;
use sqlx::PgPool;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPool::connect("postgres://postgres:secret@127.0.0.1/shop").await?;

    let mut migrator = Migrator::new(pool.clone());
    migrator.register_all(migrations::all())?;
    migrator.up().await?;

    // Start your application with `pool`.
    Ok(())
}
```

On the command line it is `cargo run --bin migrator -- migrate`.

## What happens

1. It takes the [lock](concurrency-and-locking.md), so that other processes wait.
2. It creates the table [`migrations`](batch-tracking.md) if there is none.
3. It runs every migration that is not in that table, the oldest first. Each one has a
   [transaction](transactions.md) of its own.
4. It writes the name in the table, in the same transaction.
5. It releases the lock.

When a migration fails, it stops. The migrations before it stay, and the next `up` starts with the
one that failed. When there is nothing to do, `up` does nothing, so you can call it every time that
your application starts.

A migration that is older than the last one that ran also runs. That happens when somebody merges a
branch from last week.

## Dry-run

`with_dry_run` writes the SQL to a file, the terminal or anything else that is `Write`, and does not
change the database:

```rust
use rustpackx_migration::{Db, Migrator, Result};

async fn show(pool: impl Into<Db>) -> Result<()> {
    Migrator::new(pool).with_dry_run(std::io::stdout()).up().await
}
```

```text
-- Migration: 20260101120000_create_users_table
CREATE TABLE "users" ("id" BIGSERIAL, "email" VARCHAR(255) NOT NULL, PRIMARY KEY ("id"));
CREATE UNIQUE INDEX "uniq_users_email" ON "users" ("email");
```

- It reads which migrations ran, so the table for that has to exist: call `install()` once, without
  the dry-run.
- [`has_table` and `has_column`](../schema-builder/utility-operations.md#look-before-you-change) are
  always `false`, and show the query that they would run.
- [Hooks](../hooks/index.md) do not run.

On the command line, `--dry-run` does this for `migrate`, `migrate:rollback`, `migrate:reset`,
`migrate:refresh` and `migrate:fresh`.

## Progress

```rust
use rustpackx_migration::{Db, Migrator};

fn migrator(pool: impl Into<Db>) -> Migrator {
    Migrator::new(pool).with_progress(|event| {
        let number = event.index + 1;
        println!("{number}/{} {} ({:?})", event.total, event.name, event.duration);
    })
}
```

It is called after every migration that ran or was undone, also in a dry-run. `event.direction` says
which of the two.
