use rustpackx_migration::{Migration, Result, Schema};

pub struct CreateUsersTable;

impl Migration for CreateUsersTable {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.create("users", |bp| {
            bp.id();
            bp.string("name", 100);
        })
        .await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.drop("users").await
    }
}
