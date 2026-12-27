---
title: Factory
description: All methods of Factory and Faker.
---

# Factory

All of this is in the module `rustpackx_migration::seeder::factory`. The complete text is on
[docs.rs](https://docs.rs/rustpackx-migration).

| `Factory<T>` | |
|---|---|
| `Factory::new(function)` | [The function](../factories/creating-factories.md) gets a `&Faker` and makes one value |
| `state(name, function)` | [Adds a variant](../factories/named-states.md) |
| `with_state(name)` | A copy that uses it |
| `with_faker(faker)` | A copy that takes its data [from this faker](../factories/make-and-make-many.md#the-same-data-every-time) |
| `make()` | One value |
| `make_many(count)` | A `Vec` with this many |

| `Faker` | |
|---|---|
| `Faker::random()` | Other data every time |
| `Faker::new(seed)` | The same data for the same seed |
| `name`, `first_name`, `last_name`, `email`, `phone`, `address`, `city`, `country`, `uuid`, `word`, `sentence`, `paragraph`, `int_between`, `float_between`, `bool`, `pick`, `date`, `date_between` | [All methods](../factories/faker-methods.md) |

`date` and `date_between` need the feature `time`.
