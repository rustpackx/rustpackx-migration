---
title: Schema builder
description: All methods of Schema, Blueprint and the types that they return.
---

# Schema builder

The complete text is on [docs.rs](https://docs.rs/rustpackx-migration).

## Schema

A migration gets one. `Schema::from(&mut connection)` makes one from a
[connection of SQLx](../migrations/transactions.md#your-own-transaction).

| | |
|---|---|
| `create(table, define)` | [Creates a table](../schema-builder/creating-tables.md) |
| `alter(table, define)` | [Changes a table](../schema-builder/altering-tables.md) |
| `drop(table)`, `drop_if_exists(table)`, `rename(from, to)` | [Utility operations](../schema-builder/utility-operations.md) |
| `has_table(table)`, `has_column(table, column)` | Look what is there |
| `raw_exec(sql)` | Runs your own SQL |
| `dialect()` | `Dialect::Postgres`, `Dialect::MySql` or `Dialect::Sqlite` |

## Blueprint

| | |
|---|---|
| `id`, `string`, `char`, `text`, `medium_text`, `long_text`, `tiny_int`, `small_int`, `integer`, `big_integer`, `decimal`, `float`, `boolean`, `date`, `timestamp`, `uuid`, `json`, `binary`, `enum_` | [Add a column](../schema-builder/column-types.md) |
| `timestamps`, `soft_deletes` | Add the usual columns with times |
| `index`, `unique_index`, `fulltext_index`, `spatial_index` | [Add an index](../schema-builder/indexes.md) |
| `foreign` | [Adds a foreign key](../schema-builder/foreign-keys.md) |
| `drop_column`, `rename_column`, `drop_index`, `drop_foreign` | [Only in `alter`](../schema-builder/altering-tables.md) |

## What they return

| Type | Methods |
|---|---|
| `ColumnDefinition` | [`nullable`, `default`, `default_raw`, `primary`, `unique`, `unsigned`, `auto_increment`](../schema-builder/column-modifiers.md) |
| `IndexDefinition` | `named` |
| `ForeignKeyDefinition` | `references`, `on`, `on_delete_action`, `on_update_action` |

`DefaultValue` is what `default` takes. Your own type works too, with a `From`.
