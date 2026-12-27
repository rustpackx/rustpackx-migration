# rustpackx-migration

Database migrations written in Rust, for PostgreSQL, MySQL and SQLite with
[SQLx](https://github.com/launchbadge/sqlx). It is the Rust version of
[go-migration](https://github.com/gopackx/go-migration), and makes the same tables.

- Migrations are Rust code, with a schema builder that writes the SQL for your database
- Every migration runs in a transaction, together with the note that it ran
- Roll back by batch or by number, reset, refresh, or start again from nothing
- Several processes can start at the same time: a lock lets one of them migrate
- See the SQL before it runs, with a dry-run
- Works with any framework, and with a database that go-migration made

Seeders and a command line tool come in the next versions. Until 1.0, a new middle number (0.1 to
0.2) can change the API.

## Install

```toml
[dependencies]
rustpackx-migration = { version = "0.1", features = ["postgres"] }
sqlx = { version = "0.9", features = ["postgres", "runtime-tokio", "tls-rustls-ring"] }
```

| Feature | What it does |
|---|---|
| `postgres`, `mysql`, `sqlite` | The databases. At least one is required |
| `time` | Accepts dates and times of the crate [`time`](https://docs.rs/time) as a default value |

Use version 0.9 of `sqlx`, the same as this library, because you pass its connections. MySQL 8.4
only accepts a password over an encrypted connection, so it needs one of the `tls-*` features of
`sqlx`. The library needs Rust 1.94 or newer.

## Write a migration

A migration is a type with the change, and how to undo it. Each one has its own file:

```rust
// database/migrations/m20260101120000_create_users_table.rs
use rustpackx_migration::{Migration, Result, Schema};

pub struct CreateUsersTable;

impl Migration for CreateUsersTable {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.create("users", |bp| {
            bp.id();
            bp.string("name", 255);
            bp.string("email", 255).unique();
            bp.boolean("active").default(true);
            bp.timestamps();
        })
        .await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.drop("users").await
    }
}
```

The name starts with a time, which decides the order. Both `YYYYMMDDHHMMSS_description` and
`YYYY_MM_DD_HHMMSS_RRRR_description` are fine, in which `RRRR` is a random number. The description
has lowercase letters, digits and underscores. The file has an extra `m` in front, because a
module in Rust cannot start with a digit.

List the files in the `mod.rs` of the folder. The macro writes the `mod` lines, and a function
`all`:

```rust,ignore
// database/migrations/mod.rs
rustpackx_migration::migrations![
    m20260101120000_create_users_table::CreateUsersTable,
    m20260102090000_create_posts_table::CreatePostsTable,
];
```

`cargo fmt` does not find modules inside a macro, so format these files with
`rustfmt --edition 2024 database/migrations/*.rs`.

## Run the migrations

```rust,ignore
// src/main.rs
#[path = "../database/migrations/mod.rs"]
mod migrations;

use rustpackx_migration::Migrator;
use sqlx::PgPool;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPool::connect("postgres://postgres:secret@127.0.0.1/shop").await?;

    let mut migrator = Migrator::new(pool.clone());
    migrator.register_all(migrations::all())?;
    migrator.up().await?;

    // Start your application with `pool`.
    Ok(())
}
```

[`examples/axum`](https://github.com/rustpackx/rustpackx-migration/tree/main/examples/axum) is a
web server that does this. It uses SQLite, so it needs no database server:
`cargo run --example axum --features sqlite`.

You can also register a migration without the macro:
`migrator.register("20260101120000_create_users_table", CreateUsersTable)?`.

| Method | What it does |
|---|---|
| `up()` | Runs everything that did not run yet, as one batch |
| `rollback(0)` | Undoes the last batch |
| `rollback(3)` | Undoes the last 3 migrations, the last batch first |
| `reset()` | Undoes everything |
| `refresh()` | Undoes everything, and runs it again |
| `fresh()` | **Drops all tables and views**, also those that no migration made, and runs everything |
| `status()` | Lists all migrations and whether they ran. It changes nothing |
| `install()` | Only creates the table `migrations`, which remembers what ran |
| `lock()` | Takes the lock, for work of your own that should not run at the same time |

`fresh()` drops the whole current schema on PostgreSQL, with everything in it.

When a migration that has to be undone is not registered, nothing is undone.

### Options

```rust
use std::time::Duration;

use rustpackx_migration::{Db, Migrator};

fn migrator(pool: impl Into<Db>) -> Migrator {
    Migrator::new(pool)
        // Another table than `migrations`. The dot separates a schema, which has to exist.
        .with_table_name("app.migrations")
        // How long to wait for another process. The default is 30 seconds.
        .with_lock_timeout(Duration::from_secs(60))
        .with_progress(|event| {
            let number = event.index + 1;
            println!("{number}/{} {} ({:?})", event.total, event.name, event.duration);
        })
}
```

### Hooks

```rust
use rustpackx_migration::{Error, Migrator};

fn add_hooks(migrator: &mut Migrator) {
    migrator.before_migrate(|name, direction| async move {
        if direction.as_str() == "down" && std::env::var_os("PRODUCTION").is_some() {
            return Err(Error::other(format!("{name} cannot be undone here")));
        }
        Ok(())
    });
    migrator.after_migrate(|name, _direction, duration| async move {
        println!("{name} took {duration:?}");
        Ok(())
    });
}
```

An error before a migration stops everything. After it, the migration is saved already, so an
error only goes to the log, with [`tracing`](https://docs.rs/tracing).

### Dry-run

`with_dry_run` writes the SQL to a file, the terminal or anything else that is `Write`, and does
not change the database:

```rust
use rustpackx_migration::{Db, Migrator, Result};

async fn show(pool: impl Into<Db>) -> Result<()> {
    Migrator::new(pool).with_dry_run(std::io::stdout()).up().await
}
```

It reads which migrations ran, so the table for that has to exist: call `install()` once, without
the dry-run. Hooks do not run, and `has_table` and `has_column` are always `false`.

## Transactions

Every migration runs in a transaction of its own. When it fails, nothing of it stays, and the
migrations before it do.

**MySQL is different.** It saves every change of a table at once, also in a transaction. When a
migration fails halfway there, what it did before stays, and `up()` runs the whole migration again
next time. Change one table in each migration.

Some statements do not work in a transaction, such as `CREATE INDEX CONCURRENTLY` on PostgreSQL.
Switch it off for that migration:

```rust
use rustpackx_migration::{Migration, Result, Schema};

pub struct IndexOrders;

impl Migration for IndexOrders {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.raw_exec("CREATE INDEX CONCURRENTLY idx_orders_total ON orders (total)").await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.raw_exec("DROP INDEX CONCURRENTLY idx_orders_total").await
    }

    fn disable_transaction(&self) -> bool {
        true
    }
}
```

## Several processes

Everything that changes the database takes a lock first, so you can start several servers that all
call `up()`. One of them migrates. The others wait, and then find nothing to do. After 30 seconds
they stop with `Error::LockTimeout`.

- The lock needs a connection of its own, so the pool needs **at least two**. With one, you get
  `Error::PoolTooSmall`.
- `without_lock()` switches it off, for when only one process ever migrates.
- The database releases the lock when a process disappears.
- On PostgreSQL, a tool such as PgBouncer can give each transaction another connection. The lock
  does not work then, so connect to the database itself.
- SQLite has no such lock, because only one process can write to the file at a time.

## Errors

```rust
use rustpackx_migration::{Error, Migrator};

async fn migrate(migrator: Migrator) {
    match migrator.up().await {
        Ok(()) => println!("Done"),
        Err(Error::LockTimeout { timeout, .. }) => println!("Still busy after {timeout:?}"),
        Err(Error::Migration(error)) => println!("{} failed at {:?}", error.name, error.sql),
        Err(error) => println!("{error}"),
    }
}
```

The text of a migration that failed has everything to find the problem:

```text
migration "20260101120000_create_users_table" up failed
  SQL: CREATE TABLE users (name TEX)
  Position: character 26
  Cause: type "tex" does not exist
```

Only PostgreSQL gives a position. Return an error of your own with `Error::other("...")`.

## Together with go-migration

The Go version uses the same table, names and lock. Both can work on one database: Rust can go on
where Go stopped, and the other way round. A migration needs the same name in both.

## Schema

`create`, `alter`, `drop`, `drop_if_exists`, `rename`, `has_table`, `has_column` and `raw_exec` are
methods of `Schema`. A foreign key and an index:

```rust
use rustpackx_migration::{Result, Schema};

async fn create_posts(s: &mut Schema<'_>) -> Result<()> {
    s.create("posts", |bp| {
        bp.id();
        bp.big_integer("user_id").unsigned();
        bp.string("title", 200);
        bp.enum_("status", ["draft", "published"]).default("draft");
        bp.foreign("user_id").references("id").on("users").on_delete_action("CASCADE");
        bp.index(["user_id", "status"]);
    })
    .await
}
```

It also works without the migrator. `Schema::from` takes a connection or a transaction of any of
the three databases, for example `Schema::from(&mut *transaction)`.

### Columns

| Method | PostgreSQL | MySQL | SQLite |
|---|---|---|---|
| `id()` | `BIGSERIAL` | `BIGINT UNSIGNED AUTO_INCREMENT` | `INTEGER ... AUTOINCREMENT` |
| `string(name, length)` | `VARCHAR(n)` | `VARCHAR(n)` | `TEXT` |
| `char(name, length)` | `CHAR(n)` | `CHAR(n)` | `TEXT` |
| `text(name)` | `TEXT` | `TEXT` | `TEXT` |
| `medium_text(name)` | `TEXT` | `MEDIUMTEXT` | `TEXT` |
| `long_text(name)` | `TEXT` | `LONGTEXT` | `TEXT` |
| `tiny_int(name)` | `SMALLINT` | `TINYINT` | `INTEGER` |
| `small_int(name)` | `SMALLINT` | `SMALLINT` | `INTEGER` |
| `integer(name)` | `INTEGER` | `INT` | `INTEGER` |
| `big_integer(name)` | `BIGINT` | `BIGINT` | `INTEGER` |
| `decimal(name, precision, scale)` | `DECIMAL(p, s)` | `DECIMAL(p, s)` | `REAL` |
| `float(name)` | `DOUBLE PRECISION` | `DOUBLE` | `REAL` |
| `boolean(name)` | `BOOLEAN` | `TINYINT(1)` | `INTEGER` |
| `date(name)` | `DATE` | `DATE` | `TEXT` |
| `timestamp(name)` | `TIMESTAMPTZ` | `TIMESTAMP` | `TEXT` |
| `uuid(name)` | `UUID` | `CHAR(36)` | `TEXT` |
| `json(name)` | `JSONB` | `JSON` | `TEXT` |
| `binary(name)` | `BYTEA` | `BLOB` | `BLOB` |
| `enum_(name, values)` | `VARCHAR(255)` with a check | `ENUM` | `TEXT` with a check |

`timestamps()` adds `created_at` and `updated_at`, and `soft_deletes()` adds `deleted_at`.

A column is `NOT NULL` unless you add `.nullable()`. The other modifiers are `.default(value)`,
`.default_raw("CURRENT_TIMESTAMP")`, `.primary()`, `.unique()`, `.unsigned()` and
`.auto_increment()`.

### Indexes and foreign keys

| Method | Automatic name |
|---|---|
| `index(["a", "b"])` | `idx_{table}_a_b` |
| `unique_index(["a"])` | `uniq_{table}_a` |
| `fulltext_index(["a"])` | `ft_{table}_a` |
| `spatial_index(["a"])` | `sp_{table}_a` |
| `foreign("a").references("id").on("others")` | `fk_{table}_a` |

`.named("...")` gives an index another name. SQLite has no fulltext and spatial indexes, so these
are an error there.

### Change a table

```rust
use rustpackx_migration::{Result, Schema};

async fn change_users(schema: &mut Schema<'_>) -> Result<()> {
    schema
        .alter("users", |bp| {
            bp.string("phone", 20).nullable();
            bp.rename_column("name", "full_name");
            bp.drop_index("idx_users_email");
            bp.index(["phone"]);
        })
        .await?;

    if !schema.has_column("users", "score").await? {
        schema.raw_exec("ALTER TABLE users ADD COLUMN score INTEGER").await?;
    }
    schema.rename("users", "people").await?;
    schema.drop_if_exists("sessions").await
}
```

Good to know:

- SQLite cannot add a primary key, drop a foreign key, or add a foreign key to a column that
  exists. These are an error before anything runs.
- Names are always quoted. A dot is part of the name, and not a schema.

## Development

The tests need Docker:

```sh
docker compose up --detach --wait
cargo test --all-features
docker compose down
```

With Go installed, this also tests that both versions can take turns on one database:
`cargo test --all-features --test interop -- --ignored`.

The SQL is compared with that of go-migration v1.5.0, letter by letter.
[PARITY.md](https://github.com/rustpackx/rustpackx-migration/blob/main/PARITY.md) lists what is
the same and what is different.

## License

MIT
