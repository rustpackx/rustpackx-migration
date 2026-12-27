---
title: Command line
description: All commands and their flags.
---

# Command line

There are two programs with the same commands:

- `migrator` in your own project, which has your migrations:
  `cargo run --bin migrator -- migrate`. `init` [makes it](../getting-started/building-your-cli.md).
- `rustpackx-migration`, from `cargo install`. It has no migrations, so use it for `init`, `make:*`
  and `version`.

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
| `make:seeder NAME` | Writes a new seeder | |
| `make:factory NAME` | Writes a new factory | |
| `db:seed` | Runs the seeders | `--class UserSeeder` or `--tag demo`, lock |
| `db:seed:rollback` | Calls the `rollback` of one seeder | `--class UserSeeder`, lock |
| `db:seed:truncate` | Deletes all rows of a table, without asking | `--table posts`, lock |
| `version` | Shows the version | |

The commands, flags, messages and exit codes are those of the Go version.

## Flags

| Flag | |
|---|---|
| `--config other.json` | Reads another file than [`migration.json`](../configuration/index.md). Every command has it |
| `--dry-run` | [Shows the SQL](../migrations/running-migrations.md#dry-run), and changes nothing |
| `--force` | Answers yes. Without a terminal there is nobody to answer, so a script needs it |
| `--lock-timeout 2m` | How long to wait for [another process](../migrations/concurrency-and-locking.md). The default is `30s` |
| `--no-lock` | Takes no lock |
| `--check` | The exit code is 1 when a migration did not run yet |

The exit code is 0, or 1 for every error. Errors go to `stderr`.

## New files

```sh
rustpackx-migration make:migration create_users_table --create users
rustpackx-migration make:migration add_phone_to_users_table --table users
rustpackx-migration make:seeder user
rustpackx-migration make:factory user
```

| Command | File | Type |
|---|---|---|
| `make:migration create_users_table` | `m2026_12_27_132048_7950_create_users_table.rs` | `CreateUsersTable` |
| `make:seeder user` | `user_seeder.rs` | `User` |
| `make:factory user` | `user_factory.rs` | `User` |

The name has lowercase letters, digits and underscores, and starts with a letter. The command adds the
file to the list in `mod.rs`, and never overwrites a file.

`init` keeps the files that exist. With `--force` it writes `migration.json` and
`src/bin/migrator.rs` again, but never the lists.

The type of a seeder is also its name for `--class`. To get `UserSeeder`, change it in the file and in
the list.

## Examples

Show what a deploy would do:

```sh
cargo run --bin migrator -- migrate --dry-run
```

Start again with new data, without a question:

```sh
cargo run --bin migrator -- migrate:fresh --force
cargo run --bin migrator -- db:seed
```

## In your own program

`cli::run` is the whole tool. It reads the arguments of the program, and returns the exit code:

```rust,ignore
#[tokio::main]
async fn main() -> std::process::ExitCode {
    rustpackx_migration::cli::run(migrations::all(), seeders::all()).await
}
```
