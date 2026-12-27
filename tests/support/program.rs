//! A program like that of an application, with the migrations and seeders of `tools/interop`. The
//! tests of the command line tool compile it as a package of its own: see `project.rs`.

#[path = "migrations.rs"]
mod migrations;

use migrations::{ADD_BIO, CREATE_POSTS, CREATE_USERS, CreatePosts, CreateUsers};
use rustpackx_migration::seeder::{Seeder, Seeders};
use rustpackx_migration::{Db, Error, Migrations, Result};

// Without the questions of that in `migrations.rs`, which have no answer in a dry-run.
migration!(
    AddBio,
    |s| s
        .alter("users", |bp| _ = bp.text("bio").nullable())
        .await,
    |s| s.alter("users", |bp| bp.drop_column("bio")).await
);

/// Can be undone, and has a tag.
struct UserSeeder;

impl Seeder for UserSeeder {
    async fn run(&self, db: &Db) -> Result<()> {
        db.execute("INSERT INTO users (name, email) VALUES ('Ann', 'ann@example.com')")
            .await?;
        Ok(())
    }

    fn tags(&self) -> &[&str] {
        &["base"]
    }

    async fn rollback(&self, db: &Db) -> Result<()> {
        db.execute("DELETE FROM users").await?;
        Ok(())
    }
}

struct PostSeeder;

impl Seeder for PostSeeder {
    async fn run(&self, db: &Db) -> Result<()> {
        db.execute("INSERT INTO posts (user_id, title) SELECT id, 'Hello' FROM users")
            .await?;
        Ok(())
    }

    fn depends_on(&self) -> &[&str] {
        &["UserSeeder"]
    }
}

struct FailingSeeder;

impl Seeder for FailingSeeder {
    async fn run(&self, _: &Db) -> Result<()> {
        Err(Error::other("this one always fails"))
    }
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let migrations = Migrations::new()
        .with(CREATE_USERS, CreateUsers)
        .with(CREATE_POSTS, CreatePosts)
        .with(ADD_BIO, AddBio);
    let seeders = Seeders::new()
        .with("UserSeeder", UserSeeder)
        .with("PostSeeder", PostSeeder)
        .with("FailingSeeder", FailingSeeder);
    rustpackx_migration::cli::run(migrations, seeders).await
}
