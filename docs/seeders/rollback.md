---
title: Seeder rollback
description: Remove the rows of a seeder, or empty a table.
---

# Seeder rollback

```rust
use rustpackx_migration::seeder::Seeder;
use rustpackx_migration::{Db, Result, record};

pub struct DemoUserSeeder;

impl Seeder for DemoUserSeeder {
    async fn run(&self, db: &Db) -> Result<()> {
        db.create_many("users", [record! { "name" => "Demo", "email" => "demo@example.com" }])
            .await
    }

    async fn rollback(&self, db: &Db) -> Result<()> {
        db.execute("DELETE FROM users WHERE email = 'demo@example.com'").await?;
        Ok(())
    }
}
```

```sh
cargo run --bin migrator -- db:seed:rollback --class DemoUserSeeder
```

In your own code it is `runner.rollback("DemoUserSeeder")`. It only calls this one seeder, and not
those that it depends on. A seeder without the method `rollback` gives
`Error::RollbackNotSupported`.

## Empty a table

```sh
cargo run --bin migrator -- db:seed:truncate --table users
```

In your own code it is `runner.truncate("users")`. It runs `DELETE FROM`, so foreign keys still
count, and an `id` that counts up does not start at 1 again. **It does not ask first.**
