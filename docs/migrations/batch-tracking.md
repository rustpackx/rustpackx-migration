---
title: Batch tracking
description: The table that remembers which migrations ran, and in which batch.
---

# Batch tracking

All migrations that run in one `up` are a batch. A rollback undoes the last batch, so it undoes
exactly what the last deploy did.

| Batch | Migration | |
|---|---|---|
| 1 | `20260101120000_create_users_table` | The first deploy |
| 1 | `20260102090000_create_posts_table` | |
| 2 | `20260110100000_add_phone_to_users_table` | The second deploy |

Here `rollback(0)` only undoes the last one. After that, `rollback(0)` undoes both of batch 1.

## The table

| Column | What it is |
|---|---|
| `id` | A number that counts up |
| `migration` | The name, which is unique |
| `batch` | The number of the batch, starting at 1 |
| `created_at` | When it ran |

The migrator creates it when it needs it. `install()` and `migrate:install` only do that. The Go
version uses the same table.

## Another name

```rust
use rustpackx_migration::{Db, Migrator};

fn migrator(pool: impl Into<Db>) -> Migrator {
    Migrator::new(pool).with_table_name("app.migrations")
}
```

The dot separates a schema, which has to exist. On MySQL that is a database. For the command line
tool it is `migration_table` in [`migration.json`](../configuration/index.md).

Two applications that share a database need two names. Their locks are then different too, so they
do not wait for each other.
