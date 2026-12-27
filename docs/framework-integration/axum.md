---
title: Axum
description: Migrate the database when a web server with Axum starts.
---

# Axum

Migrate before you listen, so that no request comes before the tables are there:

```rust,ignore
#[path = "../database/migrations/mod.rs"]
mod migrations;

use axum::{Router, routing::get};
use rustpackx_migration::Migrator;
use sqlx::PgPool;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPool::connect(&std::env::var("DATABASE_URL")?).await?;
    migrate(&pool).await?;

    let app = Router::new().route("/users", get(list_users)).with_state(pool);
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn migrate(pool: &PgPool) -> rustpackx_migration::Result<()> {
    let mut migrator = Migrator::new(pool.clone());
    migrator.register_all(migrations::all())?;
    migrator.up().await
}
```

A pool of SQLx is cheap to clone: the copy shares the same connections.

When a migration fails, `main` returns the error and the server does not start. With several
servers, only one of them migrates, and the others [wait](../migrations/concurrency-and-locking.md).

## Try it

The repository has a [complete example](../../examples/axum/main.rs) with SQLite, so you need no
server:

```sh
cargo run --example axum --features sqlite
curl --json '{"title": "Write a migration"}' http://127.0.0.1:3000/todos
curl http://127.0.0.1:3000/todos
```

## A check whether it is ready

```rust,ignore
async fn ready(State(migrator): State<Arc<Migrator>>) -> StatusCode {
    match migrator.status().await {
        Ok(migrations) if migrations.iter().all(|migration| migration.applied) => StatusCode::OK,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    }
}
```

Every call asks the database, so do not make it public.
