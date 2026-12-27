---
title: Defining migrations
description: The trait Migration, the names of migrations, and your own SQL for each database.
---

# Defining migrations

## The trait

A migration is a type with two methods. `up` makes the change, and `down` undoes it:

```rust
use rustpackx_migration::{Migration, Result, Schema};

pub struct AddPhoneToUsersTable;

impl Migration for AddPhoneToUsersTable {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.alter("users", |bp| {
            bp.string("phone", 20).nullable();
            bp.index(["phone"]);
        })
        .await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.alter("users", |bp| {
            bp.drop_index("idx_users_phone");
            bp.drop_column("phone");
        })
        .await
    }
}
```

`make:migration add_phone_to_users_table --table users` writes such a file, with the methods still
empty.

A migration can do more than one thing. They run in one
[transaction](transactions.md), except on MySQL: change one table in each migration there.

When a change cannot be undone, say so. Then a rollback stops there, and the migration stays
applied:

```rust
use rustpackx_migration::{Error, Migration, Result, Schema};

pub struct DropOldLogins;

impl Migration for DropOldLogins {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.drop("old_logins").await
    }

    async fn down(&self, _s: &mut Schema<'_>) -> Result<()> {
        Err(Error::other("the old logins are gone; restore a backup"))
    }
}
```

## Names

The name starts with a time, and that decides the order. There are two forms:

| Form | Example |
|---|---|
| `YYYYMMDDHHMMSS_description` | `20260101120000_create_users_table` |
| `YYYY_MM_DD_HHMMSS_RRRR_description` | `2026_01_01_120000_4821_create_users_table` |

`RRRR` is a random number, so that two people who make a migration in the same second get different
names. `make:migration` uses this form. The description has lowercase letters, digits and
underscores.

The database remembers a migration by its name, and by nothing else. So do not change the name of one
that ran. **A change inside it does nothing** where it ran already, and nothing tells you: write a new
migration.

## One migration for several databases

The [schema builder](../schema-builder/creating-tables.md) writes other SQL for every database. For
your own SQL, `dialect` says which database it is:

```rust
use rustpackx_migration::schema::Dialect;
use rustpackx_migration::{Migration, Result, Schema};

pub struct IndexWaitingJobs;

impl Migration for IndexWaitingJobs {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        let columns = match s.dialect() {
            // MySQL cannot leave rows out of an index.
            Dialect::MySql => "(done_at, due_at)",
            _ => "(due_at) WHERE done_at IS NULL",
        };
        s.raw_exec(&format!("CREATE INDEX jobs_waiting ON jobs {columns}")).await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.alter("jobs", |bp| bp.drop_index("jobs_waiting")).await
    }
}
```
