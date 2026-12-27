---
title: Without a framework
description: Migrations in a worker, a command line program, or a test.
---

# Without a framework

The library only needs a pool of SQLx. So everything works the same in a worker, a program for the
command line, or a test:

```rust,ignore
let pool = SqlitePool::connect("sqlite://app.db?mode=rwc").await?;

let mut migrator = Migrator::new(pool.clone());
migrator.register_all(migrations::all())?;
migrator.up().await?;
```

The repository has a [complete example](../../examples/plain/main.rs). It migrates a database in
memory, shows the status, runs a seeder with a factory, and reads the rows:

```sh
cargo run --example plain --features sqlite
```

## In a program that people install

A program with a database of its own, such as a file of SQLite, has nobody who runs migrations. Call
`up()` every time that it starts. When there is nothing to do, that is only a few small queries.

## In tests

Give every test an empty database, and migrate it. With SQLite in memory:

```rust,ignore
async fn database() -> SqlitePool {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await
        .expect("SQLite works");
    let mut migrator = Migrator::new(pool.clone());
    migrator.register_all(migrations::all()).expect("the names are right");
    migrator.up().await.expect("the migrations work");
    pool
}
```

On PostgreSQL and MySQL, make a new database for every test, or use
[`fresh`](../migrations/reset-refresh-fresh.md) before all tests. A test that calls
[`refresh`](../migrations/reset-refresh-fresh.md#which-one) also checks that every `down` works.
