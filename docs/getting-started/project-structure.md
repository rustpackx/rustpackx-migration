---
title: Project structure
description: Where migrations, seeders and factories go.
---

# Project structure

`init` makes this. The folders are the same as in go-migration:

```text
shop/
├── Cargo.toml
├── migration.json                  the database, for the command line tool
├── database/
│   ├── migrations/
│   │   ├── mod.rs                  the list of migrations
│   │   └── m2026_12_27_132048_7950_create_users_table.rs
│   ├── seeders/
│   │   ├── mod.rs                  the list of seeders
│   │   └── user_seeder.rs
│   └── factories/
│       ├── mod.rs
│       └── user_factory.rs
└── src/
    ├── bin/migrator.rs             the command line tool with your migrations in it
    └── main.rs
```

`migration_dir`, `seeder_dir` and `factory_dir` in `migration.json` say where `make:*` writes, when
you want other folders.

## The lists

Rust runs nothing before `main`, so a file has to be in a list. `make:migration` and `make:seeder`
add the line:

```rust,ignore
// database/migrations/mod.rs
rustpackx_migration::migrations![
    m2026_12_27_132048_7950_create_users_table::CreateUsersTable,
    m2026_12_28_090000_1234_create_posts_table::CreatePostsTable,
];
```

The macro writes the `mod` line of every file, and a function `all` that returns the migrations.
The file name has an extra `m` in front, because a module in Rust cannot start with a digit.

The folder `database` is not in `src`, so a program includes it with a path:

```rust,ignore
// src/bin/migrator.rs
#[path = "../../database/migrations/mod.rs"]
mod migrations;
```

`cargo fmt` does not find modules inside a macro. Format these files with
`rustfmt --edition 2024 database/*/*.rs`.

## Workspaces

In a workspace, a crate with only the migrations is easy to share between programs and tests:

```rust,ignore
// crates/migrations/src/lib.rs
rustpackx_migration::migrations![
    m20260101120000_create_users_table::CreateUsersTable,
];

pub async fn run(db: impl Into<rustpackx_migration::Db>) -> rustpackx_migration::Result<()> {
    let mut migrator = rustpackx_migration::Migrator::new(db);
    migrator.register_all(all())?;
    migrator.up().await
}
```
