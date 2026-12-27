---
title: Column types
description: Every type of column, and what it becomes on PostgreSQL, MySQL and SQLite.
---

# Column types

| Method | PostgreSQL | MySQL | SQLite |
|---|---|---|---|
| `id()` | `BIGSERIAL` | `BIGINT UNSIGNED AUTO_INCREMENT` | `INTEGER ... AUTOINCREMENT` |
| `string(name, length)` | `VARCHAR(n)` | `VARCHAR(n)` | `TEXT` |
| `char(name, length)` | `CHAR(n)` | `CHAR(n)` | `TEXT` |
| `text(name)` | `TEXT` | `TEXT` | `TEXT` |
| `medium_text(name)` | `TEXT` | `MEDIUMTEXT` | `TEXT` |
| `long_text(name)` | `TEXT` | `LONGTEXT` | `TEXT` |
| `tiny_int(name)` | `SMALLINT` | `TINYINT` | `INTEGER` |
| `small_int(name)` | `SMALLINT` | `SMALLINT` | `INTEGER` |
| `integer(name)` | `INTEGER` | `INT` | `INTEGER` |
| `big_integer(name)` | `BIGINT` | `BIGINT` | `INTEGER` |
| `decimal(name, precision, scale)` | `DECIMAL(p, s)` | `DECIMAL(p, s)` | `REAL` |
| `float(name)` | `DOUBLE PRECISION` | `DOUBLE` | `REAL` |
| `boolean(name)` | `BOOLEAN` | `TINYINT(1)` | `INTEGER` |
| `date(name)` | `DATE` | `DATE` | `TEXT` |
| `timestamp(name)` | `TIMESTAMPTZ` | `TIMESTAMP` | `TEXT` |
| `uuid(name)` | `UUID` | `CHAR(36)` | `TEXT` |
| `json(name)` | `JSONB` | `JSON` | `TEXT` |
| `binary(name)` | `BYTEA` | `BLOB` | `BLOB` |
| `enum_(name, values)` | `VARCHAR(255)` with a check | `ENUM` | `TEXT` with a check |

| Method | Adds |
|---|---|
| `timestamps()` | `created_at` and `updated_at`, which can be `NULL` |
| `soft_deletes()` | `deleted_at`, which can be `NULL` |

Good to know:

- `id()` is the primary key. A column that refers to it is `big_integer("user_id").unsigned()`,
  because MySQL wants exactly the same type.
- `decimal` is a `REAL` on SQLite, which rounds. For money, a whole number of cents with
  `big_integer` is exact everywhere.
- A `TIMESTAMP` of MySQL has whole seconds, and ends in 2038.
- `uuid` is text on MySQL. SQLx reads and writes a `uuid::Uuid` there as `BINARY(16)`, so use the type
  `uuid::fmt::Hyphenated` in your queries, or a column of your own type.
- The name `enum_` has an `_` because `enum` is a word of Rust.

## Another type

For a type that is not here, such as `inet`, `citext` or `binary(16)`, add the column with
[your own SQL](utility-operations.md#your-own-sql):

```rust
use rustpackx_migration::{Result, Schema};

async fn create_logins(s: &mut Schema<'_>) -> Result<()> {
    s.create("logins", |bp| {
        bp.id();
        bp.timestamps();
    })
    .await?;
    s.raw_exec("ALTER TABLE logins ADD COLUMN address inet NOT NULL").await
}
```

When most columns of a table need this, write the whole `CREATE TABLE` yourself. With the names of
the types in variables, one text works on several databases:

```rust
use rustpackx_migration::schema::Dialect;
use rustpackx_migration::{Result, Schema};

async fn create_orders(s: &mut Schema<'_>) -> Result<()> {
    let (uuid, time) = match s.dialect() {
        Dialect::MySql => ("binary(16)", "datetime(6)"),
        _ => ("uuid", "timestamptz"),
    };
    s.raw_exec(&format!(
        "CREATE TABLE orders (
            id {uuid} PRIMARY KEY,
            total_amount bigint NOT NULL CHECK (total_amount >= 0),
            created_at {time} NOT NULL
        );
        CREATE INDEX orders_created_at_idx ON orders (created_at DESC);"
    ))
    .await
}
```
