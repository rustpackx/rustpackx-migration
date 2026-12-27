---
title: Many rows
description: Add thousands of rows with a few statements.
---

# Many rows

```rust
use rustpackx_migration::{Db, Result, record};

async fn add_products(db: &Db) -> Result<()> {
    let products = (1..=10_000).map(|number| {
        record! {
            "sku" => format!("P-{number:05}"),
            "stock" => number % 50,
            "active" => true,
            "description" => None::<&str>,
        }
    });
    db.create_many("products", products).await
}
```

`create_many` adds 500 rows with every statement, or less when the database does not allow that many
values. `create_many_in_chunks("products", products, 100)` takes another number.

- All rows need the same columns. That is checked before anything is added.
- No rows at all is an error, `Error::InvalidRecords`.
- The statements do not run in one transaction. When one fails, the rows before it stay, and
  `Error::CreateMany` says which rows failed.

## Values

| Rust | |
|---|---|
| `bool`, all integers, `f32`, `f64` | |
| `&str`, `String` | **Works for every type of column**, such as `uuid`, `json`, `decimal` and `timestamp` |
| `Vec<u8>` | Bytes |
| `Option<T>` | `None` is `NULL` |
| `time::Date`, `time::OffsetDateTime` | With the feature `time` |

A type of your own works with a `From` for `Value`. For anything that has a text, use that:
`"id" => uuid.to_string()`.

## Your own types

With a `From` for `Record`, `create_many` takes your type:

```rust
use rustpackx_migration::seeder::Record;
use rustpackx_migration::{Db, Result, record};

struct User {
    name: String,
    email: String,
}

impl From<User> for Record {
    fn from(user: User) -> Self {
        record! { "name" => user.name, "email" => user.email }
    }
}

async fn add_users(db: &Db, users: Vec<User>) -> Result<()> {
    db.create_many("users", users).await
}
```

[Factories](../factories/creating-factories.md) make such values with made-up data.
