---
title: Quick start
description: From an empty project to a table in the database.
---

# Quick start

This makes a project for PostgreSQL. You need the [command line tool](installation.md#the-command-line-tool),
and a database that is running.

## 1. Make the project

```sh
cargo new shop
cd shop
rustpackx-migration init
```

`init` makes the folders, the program `src/bin/migrator.rs`, and `migration.json`. It also shows
the `cargo add` commands for the libraries. They are for MySQL, so use `postgres` in them here:

```sh
cargo add rustpackx-migration --features cli,postgres
cargo add sqlx --no-default-features --features postgres,runtime-tokio,tls-rustls-ring
cargo add tokio --features macros,rt-multi-thread
```

## 2. Say where the database is

Change `migration.json`:

```json
{
  "connections": {
    "default": {
      "driver": "postgres",
      "host": "127.0.0.1",
      "port": 5432,
      "database": "shop",
      "username": "postgres",
      "password": "${DB_PASSWORD}"
    }
  }
}
```

`${DB_PASSWORD}` is a variable of the environment, so the password does not end up in Git.

## 3. Write a migration

```sh
rustpackx-migration make:migration create_products_table --create products
```

This makes a file in `database/migrations`, and adds it to the list in `mod.rs` there. Add the
columns:

```rust
use rustpackx_migration::{Migration, Result, Schema};

pub struct CreateProductsTable;

impl Migration for CreateProductsTable {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.create("products", |bp| {
            bp.id();
            bp.string("name", 255);
            bp.decimal("price", 10, 2);
            bp.integer("stock").default(0);
            bp.timestamps();
        })
        .await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.drop("products").await
    }
}
```

## 4. Run it

```sh
cargo run --bin migrator -- migrate
```

```text
Migrated:    2026_12_27_132048_7950_create_products_table (12ms)
```

The table is there. These commands show what ran, and undo it:

```sh
cargo run --bin migrator -- migrate:status
cargo run --bin migrator -- migrate:rollback
```

## Without the command line tool

Your application can also run the migrations itself, for example when it starts:
[Running migrations](../migrations/running-migrations.md). Then you need neither the program
`migrator` nor `migration.json`.
