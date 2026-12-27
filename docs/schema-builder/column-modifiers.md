---
title: Column modifiers
description: Allow NULL, give a default value, and make a column unique or the primary key.
---

# Column modifiers

They come after the column, and you can use several:

```rust
use rustpackx_migration::{Result, Schema};

async fn create_products(s: &mut Schema<'_>) -> Result<()> {
    s.create("products", |bp| {
        bp.id();
        bp.string("sku", 40).unique();
        bp.string("name", 255);
        bp.text("description").nullable();
        bp.integer("stock").unsigned().default(0);
        bp.boolean("active").default(true);
        bp.timestamp("listed_at").default_raw("CURRENT_TIMESTAMP");
    })
    .await
}
```

| Method | What it does |
|---|---|
| `nullable()` | Allows `NULL`. **Without it, a column is `NOT NULL`** |
| `default(value)` | The value of a row that does not give one |
| `default_raw(sql)` | The same, with an SQL expression. It is not quoted or checked |
| `primary()` | The primary key. On several columns, they form it together |
| `unique()` | Refuses a value that another row has |
| `unsigned()` | No negative numbers, and twice as large ones. Only MySQL has it, and the others ignore it |
| `auto_increment()` | Gives every new row the next number. MySQL and SQLite need `primary()` too |

## Default values

`default` takes a text, a number, a `bool`, or an `Option` of those, in which `None` is `NULL`. With
the feature `time` it also takes a `time::Date` and a `time::OffsetDateTime`. Text is quoted, so it
can have any character.

Your own type works too, with a `From`:

```rust
use rustpackx_migration::schema::{Blueprint, DefaultValue};

enum Status {
    Draft,
    Published,
}

impl From<Status> for DefaultValue {
    fn from(status: Status) -> Self {
        match status {
            Status::Draft => "draft".into(),
            Status::Published => "published".into(),
        }
    }
}

fn define(bp: &mut Blueprint) {
    bp.enum_("status", ["draft", "published"]).default(Status::Draft);
    bp.enum_("visible_as", ["draft", "published"]).default(Status::Published);
}
```

## A primary key of several columns

```rust
use rustpackx_migration::schema::Blueprint;

fn define(bp: &mut Blueprint) {
    bp.big_integer("post_id").unsigned().primary();
    bp.big_integer("tag_id").unsigned().primary();
}
```
