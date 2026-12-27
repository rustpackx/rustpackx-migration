---
title: Seeder
description: The trait Seeder, the runner, and rows.
---

# Seeder

All of this is in the module `rustpackx_migration::seeder`. The complete text is on
[docs.rs](https://docs.rs/rustpackx-migration).

| Trait `Seeder` | |
|---|---|
| `run(db)` | Adds the rows. Required |
| `depends_on()` | [The names of seeders that run first](../seeders/dependencies.md) |
| `tags()` | [Groups](../seeders/tags.md) |
| `rollback(db)` | [Removes the rows](../seeders/rollback.md) |

| `Registry` | |
|---|---|
| `Registry::new()` | An empty one |
| `register(name, seeder)`, `register_all(seeders::all())` | Add seeders |
| `names()` | All names, in alphabetical order |

| `Runner` | |
|---|---|
| `Runner::new(registry, pool)` | |
| `run_all()`, `run(name)`, `run_by_tag(tag)` | [Run seeders](../seeders/running-seeders.md) |
| `rollback(name)`, `truncate(table)` | [Remove rows](../seeders/rollback.md) |

| `Db` | |
|---|---|
| `Db::from(pool)` | |
| `create_many(table, rows)` | [Adds many rows](../seeders/batch-insert.md), 500 in every statement |
| `create_many_in_chunks(table, rows, size)` | The same, with another number |
| `execute(sql)` | Runs SQL without parameters, and returns the number of rows |
| `postgres()`, `mysql()`, `sqlite()` | The pool of SQLx, or `None` |

| Others | |
|---|---|
| `seeders!` | The macro for the list of a folder |
| `record! { "name" => value }` | Makes a `Record`, a row |
| `Value` | A value in a row. Your own type works with a `From` |
