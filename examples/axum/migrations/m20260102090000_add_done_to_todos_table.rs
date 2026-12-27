use rustpackx_migration::{Migration, Result, Schema};

pub struct AddDoneToTodosTable;

impl Migration for AddDoneToTodosTable {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.alter("todos", |bp| _ = bp.boolean("done").default(false))
            .await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.alter("todos", |bp| bp.drop_column("done")).await
    }
}
