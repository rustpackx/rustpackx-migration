---
title: Installation
description: Add rustpackx-migration to your project, and install the command line tool.
---

# Installation

You need Rust 1.94 or newer.

## The library

```toml
[dependencies]
rustpackx-migration = { version = "0.1", features = ["postgres"] }
sqlx = { version = "0.9", features = ["postgres", "runtime-tokio", "tls-rustls-ring"] }
```

Use version 0.9 of `sqlx`, the same as this library, because you pass its connections.

| Feature | What it does |
|---|---|
| `postgres`, `mysql`, `sqlite` | The databases. At least one is required |
| `cli` | The [command line tool](../cli/index.md), and its [configuration](../configuration/index.md). It uses Tokio |
| `time` | Accepts dates and times of the crate [`time`](https://docs.rs/time) as a default value and in rows, and makes them up |

MySQL 8.4 only accepts a password over an encrypted connection, so it needs one of the `tls-*`
features of `sqlx`.

## The command line tool

It makes new projects, and writes new migrations, seeders and factories. Use the feature of your
database:

```sh
cargo install rustpackx-migration --features cli,postgres
rustpackx-migration version
```

The installed tool does not know your migrations. Your own project has a program for that, which
`init` makes for you: see [Building your CLI](building-your-cli.md).
