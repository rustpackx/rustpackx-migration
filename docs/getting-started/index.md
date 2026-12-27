---
title: Introduction
description: What rustpackx-migration does, and which databases it supports.
---

# Introduction

A migration is a small Rust type that changes the database, and can undo that change. All
migrations together are the history of your tables, in Git next to the code that uses them.

```rust
use rustpackx_migration::{Migration, Result, Schema};

pub struct CreateUsersTable;

impl Migration for CreateUsersTable {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.create("users", |bp| {
            bp.id();
            bp.string("name", 255);
            bp.string("email", 255).unique();
            bp.timestamps();
        })
        .await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.drop("users").await
    }
}
```

## What it has

- **[A schema builder](../schema-builder/creating-tables.md)** that writes the SQL for your
  database. For everything else, there is [your own SQL](../schema-builder/utility-operations.md#your-own-sql).
- **[A transaction](../migrations/transactions.md)** around every migration, together with the note
  that it ran.
- **[Rollback](../migrations/rollback.md)** by batch or by number.
- **[A lock](../migrations/concurrency-and-locking.md)**, so that several servers can start at the
  same time.
- **[A dry-run](../migrations/running-migrations.md#dry-run)** that shows the SQL.
- **[Seeders](../seeders/defining-seeders.md)** that run in the right order, and
  **[factories](../factories/creating-factories.md)** with made-up data.
- **[A command line tool](../cli/index.md)** with your migrations in it.

It needs a pool of SQLx and nothing else, so it works with every web framework, and
[without one](../framework-integration/without-framework.md).

## Databases

| Database | Feature | Tested with |
|---|---|---|
| PostgreSQL | `postgres` | 18 |
| MySQL | `mysql` | 8.4 |
| SQLite | `sqlite` | The version in SQLx |

## Coming from Go

The Go version uses the same table, names and lock, and the command line tools read the same
`migration.json`. So Rust can go on in a database where Go stopped, and both can work on one
database. [PARITY.md](https://github.com/rustpackx/rustpackx-migration/blob/main/PARITY.md) lists
every difference.
