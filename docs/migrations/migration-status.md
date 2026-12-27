---
title: Migration status
description: See which migrations ran, and stop a release when one did not.
---

# Migration status

```rust
use rustpackx_migration::{Migrator, Result};

async fn show(migrator: &Migrator) -> Result<()> {
    for migration in migrator.status().await? {
        match migration.batch {
            Some(batch) => println!("{} ran in batch {batch}", migration.name),
            None => println!("{} did not run yet", migration.name),
        }
    }
    Ok(())
}
```

| Field | What it is |
|---|---|
| `name` | The name |
| `applied` | Whether it ran |
| `batch` | In which [batch](batch-tracking.md) |
| `applied_at` | When, such as `2026-12-27 13:20:48`, in UTC |

It changes nothing, takes no lock, and does not create the table `migrations`. A migration that ran
but is not registered is not in the list.

## On the command line

```sh
cargo run --bin migrator -- migrate:status
```

```text
Migration                               Status    Batch   Applied At
20240101000001_create_users_table       Applied   1       2026-12-27 13:20:48
20240101000002_create_posts_table       Pending
```

With `--check`, the exit code is 1 when a migration did not run yet. A server can wait for that
before it starts:

```sh
until migrator migrate:status --check; do sleep 2; done
```

## In a health check

A server that needs all migrations can say that it is not ready:

```rust
use rustpackx_migration::{Migrator, Result};

async fn is_ready(migrator: &Migrator) -> Result<bool> {
    let migrations = migrator.status().await?;
    Ok(migrations.iter().all(|migration| migration.applied))
}
```
