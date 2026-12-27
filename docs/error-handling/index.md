---
title: Errors
description: What an error tells you, how to react to one, and what to do about the common ones.
---

# Errors

Everything returns a `Result` with one type, `rustpackx_migration::Error`. The text of it says what to
do:

```text
migration "20260102090000_create_posts_table" up failed
  SQL: CREATE TABLE posts (id bigint, user_id bigint REFERENCES people)
  Cause: relation "people" does not exist
```

On PostgreSQL there is often also a `Position`, the number of the character in the SQL.

## React to an error

```rust
use rustpackx_migration::{Error, Migrator};

async fn migrate(migrator: &Migrator) -> Result<(), Error> {
    match migrator.up().await {
        Err(Error::Migration(error)) => {
            eprintln!("{} failed ({})", error.name, error.direction);
            if let Some(sql) = &error.sql {
                eprintln!("the database refused: {sql}");
            }
            Err(Error::Migration(error))
        }
        Err(Error::LockTimeout { timeout, .. }) => {
            eprintln!("another process is still migrating after {timeout:?}");
            Ok(())
        }
        result => result,
    }
}
```

`Error` is `#[non_exhaustive]`, so a `match` needs a `_` or a name at the end. The error of SQLx is in
`Error::Database`, and in the `source` of others.

## An error of your own

`Error::other` takes a text or any other error. Use it in a migration, a seeder or a hook:

```rust
use rustpackx_migration::{Error, Result, Schema};

async fn drop_old_users(s: &mut Schema<'_>) -> Result<()> {
    if !s.has_table("users").await? {
        return Err(Error::other("run the import first"));
    }
    s.drop("old_users").await
}
```

An error of SQLx becomes one with `?`.

## After a migration that failed

The migrations before it stay, and the next `up()` starts with the one that failed. On PostgreSQL and
SQLite nothing of it is left, so correct it and run again. On MySQL, first look
[what it left behind](../migrations/transactions.md).

## Common problems

| What you see | What it is |
|---|---|
| `invalid migration name (expected YYYYMMDDHHMMSS_description or ...)` | The name of the file has no time in front, or capital letters |
| `migration not found` | You go back to before a migration that this program does not have. Use the version of your application that has it |
| `could not acquire migration lock within 30s` | Another process is migrating, or a program that crashed still has its connection. See [locking](../migrations/concurrency-and-locking.md) |
| `the connection pool is limited to 1 connection` | Set `max_connections` to 2 or more, or use `without_lock()` |
| `migration tracking table "migrations" does not exist` | A dry-run in a new database: run `migrate:install` first |
| `relation "users" already exists`, or `Table 'users' already exists` | The table was made in another way. See [a database that has tables already](../migrations/registering-migrations.md#a-database-that-has-tables-already) |
| `Referencing column ... and referenced column ... are incompatible` | MySQL: use `big_integer(...).unsigned()` for a column that refers to `id()` |
| `CREATE INDEX CONCURRENTLY cannot run inside a transaction block` | [Switch the transaction off](../migrations/transactions.md#without-a-transaction) |
| `database driver not found` | The feature of that database is not enabled in `Cargo.toml` |
| `TLS upgrade required by connect options but SQLx was built without TLS support enabled` | Add a `tls-*` feature to `sqlx` |
| A new migration does not run | It is not in the list in `mod.rs`. See [registering](../migrations/registering-migrations.md) |
| `seeder not found` | The name is that of the type, such as `UserSeeder`, and it has to be in the list |
| `circular seeder dependency` | Two seeders [depend on](../seeders/dependencies.md) each other |

## All errors

| Error | |
|---|---|
| `InvalidSchema` | The definition of a table is incomplete, or not possible on this database |
| `Database` | The database refused a statement, or the connection was lost |
| `Migration` | A migration failed. It has `name`, `direction`, `sql`, `position` and `cause` |
| `BeforeHook` | A [hook](../hooks/index.md) stopped a migration |
| `TransactionFailed` | A migration could not be saved |
| `InvalidMigrationName`, `DuplicateMigration`, `MigrationNotFound` | About the names of migrations |
| `TrackingTable`, `TrackingTableMissing` | About the table `migrations` |
| `DropAllTables` | `fresh` could not drop everything |
| `LockTimeout`, `Lock`, `PoolTooSmall` | About the [lock](../migrations/concurrency-and-locking.md) |
| `InvalidSeederName`, `DuplicateSeeder`, `SeederNotFound`, `DependencyNotFound`, `CircularDependency` | About the names of seeders |
| `Seeder`, `SeederRollback`, `RollbackNotSupported`, `Truncate` | A seeder failed |
| `InvalidRecords`, `CreateMany` | Rows that could not be added |
| `InvalidConfig`, `ReadConfig` | About [`migration.json`](../configuration/index.md) |
| `ConnectionNotFound`, `ConnectionFailed`, `DriverNotFound`, `NoDefaultConnection` | About [connections](../connections/connection-manager.md) |
| `DryRun` | The SQL of a dry-run could not be written |
| `Other` | An error of your own |
