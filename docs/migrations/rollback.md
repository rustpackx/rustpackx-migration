---
title: Rollback
description: Undo the last batch, or a number of migrations.
---

# Rollback

| Rust | Command line | What it does |
|---|---|---|
| `rollback(0)` | `migrate:rollback` | Undoes the last [batch](batch-tracking.md) |
| `rollback(3)` | `migrate:rollback --step 3` | Undoes the last 3 migrations |

```rust
use rustpackx_migration::{Migrator, Result};

async fn undo_the_last_deploy(migrator: &Migrator) -> Result<()> {
    migrator.rollback(0).await
}
```

It calls `down` of each migration and removes its name from the table, in one transaction. The order
starts with the last batch, and in a batch with the newest migration.

When it has to undo a migration that is not registered, nothing is undone, and you get
`Error::MigrationNotFound`. That happens when you go back to an older version of your application
first. Undo the migrations with the version that has them.

`rollback(3)` can undo a part of a batch. To undo everything, there is
[`reset`](reset-refresh-fresh.md).
