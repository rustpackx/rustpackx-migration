---
title: Actix Web
description: Migrate the database when a web server with Actix Web starts.
---

# Actix Web

Migrate before `HttpServer::new`. Its function runs once for every thread, so it is not the place
for migrations:

```rust,ignore
#[path = "../database/migrations/mod.rs"]
mod migrations;

use actix_web::{App, HttpServer, web};
use rustpackx_migration::Migrator;
use sqlx::PgPool;

#[actix_web::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPool::connect(&std::env::var("DATABASE_URL")?).await?;
    migrate(&pool).await?;

    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(pool.clone()))
            .route("/users", web::get().to(list_users))
    })
    .bind("0.0.0.0:3000")?
    .run()
    .await?;
    Ok(())
}

async fn migrate(pool: &PgPool) -> rustpackx_migration::Result<()> {
    let mut migrator = Migrator::new(pool.clone());
    migrator.register_all(migrations::all())?;
    migrator.up().await
}
```

`actix_web::main` starts Tokio, so SQLx needs its feature `runtime-tokio`, as always.

When a migration fails, `main` returns the error and the server does not start. With several
servers, only one of them migrates, and the others [wait](../migrations/concurrency-and-locking.md).

## Try it

The repository has a [complete example](../../examples/actix-web/main.rs) with SQLite, so you need
no server:

```sh
cargo run --example actix-web --features sqlite
curl --json '{"title": "Write a migration"}' http://127.0.0.1:3000/todos
curl http://127.0.0.1:3000/todos
```
