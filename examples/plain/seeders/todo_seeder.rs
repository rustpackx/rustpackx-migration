use rustpackx_migration::seeder::Seeder;
use rustpackx_migration::seeder::factory::Factory;
use rustpackx_migration::{Db, Result, record};

pub struct TodoSeeder;

impl Seeder for TodoSeeder {
    async fn run(&self, db: &Db) -> Result<()> {
        let todos = Factory::new(|fake| {
            record! { "title" => fake.sentence(), "done" => fake.bool() }
        });
        db.create_many("todos", todos.make_many(5)).await
    }
}
