---
title: Registering migrations
description: Give the migrations of a folder to the migrator, or start in a database that has tables already.
---

# Registering migrations

## The list of a folder

`migrations!` in the `mod.rs` of the folder has a line for every file: its name, and the type in it.

```rust,ignore
// database/migrations/mod.rs
rustpackx_migration::migrations![
    m20260101120000_create_users_table::CreateUsersTable,
    m20260102090000_create_posts_table::CreatePostsTable,
];
```

`make:migration` adds the line for you. The name of the migration is that of the file, without the
`m`. The function `all` has all of them:

```rust,ignore
let mut migrator = Migrator::new(pool);
migrator.register_all(migrations::all())?;
```

The order in the list does not matter, because the time in the name decides.

A file that is not in the list is not compiled, and nothing tells you. That happens when you copy a
file by hand, or lose a line in a merge.

## One at a time

Without the macro, you give the name yourself:

```rust
use rustpackx_migration::{Migration, Migrator, Result, Schema};

struct CreateTagsTable;

impl Migration for CreateTagsTable {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.create("tags", |bp| _ = bp.id()).await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.drop("tags").await
    }
}

fn register(migrator: &mut Migrator) -> Result<()> {
    migrator.register("20260103080000_create_tags_table", CreateTagsTable)
}
```

A type can also have fields here, for a migration that needs a value from your program. The macro
only takes types without fields.

## Errors

| Error | When |
|---|---|
| `Error::InvalidMigrationName` | The name has no time, or other characters than it should |
| `Error::DuplicateMigration` | There is a migration with this name already |

## A database that has tables already

`up` runs everything that is not in the table `migrations`. When the tables are there already, for
example because another tool made them, put the names in it yourself. First make the table:

```sh
cargo run --bin migrator -- migrate:install
```

Then add a row for every migration whose tables exist:

```sql
INSERT INTO migrations (migration, batch) VALUES ('20260101120000_create_users_table', 1);
```

### From the migrations of SQLx

`sqlx migrate` and `sqlx::migrate!` have a table `_sqlx_migrations`. Give each new migration the name
of its old file: `20260101120000_create_users_table.sql` becomes
`m20260101120000_create_users_table.rs`. Then this takes over what ran, on PostgreSQL and MySQL:

```sql
INSERT INTO migrations (migration, batch)
SELECT concat(version, '_', replace(description, ' ', '_')), 1
FROM _sqlx_migrations
WHERE success;
```

SQLite writes it as `version || '_' || replace(description, ' ', '_')`. Compare the tables of a new
database with those that you have before you do this in production.

Two things are different from SQLx. There is no checksum, so a migration that you change after it ran
is not an error. And a migration in the table that your program does not have is not an error either,
as with `set_ignore_missing(true)`.
