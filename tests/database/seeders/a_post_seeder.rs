use rustpackx_migration::seeder::Seeder;
use rustpackx_migration::{Db, Result};

pub struct PostSeeder;

impl Seeder for PostSeeder {
    async fn run(&self, db: &Db) -> Result<()> {
        db.execute("INSERT INTO posts (user_id) SELECT id FROM users")
            .await?;
        Ok(())
    }

    fn depends_on(&self) -> &[&str] {
        &["UserSeeder"]
    }
}
