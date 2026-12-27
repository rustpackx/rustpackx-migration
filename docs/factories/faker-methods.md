---
title: Faker methods
description: All made-up data that a factory can use.
---

# Faker methods

| Method | Makes |
|---|---|
| `name()` | A first and a last name |
| `first_name()`, `last_name()` | One of the two |
| `email()` | Such as `alice.smith048213@example.com`. Two are rarely the same |
| `phone()` | Such as `+1-555-012-3456` |
| `address()` | A house number and a street, such as `123 Main St` |
| `city()`, `country()` | |
| `uuid()` | A UUID of version 4, as a text. Do not use it as a secret |
| `word()` | A word in small letters |
| `sentence()` | 4 to 9 words, with a capital letter and a dot |
| `paragraph()` | 3 to 5 sentences |
| `int_between(1, 6)` | A whole number, and both ends can come out |
| `float_between(0.0, 1.0)` | A number, without the upper end itself |
| `bool()` | `true` or `false` |
| `pick(&["a", "b"])` | One of these texts |
| `date()` | A time in the years 2000 to 2030. It needs the feature `time` |
| `date_between(start, end)` | A time between these two. It needs the feature `time` |

It also works without a factory:

```rust
use rustpackx_migration::seeder::factory::Faker;

let fake = Faker::random();
let price = fake.int_between(1, 100) * 1000;
assert!((1000..=100_000).contains(&price));
```

`Faker::random()` makes other data every time, and `Faker::new(42)`
[the same data every time](make-and-make-many.md#the-same-data-every-time).
