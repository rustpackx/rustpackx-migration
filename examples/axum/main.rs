//! A web server with Axum that migrates its database before it starts.
//!
//! ```sh
//! cargo run --example axum --features sqlite
//! curl --json '{"title": "Write a migration"}' http://127.0.0.1:3000/todos
//! curl http://127.0.0.1:3000/todos
//! ```
//!
//! It makes the file `todos.db` in the current folder. When it starts for the second time, there
//! is nothing left to migrate.

#[path = "../migrations/mod.rs"]
mod migrations;

use std::error::Error;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use rustpackx_migration::Migrator;
use serde_json::{Value, json};
use sqlx::SqlitePool;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let pool = SqlitePool::connect("sqlite://todos.db?mode=rwc").await?;
    migrate(&pool).await?;

    let app = Router::new()
        .route("/todos", get(list).post(create))
        .with_state(pool);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}

async fn migrate(pool: &SqlitePool) -> rustpackx_migration::Result<()> {
    let mut migrator = Migrator::new(pool.clone()).with_progress(|event| {
        println!("Migrated {} in {:?}", event.name, event.duration);
    });
    migrator.register_all(migrations::all())?;
    migrator.up().await
}

async fn list(State(pool): State<SqlitePool>) -> Result<Json<Value>, StatusCode> {
    let todos: Vec<(i64, String, bool)> =
        sqlx::query_as("SELECT id, title, done FROM todos ORDER BY id")
            .fetch_all(&pool)
            .await
            .map_err(internal_error)?;
    let todos = todos
        .into_iter()
        .map(|(id, title, done)| json!({ "id": id, "title": title, "done": done }));
    Ok(Json(todos.collect()))
}

async fn create(
    State(pool): State<SqlitePool>,
    Json(todo): Json<Value>,
) -> Result<StatusCode, StatusCode> {
    let title = todo["title"].as_str().ok_or(StatusCode::BAD_REQUEST)?;
    sqlx::query("INSERT INTO todos (title) VALUES (?)")
        .bind(title)
        .execute(&pool)
        .await
        .map_err(internal_error)?;
    Ok(StatusCode::CREATED)
}

fn internal_error(error: sqlx::Error) -> StatusCode {
    eprintln!("{error}");
    StatusCode::INTERNAL_SERVER_ERROR
}
