---
title: Creating tables
description: Create a table with its columns, indexes and foreign keys.
---

# Creating tables

```rust
use rustpackx_migration::{Result, Schema};

async fn create_posts(s: &mut Schema<'_>) -> Result<()> {
    s.create("posts", |bp| {
        bp.id();
        bp.big_integer("user_id").unsigned();
        bp.string("title", 200);
        bp.text("body").nullable();
        bp.enum_("status", ["draft", "published"]).default("draft");
        bp.timestamps();

        bp.foreign("user_id").references("id").on("users").on_delete_action("CASCADE");
        bp.index(["user_id", "status"]);
    })
    .await
}
```

`bp` is a `Blueprint`. It collects the definition, and `create` turns it into SQL for your database
and runs that. A mistake that it can see, such as a table without columns, is an error before
anything runs.

- [Column types](column-types.md)
- [Column modifiers](column-modifiers.md), such as `nullable` and `default`
- [Indexes](indexes.md)
- [Foreign keys](foreign-keys.md)

On PostgreSQL this runs:

```sql
CREATE TABLE "posts" (
  "id" BIGSERIAL,
  "user_id" BIGINT NOT NULL,
  "title" VARCHAR(200) NOT NULL,
  "body" TEXT,
  "status" VARCHAR(255) CHECK ("status" IN ('draft','published')) NOT NULL DEFAULT 'draft',
  "created_at" TIMESTAMPTZ,
  "updated_at" TIMESTAMPTZ,
  PRIMARY KEY ("id"),
  CONSTRAINT "fk_posts_user_id" FOREIGN KEY ("user_id") REFERENCES "users" ("id") ON DELETE CASCADE
);
CREATE INDEX "idx_posts_user_id_status" ON "posts" ("user_id", "status");
```

Use a [dry-run](../migrations/running-migrations.md#dry-run) to see the SQL of your own migrations.

Names are always quoted. A dot is part of the name, and not a schema: `create("app.users", ...)`
makes a table that is called `app.users`. For another schema, use
[your own SQL](utility-operations.md#your-own-sql) or the `search_path` of the connection.
