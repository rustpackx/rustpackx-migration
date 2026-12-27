---
title: Utility operations
description: Drop and rename tables, look what is there, and run your own SQL.
---

# Utility operations

| Method | |
|---|---|
| `drop(table)` | Drops a table. It is an error when there is none |
| `drop_if_exists(table)` | The same, but without that error |
| `rename(from, to)` | Changes the name of a table |
| `has_table(table)` | Whether there is a table with this name |
| `has_column(table, column)` | Whether the table has this column. It is `false` when there is no such table |
| `raw_exec(sql)` | Runs your own SQL |
| `dialect()` | Which database this is |

## Look before you change

```rust
use rustpackx_migration::{Result, Schema};

async fn add_score(s: &mut Schema<'_>) -> Result<()> {
    if !s.has_column("users", "score").await? {
        s.alter("users", |bp| _ = bp.integer("score").default(0)).await?;
    }
    Ok(())
}
```

On PostgreSQL, `has_table` looks in the current schema only, the first one in the `search_path`. In a
[dry-run](../migrations/running-migrations.md#dry-run), both are always `false`.

## Your own SQL

```rust
use rustpackx_migration::{Result, Schema};

async fn up(s: &mut Schema<'_>) -> Result<()> {
    s.raw_exec(
        "CREATE VIEW active_users AS SELECT * FROM users WHERE active;
         UPDATE users SET score = 0 WHERE score IS NULL;",
    )
    .await
}
```

- It may have several statements. The [transaction](../migrations/transactions.md) of the migration
  is around them.
- It has no parameters. Never put input of a user in it.
- For other SQL on each database, use
  [`dialect`](../migrations/defining-migrations.md#one-migration-for-several-databases).
- When a statement fails, the [error](../error-handling/index.md) has its text.
