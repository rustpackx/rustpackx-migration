---
title: Make and make many
description: One value or many, and the same data every time for a test.
---

# Make and make many

| Method | |
|---|---|
| `make()` | One value |
| `make_many(100)` | A `Vec` with this many |

They only make values. To save them, give them to
[`create_many`](../seeders/batch-insert.md):

```rust
use rustpackx_migration::seeder::factory::Factory;
use rustpackx_migration::{Db, Result, record};

async fn seed(db: &Db) -> Result<()> {
    let users = Factory::new(|fake| {
        record! { "name" => fake.name(), "email" => fake.email(), "admin" => false }
    });
    db.create_many("users", users.make_many(5_000)).await
}
```

## The same data every time

For a test, give the factory a faker with a seed:

```rust
use rustpackx_migration::seeder::factory::{Factory, Faker};

let names = Factory::new(|fake| fake.name());
let first = names.with_faker(Faker::new(42)).make_many(3);
let second = names.with_faker(Faker::new(42)).make_many(3);
assert_eq!(first, second);
```

- The data of a seed never changes, also not in a new version of this library.
- Do not fill the same table twice with one seed: the email addresses and UUIDs are the same too.
- The data is not the same as that of the Go version for the same seed.
