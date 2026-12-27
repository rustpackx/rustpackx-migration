//! The macro `migrations!`, with a folder of migrations like that of an application.

use rustpackx_migration::{Error, Migration, Migrations, Migrator, Result, Schema};
use sqlx::sqlite::SqlitePoolOptions;

#[path = "database/migrations/mod.rs"]
mod migrations;

async fn migrator() -> Migrator {
    let pool = SqlitePoolOptions::new().max_connections(1);
    Migrator::new(pool.connect("sqlite::memory:").await.expect("SQLite"))
}

#[tokio::test]
async fn runs_the_migrations_of_a_folder() {
    let mut migrator = migrator().await;
    migrator
        .register_all(migrations::all())
        .expect("two valid names");
    migrator.up().await.expect("up");
    let status = migrator.status().await.expect("status");
    let names: Vec<_> = status
        .iter()
        .map(|status| (status.name.as_str(), status.applied))
        .collect();
    let expected = [
        ("2026_01_02_000000_0001_create_users_table", true),
        ("20260301000000_add_phone", true),
    ];
    assert_eq!(names, expected);
    migrator.reset().await.expect("reset");
}

#[tokio::test]
async fn checks_the_names() {
    let mut migrator = migrator().await;
    migrator.register_all(migrations::all()).expect("the first");
    let twice = migrator.register_all(migrations::all());
    assert!(
        matches!(twice, Err(Error::DuplicateMigration(_))),
        "{twice:?}"
    );

    struct Nothing;
    impl Migration for Nothing {
        async fn up(&self, _: &mut Schema<'_>) -> Result<()> {
            Ok(())
        }
        async fn down(&self, _: &mut Schema<'_>) -> Result<()> {
            Ok(())
        }
    }
    let list = Migrations::new().with("create_users", Nothing);
    assert_eq!(format!("{list:?}"), r#"["create_users"]"#);
    let error = migrator.register_all(list);
    assert!(
        matches!(&error, Err(Error::InvalidMigrationName(name)) if name == "create_users"),
        "{error:?}"
    );
}
