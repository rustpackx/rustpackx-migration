---
title: Reset, refresh and fresh
description: Undo everything, or start again from nothing.
---

# Reset, refresh and fresh

| Rust | Command line | What it does |
|---|---|---|
| `reset()` | `migrate:reset` | Calls `down` of all migrations |
| `refresh()` | `migrate:refresh` | The same, and runs all of them again |
| `fresh()` | `migrate:fresh` | **Drops everything**, and runs all migrations |

These delete your data, so they are for development and tests. On the command line, `migrate:reset`
and `migrate:fresh` ask first, unless you use `--force`. `migrate:refresh` does not ask.

## Which one

`refresh` tests your `down` methods: when one leaves something behind, running `up` again fails. That
makes it a good test for all your migrations:

```rust,ignore
#[tokio::test]
async fn migrations_can_be_undone() -> rustpackx_migration::Result<()> {
    let mut migrator = Migrator::new(empty_database().await);
    migrator.register_all(migrations::all())?;
    migrator.up().await?;
    migrator.refresh().await
}
```

`fresh` does not use `down`. It also works when a migration is broken, or when you changed one that
ran already.

## What fresh drops

| Database | |
|---|---|
| PostgreSQL | The current schema, the first one in the `search_path`, with **everything** in it, also types and functions. Then it makes an empty schema with that name |
| MySQL | All tables and views of the database |
| SQLite | All tables and views in the file |

Tables that no migration made are gone too. A table `migrations` with a schema, such as
`app.migrations`, is dropped as well, so that everything runs again.
