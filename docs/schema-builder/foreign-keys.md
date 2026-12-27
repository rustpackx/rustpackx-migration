---
title: Foreign keys
description: Only allow values that exist in another table.
---

# Foreign keys

```rust
use rustpackx_migration::{Result, Schema};

async fn create_posts(s: &mut Schema<'_>) -> Result<()> {
    s.create("posts", |bp| {
        bp.id();
        bp.big_integer("user_id").unsigned();
        bp.big_integer("category_id").unsigned().nullable();

        bp.foreign("user_id").references("id").on("users").on_delete_action("CASCADE");
        bp.foreign("category_id").references("id").on("categories").on_delete_action("SET NULL");
    })
    .await
}
```

| Method | |
|---|---|
| `foreign(column)` | The column of this table |
| `references(column)` | The column of the other table. Required |
| `on(table)` | The other table. Required |
| `on_delete_action(action)` | What happens to this row when the other one is deleted |
| `on_update_action(action)` | What happens when that column changes |

The actions are those of the database: `CASCADE`, `SET NULL`, `RESTRICT` and `NO ACTION`. They are
not checked.

- The two columns need the same type. For `id()`, that is `big_integer(...).unsigned()`.
- The other table has to exist, so its migration needs an earlier time.
- The name is `fk_{table}_{column}`. `drop_foreign("fk_posts_user_id")` in an
  [`alter`](altering-tables.md) drops it.
- PostgreSQL and SQLite make no index for a foreign key. Add one with [`index`](indexes.md) when the
  table gets large.

**SQLite does not check foreign keys** in every setup. A pool of SQLx does. The
[command line tool](../configuration/index.md#options) only does with `_pragma` in its options.
