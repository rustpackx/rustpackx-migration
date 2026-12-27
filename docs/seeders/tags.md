---
title: Seeder tags
description: Run a group of seeders.
---

# Seeder tags

```rust
use rustpackx_migration::seeder::Seeder;
use rustpackx_migration::{Db, Result, record};

pub struct DemoProductSeeder;

impl Seeder for DemoProductSeeder {
    async fn run(&self, db: &Db) -> Result<()> {
        db.create_many("products", [record! { "name" => "Coffee" }]).await
    }

    fn tags(&self) -> &[&str] {
        &["demo", "development"]
    }
}
```

```sh
cargo run --bin migrator -- db:seed --tag demo
```

In your own code it is `run_by_tag("demo")`. It runs the seeders with this tag, and first all that
they [depend on](dependencies.md), with the tag or without.

A tag that no seeder has is not an error. The log says `No seeders to run`.

`--tag` and `--class` do not work together.
