---
title: Creating factories
description: Make values of your own types with made-up data.
---

# Creating factories

A factory is a function that makes one value, and gets a [faker](faker-methods.md) for the data:

```rust
use rustpackx_migration::seeder::Record;
use rustpackx_migration::seeder::factory::Factory;
use rustpackx_migration::{Db, Result, record};

pub struct User {
    pub name: String,
    pub email: String,
    pub age: i64,
}

impl User {
    pub fn factory() -> Factory<Self> {
        Factory::new(|fake| Self {
            name: fake.name(),
            email: fake.email(),
            age: fake.int_between(18, 65),
        })
    }
}

impl From<User> for Record {
    fn from(user: User) -> Self {
        record! { "name" => user.name, "email" => user.email, "age" => user.age }
    }
}

async fn seed(db: &Db) -> Result<()> {
    db.create_many("users", User::factory().make_many(100)).await
}
```

`make:factory user` writes `database/factories/user_factory.rs` with an empty type and a function
`factory`.

A factory does not need a database, so it is also useful in tests. You do not need a type either: it
can make a `Record` directly.

```rust
use rustpackx_migration::record;
use rustpackx_migration::seeder::factory::Factory;

let tags = Factory::new(|fake| record! { "name" => fake.word() });
assert_eq!(tags.make_many(3).len(), 3);
```
