//! Compiles the examples in the folder `docs`, as tests of `cargo test --doc`.
//!
//! `tests/docs.rs` checks that no page with an example is missing here.

macro_rules! pages {
    ($($name:ident: $path:literal,)*) => {
        $(
            #[doc = include_str!($path)]
            mod $name {}
        )*
    };
}

pages! {
    configuration: "../docs/configuration/index.md",
    connections_connection_manager: "../docs/connections/connection-manager.md",
    connections_drivers: "../docs/connections/drivers.md",
    connections_pool_configuration: "../docs/connections/pool-configuration.md",
    database_grammars: "../docs/database-grammars/index.md",
    error_handling: "../docs/error-handling/index.md",
    factories_creating_factories: "../docs/factories/creating-factories.md",
    factories_faker_methods: "../docs/factories/faker-methods.md",
    factories_make_and_make_many: "../docs/factories/make-and-make-many.md",
    factories_named_states: "../docs/factories/named-states.md",
    getting_started: "../docs/getting-started/index.md",
    getting_started_quick_start: "../docs/getting-started/quick-start.md",
    hooks: "../docs/hooks/index.md",
    migrations_batch_tracking: "../docs/migrations/batch-tracking.md",
    migrations_concurrency_and_locking: "../docs/migrations/concurrency-and-locking.md",
    migrations_defining_migrations: "../docs/migrations/defining-migrations.md",
    migrations_migration_status: "../docs/migrations/migration-status.md",
    migrations_registering_migrations: "../docs/migrations/registering-migrations.md",
    migrations_rollback: "../docs/migrations/rollback.md",
    migrations_running_migrations: "../docs/migrations/running-migrations.md",
    migrations_transactions: "../docs/migrations/transactions.md",
    schema_builder_altering_tables: "../docs/schema-builder/altering-tables.md",
    schema_builder_column_modifiers: "../docs/schema-builder/column-modifiers.md",
    schema_builder_column_types: "../docs/schema-builder/column-types.md",
    schema_builder_creating_tables: "../docs/schema-builder/creating-tables.md",
    schema_builder_foreign_keys: "../docs/schema-builder/foreign-keys.md",
    schema_builder_indexes: "../docs/schema-builder/indexes.md",
    schema_builder_utility_operations: "../docs/schema-builder/utility-operations.md",
    seeders_batch_insert: "../docs/seeders/batch-insert.md",
    seeders_defining_seeders: "../docs/seeders/defining-seeders.md",
    seeders_dependencies: "../docs/seeders/dependencies.md",
    seeders_rollback: "../docs/seeders/rollback.md",
    seeders_running_seeders: "../docs/seeders/running-seeders.md",
    seeders_tags: "../docs/seeders/tags.md",
}
