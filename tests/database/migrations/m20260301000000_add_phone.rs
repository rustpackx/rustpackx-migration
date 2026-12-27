use rustpackx_migration::{Migration, Result, Schema};

pub struct AddPhone;

impl Migration for AddPhone {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.alter("users", |bp| _ = bp.string("phone", 20).nullable())
            .await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.alter("users", |bp| bp.drop_column("phone")).await
    }
}
