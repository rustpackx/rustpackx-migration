---
title: Defining seeders
description: Fill tables with data for development, tests, or a new installation.
---

# Defining seeders

A seeder is a type that adds rows. Only `run` is required:

```rust
// database/seeders/user_seeder.rs
use rustpackx_migration::seeder::Seeder;
use rustpackx_migration::{Db, Result, record};

pub struct UserSeeder;

impl Seeder for UserSeeder {
    async fn run(&self, db: &Db) -> Result<()> {
        let users = [
            record! { "name" => "Ann", "email" => "ann@example.com" },
            record! { "name" => "Ben", "email" => "ben@example.com" },
        ];
        db.create_many("users", users).await
    }
}
```

| Method | |
|---|---|
| `run` | Adds the rows |
| `depends_on` | [Seeders that run first](dependencies.md) |
| `tags` | [Groups](tags.md) |
| `rollback` | [Removes the rows](rollback.md) |

`make:seeder` writes a file with an empty seeder, and adds it to the list:

```rust,ignore
// database/seeders/mod.rs
rustpackx_migration::seeders![
    user_seeder::UserSeeder,
    post_seeder::PostSeeder,
];
```

The name of a seeder is that of its type: `UserSeeder`. `make:seeder user` makes the type `User`; you
can change that in the file and in the list.

## What you can do in it

`Db` is the pool of connections:

| Method | |
|---|---|
| `create_many(table, rows)` | Adds [many rows](batch-insert.md) |
| `execute(sql)` | Runs SQL without parameters, and returns how many rows it changed |
| `postgres()`, `mysql()`, `sqlite()` | The pool of SQLx, or `None` when it is another database |

With the pool you can do everything that SQLx can, also in a transaction:

```rust
use rustpackx_migration::seeder::Seeder;
use rustpackx_migration::{Db, Error, Result};

pub struct SettingSeeder;

impl Seeder for SettingSeeder {
    async fn run(&self, db: &Db) -> Result<()> {
        let pool = db.postgres().ok_or_else(|| Error::other("this needs PostgreSQL"))?;
        let mut transaction = pool.begin().await?;
        sqlx::query("INSERT INTO settings (name, value) VALUES ($1, $2) ON CONFLICT DO NOTHING")
            .bind("currency")
            .bind("IDR")
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(())
    }
}
```

A seeder does not run in a transaction by itself.
