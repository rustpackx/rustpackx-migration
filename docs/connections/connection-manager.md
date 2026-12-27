---
title: Connection manager
description: Several databases with names, from a file or from your own code.
---

# Connection manager

One database needs no manager: give the pool of SQLx to the
[migrator](../migrations/running-migrations.md). For several databases, a `Manager` has a name for
each, and connects to one when you ask for it:

```rust
use rustpackx_migration::database::{ConnectionConfig, Manager};
use rustpackx_migration::{Migrator, Result};

async fn use_two_databases() -> Result<()> {
    let mut manager = Manager::new();
    manager.add_connection("primary", ConnectionConfig {
        driver: "postgres".to_owned(),
        host: "127.0.0.1".to_owned(),
        database: "shop".to_owned(),
        username: "app".to_owned(),
        password: "secret".to_owned(),
        ..ConnectionConfig::default()
    })?;
    manager.add_connection("reports", ConnectionConfig {
        driver: "sqlite".to_owned(),
        database: "reports.db".to_owned(),
        ..ConnectionConfig::default()
    })?;

    Migrator::new(manager.default_connection().await?).up().await?;
    manager.connection("reports").await?.execute("DELETE FROM old").await?;
    manager.close().await;
    Ok(())
}
```

| Method | |
|---|---|
| `add_connection(name, config)` | Adds a connection, without connecting. The first one becomes the default |
| `set_default(name)` | Changes the default |
| `connection(name)` | Connects the first time, and returns the same pool after that |
| `default_connection()` | The same, for the default |
| `close()` | Closes all of them |

You get a `Db`, which goes into `Migrator::new` and `Runner::new`. The pool of SQLx is in it:
`db.postgres()`, `db.mysql()` or `db.sqlite()`.

## From migration.json

With the feature `cli`, the [file of the command line tool](../configuration/index.md) makes a
manager:

```rust
use rustpackx_migration::Result;
use rustpackx_migration::config::Config;

async fn clean_up() -> Result<()> {
    let manager = Config::load("migration.json")?.manager()?;
    manager.connection("reports").await?.execute("DELETE FROM old").await?;
    manager.close().await;
    Ok(())
}
```

## Migrations for each database

Give each database a folder of its own, and a migrator of its own:

```rust,ignore
let mut primary = Migrator::new(manager.connection("primary").await?);
primary.register_all(migrations::primary::all())?;
primary.up().await?;

let mut reports = Migrator::new(manager.connection("reports").await?);
reports.register_all(migrations::reports::all())?;
reports.up().await?;
```

The command line tool only uses the default connection.

## Errors

| Error | When |
|---|---|
| `Error::ConnectionNotFound` | There is no connection with that name |
| `Error::NoDefaultConnection` | The manager is empty |
| `Error::ConnectionFailed` | The database cannot be reached, or does not accept the user |
| `Error::DriverNotFound` | The driver is unknown, or its feature is not enabled |
