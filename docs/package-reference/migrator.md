---
title: Migrator
description: All methods of the migrator, and the types that go with it.
---

# Migrator

The complete text is on [docs.rs](https://docs.rs/rustpackx-migration).

## Make one

| | |
|---|---|
| `Migrator::new(pool)` | Takes a `PgPool`, `MySqlPool`, `SqlitePool` or `Db` |
| `with_table_name("app.migrations")` | [Another table](../migrations/batch-tracking.md#another-name) |
| `with_dry_run(output)` | [Only shows the SQL](../migrations/running-migrations.md#dry-run) |
| `with_progress(function)` | [Called after every migration](../migrations/running-migrations.md#progress) |
| `with_lock_timeout(duration)`, `without_lock()` | [The lock](../migrations/concurrency-and-locking.md#settings) |
| `register(name, migration)` | [Adds one migration](../migrations/registering-migrations.md) |
| `register_all(migrations::all())` | Adds those of a folder |
| `before_migrate(function)`, `after_migrate(function)` | [Hooks](../hooks/index.md) |

## Use it

| | |
|---|---|
| `up()` | [Runs what did not run yet](../migrations/running-migrations.md) |
| `rollback(steps)` | [Undoes the last batch](../migrations/rollback.md), or that many migrations |
| `reset()`, `refresh()`, `fresh()` | [Undo everything](../migrations/reset-refresh-fresh.md) |
| `status()` | [Which migrations ran](../migrations/migration-status.md) |
| `install()` | Creates the table `migrations` |
| `lock()` | [Takes the lock](../migrations/concurrency-and-locking.md#your-own-work) for your own work |

All of these are `async`, and take `&self`.

## Types

| | |
|---|---|
| `Migration` | The [trait](../migrations/defining-migrations.md) with `up`, `down` and `disable_transaction` |
| `migrations!` | The macro for the [list of a folder](../migrations/registering-migrations.md) |
| `Migrations` | That list. `Migrations::new().with(name, migration)` makes one without the macro |
| `MigrationStatus` | `name`, `applied`, `batch`, `applied_at` |
| `ProgressEvent` | `name`, `index`, `total`, `duration`, `direction` |
| `Direction` | `Up` or `Down` |
| `MigrationLock` | From `lock()`. Release it with `release()` |
| `MigrationError` | `name`, `direction`, `sql`, `position`, `cause` |

`Migrator::DEFAULT_TABLE_NAME` is `migrations`, and `Migrator::DEFAULT_LOCK_TIMEOUT` is 30 seconds.
