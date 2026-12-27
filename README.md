# rustpackx-migration

Database migrations written in Rust, for PostgreSQL, MySQL and SQLite with
[SQLx](https://github.com/launchbadge/sqlx). It is the Rust version of
[go-migration](https://github.com/gopackx/go-migration), and makes the same tables.

- Migrations are Rust code, with a schema builder that writes the SQL for your database
- Every migration runs in a transaction, together with the note that it ran
- Roll back by batch or by number, reset, refresh, or start again from nothing
- Several processes can start at the same time: a lock lets one of them migrate
- See the SQL before it runs, with a dry-run
- Seeders that run in the right order, and factories with made-up data
- A command line tool with your migrations in it, which also writes new files for you
- Works with any framework, and with a database that go-migration made

Until 1.0, a new middle number (0.1 to 0.2) can change the API.

This page has the most important parts. The
[documentation](https://github.com/rustpackx/rustpackx-migration/blob/main/docs/index.md) has a page
for everything, in the same order as that of go-migration.

## Install

```toml
[dependencies]
rustpackx-migration = { version = "0.1", features = ["postgres"] }
sqlx = { version = "0.9", features = ["postgres", "runtime-tokio", "tls-rustls-ring"] }
```

| Feature | What it does |
|---|---|
| `postgres`, `mysql`, `sqlite` | The databases. At least one is required |
| `cli` | The [command line tool](#command-line-tool), and its [configuration](#configuration). It uses Tokio |
| `time` | Accepts dates and times of the crate [`time`](https://docs.rs/time) as a default value and in rows, and makes them up |

Use version 0.9 of `sqlx`, the same as this library, because you pass its connections. MySQL 8.4
only accepts a password over an encrypted connection, so it needs one of the `tls-*` features of
`sqlx`. The library needs Rust 1.94 or newer.

## Start a project

The [command line tool](#command-line-tool) makes the folders and files. Install it with the
feature of your database:

```sh
cargo install rustpackx-migration --features cli,mysql
```

Then, in the folder with your `Cargo.toml`:

```sh
rustpackx-migration init
rustpackx-migration make:migration create_users_table --create users
```

`init` also shows the `cargo add` commands for the libraries that are missing. The new
`migration.json` is for MySQL. For another database, change `driver` and `port` in it, and the
feature `mysql` in those commands.

Then run the program that `init` made in `src/bin/migrator.rs`. It has your migrations in it, which
the installed tool does not:

```sh
cargo run --bin migrator -- migrate
```

You can also write everything by hand, and run the migrations when your application starts. That
needs no command line tool.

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
`rustfmt --edition 2024 database/*/*.rs`.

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

There are complete examples with
[Axum](https://github.com/rustpackx/rustpackx-migration/blob/main/examples/axum/main.rs), with
[Actix Web](https://github.com/rustpackx/rustpackx-migration/blob/main/examples/actix-web/main.rs),
and [without a framework](https://github.com/rustpackx/rustpackx-migration/blob/main/examples/plain/main.rs).
They use SQLite, so they need no database server: `cargo run --example axum --features sqlite`.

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

## Command line tool

These commands are for the program in `src/bin/migrator.rs`, such as
`cargo run --bin migrator -- migrate`. It is a second program in your package, so put
`default-run = "my-app"` under `[package]` to keep `cargo run` working. On a server, use the file
that `cargo build --release --bin migrator` makes.

| Command | What it does | Flags |
|---|---|---|
| `init` | Makes the folders and files of a new project | `--force` |
| `migrate` | Runs everything that did not run yet | `--dry-run`, lock |
| `migrate:rollback` | Undoes the last batch, or a number of migrations | `--step 3`, `--dry-run`, lock |
| `migrate:reset` | Undoes everything. It asks first | `--force`, `--dry-run`, lock |
| `migrate:refresh` | Undoes everything, and runs it again | `--dry-run`, lock |
| `migrate:fresh` | **Drops all tables and views**, and runs everything. It asks first | `--force`, `--dry-run`, lock |
| `migrate:status` | Shows all migrations and whether they ran | `--check` |
| `migrate:install` | Only creates the table `migrations` | lock |
| `make:migration NAME` | Writes a new migration | `--create TABLE` or `--table TABLE` |
| `make:seeder NAME`, `make:factory NAME` | Writes a new seeder or factory | |
| `db:seed` | Runs the seeders | `--class UserSeeder` or `--tag demo`, lock |
| `db:seed:rollback` | Calls the `rollback` of one seeder | `--class UserSeeder`, lock |
| `db:seed:truncate` | Deletes all rows of a table | `--table posts`, lock |
| `version` | Shows the version | |

- **Lock** is `--lock-timeout 2m`, which is how long to wait for another process (30 seconds unless
  you change it), and `--no-lock`.
- `--force` answers yes. Without a terminal there is nobody to answer, so a script needs it.
- `--dry-run` shows the SQL and changes nothing.
- `migrate:status --check` fails when a migration did not run yet, for example to stop a release.
- `--config other.json` reads another file than `migration.json`. Every command has it.
- The exit code is 0, or 1 for every error.

`make:migration`, `make:seeder` and `make:factory` also add the new file to the list in `mod.rs`,
and never overwrite a file. `init` keeps files that exist. With `--force` it writes
`migration.json` and `src/bin/migrator.rs` again, but never the lists.

The whole program is one call, so you can also put it in a program of your own:

```rust,ignore
#[tokio::main]
async fn main() -> std::process::ExitCode {
    rustpackx_migration::cli::run(migrations::all(), seeders::all()).await
}
```

## Configuration

The command line tool reads `migration.json` in the folder where you run it:

```json
{
  "default": "primary",
  "connections": {
    "primary": {
      "driver": "postgres",
      "host": "${DB_HOST}",
      "port": 5432,
      "database": "shop",
      "username": "app",
      "password": "${DB_PASSWORD}",
      "options": { "sslmode": "require" }
    },
    "local": { "driver": "sqlite", "database": "local.db" }
  }
}
```

`${NAME}` is a variable of the environment, which has to exist. Its value can have any character.
Write `$${NAME}` for the text `${NAME}` itself.

| Setting | Default | |
|---|---|---|
| `default` | | The connection to use. It is only needed when there are several |
| `migration_table` | `migrations` | With `schema.table` for another schema |
| `migration_dir`, `seeder_dir`, `factory_dir` | `database/migrations`, `database/seeders`, `database/factories` | Where `make:*` writes |
| `log_level` | `info` | `debug`, `info`, `warn` or `error` |
| `log_output` | `console` | `console`, `file` or `both` |
| `log_file` | `migration.log` | |

A connection has `driver` (`postgres`, `mysql` or `sqlite`), `host`, `port`, `database`,
`username`, `password`, `options`, `max_open_conns` (10 unless you change it; the lock needs at
least 2), and `conn_max_lifetime`, such as `"5m"`. SQLite needs only `driver` and `database`, which
is the path of the file.

| `options` | Database | Value |
|---|---|---|
| `sslmode` | PostgreSQL | `disable` (the default), `prefer`, `require`, `verify-ca` or `verify-full` |
| `sslmode` | MySQL | `disabled`, `preferred` (the default), `required`, `verify_ca` or `verify_identity` |
| `charset`, `collation` | MySQL | Such as `utf8mb4` and `utf8mb4_unicode_ci` |
| `_pragma` | SQLite | Such as `foreign_keys(1)`, because SQLite does not check them otherwise. For two: `foreign_keys(1)&_pragma=busy_timeout(5000)` |

Any other option is an error. Encryption also needs one of the `tls-*` features of `sqlx`.

Without a file, the tool reads one connection from `GOMIGRATE_DB_DRIVER`, `GOMIGRATE_DB_HOST`,
`GOMIGRATE_DB_PORT`, `GOMIGRATE_DB_DATABASE`, `GOMIGRATE_DB_USERNAME` and `GOMIGRATE_DB_PASSWORD`,
and the settings from `GOMIGRATE_MIGRATION_TABLE`, `GOMIGRATE_LOG_LEVEL` and so on. With a file,
these variables do nothing.

### Several databases

The commands use the default connection. In your own code, a `Manager` has all of them, and
connects to one when you ask for it:

```rust
use rustpackx_migration::config::Config;
use rustpackx_migration::{Migrator, Result};

async fn use_two_databases() -> Result<()> {
    let manager = Config::load("migration.json")?.manager()?;
    let status = Migrator::new(manager.default_connection().await?).status().await?;
    println!("{} migrations", status.len());

    let local = manager.connection("local").await?;
    local.execute("DELETE FROM sessions").await?;

    manager.close().await;
    Ok(())
}
```

You can also fill a `Manager` without a file, with `add_connection`. That works without the feature
`cli`.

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

The command line tool reads the same `migration.json`, and has the same commands, flags, output and
exit codes. YAML files do not work here, and neither does `-step` with one dash.

## Schema

`create`, `alter`, `drop`, `drop_if_exists`, `rename`, `has_table`, `has_column`, `raw_exec` and
`dialect` are methods of `Schema`. A foreign key and an index:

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
- `raw_exec` runs your own SQL, for a type or an index that the schema builder does not have.
  `dialect()` says which database it is, so that one migration can work on several.

## Seeders

A seeder fills tables with data. Everything except `run` is optional:

```rust
// database/seeders/post_seeder.rs
use rustpackx_migration::seeder::Seeder;
use rustpackx_migration::{Db, Result, record};

pub struct PostSeeder;

impl Seeder for PostSeeder {
    async fn run(&self, db: &Db) -> Result<()> {
        let posts = [
            record! { "user_id" => 1, "title" => "Hello", "status" => "published" },
            record! { "user_id" => 1, "title" => "Hello again", "status" => "draft" },
        ];
        db.create_many("posts", posts).await
    }

    // These run first.
    fn depends_on(&self) -> &[&str] {
        &["UserSeeder"]
    }

    fn tags(&self) -> &[&str] {
        &["demo"]
    }

    async fn rollback(&self, db: &Db) -> Result<()> {
        db.execute("DELETE FROM posts").await?;
        Ok(())
    }
}
```

List them in the `mod.rs` of their folder, like the migrations. The name of a seeder is that of its
type:

```rust,ignore
// database/seeders/mod.rs
rustpackx_migration::seeders![
    user_seeder::UserSeeder,
    post_seeder::PostSeeder,
];
```

```rust,ignore
use rustpackx_migration::seeder::{Registry, Runner};

let mut registry = Registry::new();
registry.register_all(seeders::all())?;
Runner::new(registry, pool).run_all().await?;
```

| Method | What it does |
|---|---|
| `run_all()` | Runs all seeders, each one after those that it depends on |
| `run("PostSeeder")` | Runs one seeder, after all that it depends on |
| `run_by_tag("demo")` | Runs the seeders with this tag, after all that they depend on, with the tag or without |
| `rollback("PostSeeder")` | Calls the `rollback` of this one seeder |
| `truncate("posts")` | Deletes all rows of a table, with `DELETE FROM` |

Nothing remembers which seeders ran, so they run again every time. A circle in the dependencies is
an error before anything runs. What happens goes to the log, with
[`tracing`](https://docs.rs/tracing). The [command line tool](#command-line-tool) shows that log.

### Many rows

`db.create_many` inserts 500 rows with every statement, or less when the database does not allow
that many values. `create_many_in_chunks` takes another number. All rows need the same columns.

- A value is a boolean, number, text, bytes, or an `Option` of those, in which `None` is `NULL`.
  With the feature `time`, it can be a date or a time too.
- Text works for every type of column, such as `uuid`, `json`, `decimal` and `timestamp`.
- The statements do not run in one transaction. When one fails, the rows before it stay.

For anything else, `db.execute` runs SQL without parameters, and `db.postgres()`, `db.mysql()` and
`db.sqlite()` give the pool of SQLx.

### Factories

A factory makes values of your own type, with made-up data. With a `From` for `Record`,
`create_many` takes them:

```rust
use rustpackx_migration::seeder::Record;
use rustpackx_migration::seeder::factory::Factory;
use rustpackx_migration::{Db, Result, record};

struct User {
    name: String,
    email: String,
    active: bool,
}

impl From<User> for Record {
    fn from(user: User) -> Self {
        record! { "name" => user.name, "email" => user.email, "active" => user.active }
    }
}

fn users() -> Factory<User> {
    Factory::new(|fake| User {
        name: fake.name(),
        email: fake.email(),
        active: true,
    })
    .state("inactive", |_fake, user| User { active: false, ..user })
}

async fn add_users(db: &Db) -> Result<()> {
    db.create_many("users", users().make_many(100)).await?;
    db.create_many("users", [users().with_state("inactive").make()]).await
}
```

The faker has `name`, `first_name`, `last_name`, `email`, `phone`, `address`, `city`, `country`,
`uuid`, `paragraph`, `sentence`, `word`, `int_between`, `float_between`, `bool` and `pick`, and with
the feature `time` also `date` and `date_between`.

The data is different every time. For the same data, for example in a test, give the factory a seed:
`users().with_faker(Faker::new(42))`. Do not fill the same table twice with it, because the email
addresses and UUIDs are the same too.

## Development

The tests need Docker:

```sh
docker compose up --detach --wait
cargo test --all-features
docker compose down
```

With Go installed, this also tests that both versions can take turns on one database, and that
their command line tools do the same:
`cargo test --all-features --test interop -- --ignored`.

The SQL is compared with that of go-migration v1.5.0, letter by letter.
[PARITY.md](https://github.com/rustpackx/rustpackx-migration/blob/main/PARITY.md) lists what is
the same and what is different.

## License

MIT
