use rustpackx_migration::{Migration, Result, Schema};

pub struct CreateTodosTable;

impl Migration for CreateTodosTable {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.create("todos", |bp| {
            bp.id();
            bp.string("title", 255);
            bp.timestamps();
        })
        .await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.drop("todos").await
    }
}
