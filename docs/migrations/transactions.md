---
title: Transactions
description: Every migration runs in a transaction, what that means on MySQL, and how to switch it off.
---

# Transactions

Every migration runs in a transaction of its own, together with the note that it ran. When it fails,
nothing of it stays. The migrations before it do.

| Database | When a migration fails halfway |
|---|---|
| PostgreSQL | Nothing of it stays |
| SQLite | Nothing of it stays |
| MySQL | **The changes of tables before the mistake stay** |

MySQL saves every `CREATE`, `ALTER` and `DROP` at once, also in a transaction. The next `up()` runs
the whole migration again, and then the first part of it is there already. So on MySQL, change one
table in each migration. If it does happen, undo the first part by hand.

## Without a transaction

Some statements do not work in a transaction, such as `CREATE INDEX CONCURRENTLY` on PostgreSQL.
Switch it off for that migration:

```rust
use rustpackx_migration::{Migration, Result, Schema};

pub struct IndexOrders;

impl Migration for IndexOrders {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.raw_exec("CREATE INDEX CONCURRENTLY idx_orders_total ON orders (total)").await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.raw_exec("DROP INDEX CONCURRENTLY idx_orders_total").await
    }

    fn disable_transaction(&self) -> bool {
        true
    }
}
```

Put only that one statement in it, because nothing undoes the first when a second one fails.

## Your own transaction

The [schema builder](../schema-builder/creating-tables.md) also works without the migrator, on a
connection or a transaction of SQLx:

```rust
use rustpackx_migration::Schema;
use sqlx::PgPool;

async fn create(pool: &PgPool) -> Result<(), Box<dyn std::error::Error>> {
    let mut transaction = pool.begin().await?;
    let mut schema = Schema::from(&mut *transaction);
    schema.create("notes", |bp| _ = bp.id()).await?;
    transaction.commit().await?;
    Ok(())
}
```
