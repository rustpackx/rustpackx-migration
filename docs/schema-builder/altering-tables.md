---
title: Altering tables
description: Add, rename and drop columns, indexes and foreign keys of a table that exists.
---

# Altering tables

```rust
use rustpackx_migration::{Result, Schema};

async fn change_users(s: &mut Schema<'_>) -> Result<()> {
    s.alter("users", |bp| {
        bp.string("phone", 20).nullable();
        bp.rename_column("name", "full_name");
        bp.drop_column("age");
        bp.drop_index("idx_users_email");
        bp.index(["phone"]);
    })
    .await
}
```

| Method | |
|---|---|
| Every [column type](column-types.md) | Adds a column |
| `drop_column(name)` | Drops a column, with what is in it |
| `rename_column(from, to)` | Changes the name of a column |
| `index`, `unique_index`, `fulltext_index`, `spatial_index` | Adds an [index](indexes.md) |
| `drop_index(name)` | Drops an index |
| `foreign(column)` | Adds a [foreign key](foreign-keys.md) |
| `drop_foreign(name)` | Drops a foreign key |

The order is always: new columns, drops and renames, the primary key, indexes, foreign keys. So the
index above can use the new column. Only a column that takes the name of one that you dropped or
renamed before it comes after those.

A new column in a table with rows needs `nullable()` or a
[default](column-modifiers.md), because the rows that are there have no value for it.

There is no method that changes the type of a column, because it is different on every database. Use
[your own SQL](utility-operations.md#your-own-sql):

```rust
use rustpackx_migration::schema::Dialect;
use rustpackx_migration::{Result, Schema};

async fn longer_titles(s: &mut Schema<'_>) -> Result<()> {
    match s.dialect() {
        Dialect::Postgres => {
            s.raw_exec("ALTER TABLE posts ALTER COLUMN title TYPE varchar(500)").await
        }
        Dialect::MySql => s.raw_exec("ALTER TABLE posts MODIFY title varchar(500) NOT NULL").await,
        // Every text of SQLite can be of any length.
        Dialect::Sqlite => Ok(()),
    }
}
```

## What SQLite cannot do

These are an error, `Error::InvalidSchema`, before anything runs:

- Add a primary key to a table that exists
- Drop a foreign key
- Add a foreign key to a column that exists. One for a column in the same `alter` is fine

Make a new table with the right definition, copy the rows, and rename it.
