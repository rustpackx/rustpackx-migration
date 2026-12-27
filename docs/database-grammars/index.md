---
title: Database grammars
description: How the SQL is different on PostgreSQL, MySQL and SQLite.
---

# Database grammars

The connection decides which SQL you get. There is nothing to choose, other than the feature
`postgres`, `mysql` or `sqlite` in your `Cargo.toml`. [Column types](../schema-builder/column-types.md)
has a table with the types.

| | PostgreSQL | MySQL | SQLite |
|---|---|---|---|
| Quotes around a name | `"users"` | `` `users` `` | `"users"` |
| A failed migration leaves nothing behind | yes | [no](../migrations/transactions.md) | yes |
| [Lock](../migrations/concurrency-and-locking.md) | yes | yes | not needed |
| `unsigned()` | ignored | yes | ignored |
| Fulltext index | for English | yes | an error |
| Spatial index | with PostGIS or a built-in shape | yes | an error |
| Add a primary key later | yes | yes | an error |
| Add a foreign key later | yes | yes | only with its column |
| Drop a foreign key | yes | yes | an error |
| [`fresh`](../migrations/reset-refresh-fresh.md#what-fresh-drops) | the current schema | tables and views | tables and views |

The SQL is the same as that of go-migration v1.5.0, letter by letter, except for the differences in
[PARITY.md](https://github.com/rustpackx/rustpackx-migration/blob/main/PARITY.md).

## In a migration

`dialect()` says which database it is, for [your own SQL](../schema-builder/utility-operations.md#your-own-sql):

```rust
use rustpackx_migration::Schema;
use rustpackx_migration::schema::Dialect;

fn text_type(s: &Schema<'_>) -> &'static str {
    match s.dialect() {
        Dialect::Postgres => "citext",
        Dialect::MySql => "varchar(255)",
        Dialect::Sqlite => "text COLLATE NOCASE",
    }
}
```

You cannot add a database of your own.
