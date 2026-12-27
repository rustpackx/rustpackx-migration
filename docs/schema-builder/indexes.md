---
title: Indexes
description: Normal, unique, fulltext and spatial indexes, and their names.
---

# Indexes

```rust
use rustpackx_migration::schema::Blueprint;

fn define(bp: &mut Blueprint) {
    bp.string("email", 255);
    bp.string("first_name", 100);
    bp.string("last_name", 100);

    bp.unique_index(["email"]);
    bp.index(["last_name", "first_name"]).named("idx_full_name");
}
```

They work in [`create`](creating-tables.md) and in [`alter`](altering-tables.md).

| Method | Automatic name | |
|---|---|---|
| `index(["a", "b"])` | `idx_{table}_a_b` | |
| `unique_index(["a"])` | `uniq_{table}_a` | Refuses a combination that another row has |
| `fulltext_index(["a"])` | `ft_{table}_a` | To search for words. On PostgreSQL it is for English |
| `spatial_index(["a"])` | `sp_{table}_a` | For places and shapes. Make the column with [your own SQL](utility-operations.md#your-own-sql) |

SQLite has no fulltext and spatial indexes, so these are an error there.

`.named("...")` gives an index another name. The name can have 63 characters on PostgreSQL and 64 on
MySQL, which a long table with several columns can reach.

To drop one, give its name:

```rust
use rustpackx_migration::{Result, Schema};

async fn drop_index(s: &mut Schema<'_>) -> Result<()> {
    s.alter("users", |bp| bp.drop_index("idx_full_name")).await
}
```

For everything else, such as `DESC` or an index on a part of the rows, use
[your own SQL](utility-operations.md#your-own-sql).
