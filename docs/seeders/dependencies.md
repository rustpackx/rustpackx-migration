---
title: Seeder dependencies
description: Run one seeder after another.
---

# Seeder dependencies

Posts need users. `depends_on` has the names of the seeders that run first:

```rust
use rustpackx_migration::seeder::Seeder;
use rustpackx_migration::{Db, Result, record};

pub struct PostSeeder;

impl Seeder for PostSeeder {
    async fn run(&self, db: &Db) -> Result<()> {
        db.create_many("posts", [record! { "user_id" => 1, "title" => "Hello" }]).await
    }

    fn depends_on(&self) -> &[&str] {
        &["UserSeeder"]
    }
}
```

Every seeder runs once, also when several others depend on it. The rest is in alphabetical order.

The dependencies always run too: with `run("PostSeeder")`, and with `run_by_tag`, whether they have the
tag or not.

| Error | When |
|---|---|
| `Error::CircularDependency` | Two seeders wait for each other. It has the names in the order of the circle |
| `Error::DependencyNotFound` | There is no seeder with that name |

Both happen before anything runs.
