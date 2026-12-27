//! The macro `seeders!`, with a folder of seeders like that of an application.

use rustpackx_migration::seeder::{Registry, Runner, Seeder, Seeders};
use rustpackx_migration::{Db, Error, Result};
use sqlx::sqlite::SqlitePoolOptions;

#[path = "database/seeders/mod.rs"]
mod seeders;

#[tokio::test]
async fn runs_the_seeders_of_a_folder() {
    let pool = SqlitePoolOptions::new().max_connections(1);
    let db: Db = pool
        .connect("sqlite::memory:")
        .await
        .expect("SQLite")
        .into();
    db.execute("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT)")
        .await
        .expect("users");
    db.execute("CREATE TABLE posts (user_id INTEGER)")
        .await
        .expect("posts");

    let mut registry = Registry::new();
    registry.register_all(seeders::all()).expect("valid names");
    let names: Vec<_> = registry.names().collect();
    assert_eq!(names, ["PostSeeder", "UserSeeder"]);

    let runner = Runner::new(registry, db.clone());
    runner.run_all().await.expect("run");
    // One post, because the user was there first.
    let posts = db.execute("DELETE FROM posts WHERE user_id = 1").await;
    assert_eq!(posts.expect("delete"), 1);
}

#[test]
fn checks_the_names() {
    struct Nothing;
    impl Seeder for Nothing {
        async fn run(&self, _: &Db) -> Result<()> {
            Ok(())
        }
    }

    let mut registry = Registry::new();
    registry.register_all(seeders::all()).expect("the first");
    let twice = registry.register_all(seeders::all());
    assert!(matches!(twice, Err(Error::DuplicateSeeder(_))), "{twice:?}");

    let list = Seeders::new().with(" ", Nothing);
    assert_eq!(format!("{list:?}"), r#"[" "]"#);
    let error = registry.register_all(list);
    assert!(
        matches!(error, Err(Error::InvalidSeederName(_))),
        "{error:?}"
    );
}
