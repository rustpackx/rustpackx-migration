---
title: Drivers
description: What to know about the connections of PostgreSQL, MySQL and SQLite.
---

# Drivers

SQLx has the drivers. Enable the feature of your database in both crates:

| Database | Feature | `driver` in the file | URL for SQLx |
|---|---|---|---|
| PostgreSQL | `postgres` | `postgres` | `postgres://user:secret@127.0.0.1/shop` |
| MySQL | `mysql` | `mysql` | `mysql://user:secret@127.0.0.1/shop` |
| SQLite | `sqlite` | `sqlite` or `sqlite3` | `sqlite://shop.db?mode=rwc` |

`mode=rwc` makes the file when it does not exist. With `migration.json`, that always happens.

You choose how SQLx encrypts connections with one of its features, such as `tls-rustls-ring` or
`tls-native-tls`. MySQL 8.4 needs one, because it only accepts a password over an encrypted
connection.

## Two kinds of connection

A pool that you make yourself has the settings of SQLx. A connection of a
[manager](connection-manager.md), which the command line tool uses, follows the Go version:

| | Your own pool | Manager and command line |
|---|---|---|
| PostgreSQL | Encrypted when the server can do that | Not encrypted, unless `sslmode` says so |
| MySQL | Time zone UTC, and `\|\|` joins two texts | The time zone and `sql_mode` of the server |
| SQLite | Checks foreign keys | Does not check them, unless `_pragma` says so |

[Options](../configuration/index.md#options) has the names of these settings.

## Several databases in one program

Enable several features. `Migrator::new` takes a `PgPool`, a `MySqlPool`, a `SqlitePool`, or a `Db`,
which is one of these three. So a function that takes `impl Into<Db>` works with all of them:

```rust
use rustpackx_migration::{Db, Migrator, Result};

async fn migrate(pool: impl Into<Db>) -> Result<()> {
    Migrator::new(pool).up().await
}
```

In a migration, [`dialect`](../migrations/defining-migrations.md#one-migration-for-several-databases)
says which database it is.
