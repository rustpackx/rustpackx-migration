use rustpackx_migration::seeder::Seeder;
use rustpackx_migration::{Db, Result, record};

pub struct UserSeeder;

impl Seeder for UserSeeder {
    async fn run(&self, db: &Db) -> Result<()> {
        db.create_many("users", [record! { "name" => "Ann" }]).await
    }
}
