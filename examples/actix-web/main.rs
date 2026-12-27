//! A web server with Actix Web that migrates its database before it starts.
//!
//! ```sh
//! cargo run --example actix-web --features sqlite
//! curl --json '{"title": "Write a migration"}' http://127.0.0.1:3000/todos
//! curl http://127.0.0.1:3000/todos
//! ```
//!
//! It makes the file `todos.db` in the current folder. When it starts for the second time, there
//! is nothing left to migrate.

#[path = "../migrations/mod.rs"]
mod migrations;

use std::error::Error;

use actix_web::error::{ErrorBadRequest, ErrorInternalServerError};
use actix_web::web::{self, Data, Json};
use actix_web::{App, HttpResponse, HttpServer};
use rustpackx_migration::Migrator;
use serde_json::{Value, json};
use sqlx::SqlitePool;

#[actix_web::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let pool = SqlitePool::connect("sqlite://todos.db?mode=rwc").await?;
    // Before `HttpServer::new`, which runs its function once for every thread.
    migrate(&pool).await?;

    let server = HttpServer::new(move || {
        App::new()
            .app_data(Data::new(pool.clone()))
            .route("/todos", web::get().to(list))
            .route("/todos", web::post().to(create))
    })
    .bind("127.0.0.1:3000")?;
    println!("Listening on http://{}", server.addrs()[0]);
    server.run().await?;
    Ok(())
}

async fn migrate(pool: &SqlitePool) -> rustpackx_migration::Result<()> {
    let mut migrator = Migrator::new(pool.clone()).with_progress(|event| {
        println!("Migrated {} in {:?}", event.name, event.duration);
    });
    migrator.register_all(migrations::all())?;
    migrator.up().await
}

async fn list(pool: Data<SqlitePool>) -> actix_web::Result<Json<Value>> {
    let todos: Vec<(i64, String, bool)> =
        sqlx::query_as("SELECT id, title, done FROM todos ORDER BY id")
            .fetch_all(&**pool)
            .await
            .map_err(ErrorInternalServerError)?;
    let todos = todos
        .into_iter()
        .map(|(id, title, done)| json!({ "id": id, "title": title, "done": done }));
    Ok(Json(todos.collect()))
}

async fn create(pool: Data<SqlitePool>, todo: Json<Value>) -> actix_web::Result<HttpResponse> {
    let title = todo["title"]
        .as_str()
        .ok_or_else(|| ErrorBadRequest("the title is missing"))?;
    sqlx::query("INSERT INTO todos (title) VALUES (?)")
        .bind(title)
        .execute(&**pool)
        .await
        .map_err(ErrorInternalServerError)?;
    Ok(HttpResponse::Created().finish())
}
