---
title: Running seeders
description: Run all seeders or one of them, from your code or the command line.
---

# Running seeders

```rust,ignore
use rustpackx_migration::seeder::{Registry, Runner};

let mut registry = Registry::new();
registry.register_all(seeders::all())?;
Runner::new(registry, pool).run_all().await?;
```

| Rust | Command line | What it does |
|---|---|---|
| `run_all()` | `db:seed` | Runs all seeders in alphabetical order, each one after those that it [depends on](dependencies.md) |
| `run("PostSeeder")` | `db:seed --class PostSeeder` | Runs one seeder, after all that it depends on |
| `run_by_tag("demo")` | `db:seed --tag demo` | Runs the seeders with this [tag](tags.md), after all that they depend on |
| `rollback("PostSeeder")` | `db:seed:rollback --class PostSeeder` | Calls the [`rollback`](rollback.md) of this one seeder |
| `truncate("posts")` | `db:seed:truncate --table posts` | [Deletes all rows](rollback.md#empty-a-table) of a table |

- **Nothing remembers which seeders ran**, so they run again every time. Use `ON CONFLICT DO NOTHING`
  or empty the table first when that matters.
- It stops when a seeder fails. What the others did stays.
- The command line takes the [lock](../migrations/concurrency-and-locking.md#your-own-work) of the
  migrations. A `Runner` in your own code does not.

What happens goes to the log, with [`tracing`](https://docs.rs/tracing). The command line shows it:

```text
2026-12-27T13:20:48+07:00 [INFO] Running seeder: UserSeeder
2026-12-27T13:20:48+07:00 [INFO] Seeder UserSeeder completed
```

## Without the macro

```rust
use rustpackx_migration::seeder::{Registry, Runner, Seeder};
use rustpackx_migration::{Db, Result};

struct CleanUp;

impl Seeder for CleanUp {
    async fn run(&self, db: &Db) -> Result<()> {
        db.execute("DELETE FROM sessions").await?;
        Ok(())
    }
}

async fn run(db: Db) -> Result<()> {
    let mut registry = Registry::new();
    registry.register("CleanUp", CleanUp)?;
    Runner::new(registry, db).run("CleanUp").await
}
```
