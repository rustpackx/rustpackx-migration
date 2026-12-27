---
title: Documentation
description: Database migrations and seeders written in Rust, for PostgreSQL, MySQL and SQLite with SQLx.
---

# rustpackx-migration

Migrations and seeders in Rust, for PostgreSQL, MySQL and SQLite with
[SQLx](https://github.com/launchbadge/sqlx). It is the Rust version of
[go-migration](https://github.com/gopackx/go-migration), and the pages here have the same order as
[its documentation](https://go-migration.gopackx.me/docs).

New here? Start with the [quick start](getting-started/quick-start.md).

| | |
|---|---|
| **Getting started** | [Introduction](getting-started/index.md), [Installation](getting-started/installation.md), [Quick start](getting-started/quick-start.md), [Project structure](getting-started/project-structure.md), [Building your CLI](getting-started/building-your-cli.md) |
| **Migrations** | [Defining](migrations/defining-migrations.md), [Registering](migrations/registering-migrations.md), [Running](migrations/running-migrations.md), [Batch tracking](migrations/batch-tracking.md), [Rollback](migrations/rollback.md), [Reset, refresh and fresh](migrations/reset-refresh-fresh.md), [Status](migrations/migration-status.md), [Transactions](migrations/transactions.md), [Concurrency and locking](migrations/concurrency-and-locking.md) |
| **Schema builder** | [Creating tables](schema-builder/creating-tables.md), [Altering tables](schema-builder/altering-tables.md), [Column types](schema-builder/column-types.md), [Column modifiers](schema-builder/column-modifiers.md), [Indexes](schema-builder/indexes.md), [Foreign keys](schema-builder/foreign-keys.md), [Utility operations](schema-builder/utility-operations.md) |
| **Databases** | [What each database gets](database-grammars/index.md) |
| **Seeders** | [Defining](seeders/defining-seeders.md), [Running](seeders/running-seeders.md), [Dependencies](seeders/dependencies.md), [Many rows](seeders/batch-insert.md), [Tags](seeders/tags.md), [Rollback](seeders/rollback.md) |
| **Factories** | [Creating](factories/creating-factories.md), [Faker methods](factories/faker-methods.md), [Named states](factories/named-states.md), [Make and make many](factories/make-and-make-many.md) |
| **Connections** | [Connection manager](connections/connection-manager.md), [Pool](connections/pool-configuration.md), [Drivers](connections/drivers.md) |
| **Tools** | [Hooks](hooks/index.md), [Command line](cli/index.md), [Configuration](configuration/index.md) |
| **Guides** | [Axum](framework-integration/axum.md), [Actix Web](framework-integration/actix-web.md), [Without a framework](framework-integration/without-framework.md), [Errors](error-handling/index.md) |
| **Reference** | [Migrator](package-reference/migrator.md), [Schema builder](package-reference/schema-builder.md), [Seeder](package-reference/seeder.md), [Factory](package-reference/factory.md), [Connection manager](package-reference/connection-manager.md) |
| **Changes** | [Changelog](changelog/index.md) |
