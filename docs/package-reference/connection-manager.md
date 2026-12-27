---
title: Connection manager
description: All methods of Manager, ConnectionConfig and Config.
---

# Connection manager

The complete text is on [docs.rs](https://docs.rs/rustpackx-migration).

| `database::Manager` | |
|---|---|
| `Manager::new()` | An empty one |
| `add_connection(name, config)` | Adds a connection, without connecting |
| `set_default(name)` | Changes the default |
| `connection(name)`, `default_connection()` | [Connect](../connections/connection-manager.md), and return a `Db` |
| `close()` | Closes all of them |

| `database::ConnectionConfig` | |
|---|---|
| `driver`, `host`, `port`, `database`, `username`, `password` | Where the database is |
| `max_open_conns`, `conn_max_lifetime`, `max_idle_conns` | [The pool](../connections/pool-configuration.md) |
| `options` | [Other settings](../configuration/index.md#options) |

Its `Debug` leaves out the password and the options.

| `config::Config`, with the feature `cli` | |
|---|---|
| `Config::load(path)` | Reads [`migration.json`](../configuration/index.md) |
| `Config::load_settings(path)` | The same, without the connections |
| `Config::from_env()` | Reads the variables `GOMIGRATE_*` |
| `validate()` | Checks everything |
| `manager()` | Checks everything, and makes a `Manager` |
