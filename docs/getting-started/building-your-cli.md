---
title: Building your CLI
description: A program with your migrations and seeders in it, for your computer, a server and Docker.
---

# Building your CLI

Rust compiles your migrations into a program. The tool that you installed with `cargo install` does
not have them, so it can only make files. Your project has a program of its own for the rest.

## The program

`init` makes `src/bin/migrator.rs`:

```rust,ignore
#[path = "../../database/migrations/mod.rs"]
mod migrations;
#[path = "../../database/seeders/mod.rs"]
mod seeders;

#[tokio::main]
async fn main() -> std::process::ExitCode {
    rustpackx_migration::cli::run(migrations::all(), seeders::all()).await
}
```

It has [all commands](../cli/index.md):

```sh
cargo run --bin migrator -- migrate
cargo run --bin migrator -- migrate:status
cargo run --bin migrator -- make:migration add_phone_to_users_table --table users
```

Your package now has two programs. To keep `cargo run` working, say which one it starts:

```toml
[package]
name = "shop"
default-run = "shop"
```

A shorter command, in `.cargo/config.toml`:

```toml
[alias]
migrator = "run --quiet --bin migrator --"
```

Then `cargo migrator migrate` does the same.

## On a server

```sh
cargo build --release --bin migrator
```

The file `target/release/migrator` needs no Rust, and no other files than `migration.json`.
Without that file it reads [variables of the environment](../configuration/index.md#without-a-file).

## In Docker

```dockerfile
FROM rust:1 AS build
WORKDIR /src
COPY . .
RUN cargo build --release --bins

FROM debian:stable-slim
COPY --from=build /src/target/release/shop /src/target/release/migrator /usr/local/bin/
CMD ["shop"]
```

Run the migrations before the application starts:

```sh
docker run --rm \
  --env GOMIGRATE_DB_DRIVER=postgres \
  --env GOMIGRATE_DB_HOST=db \
  --env GOMIGRATE_DB_PORT=5432 \
  --env GOMIGRATE_DB_DATABASE=shop \
  --env GOMIGRATE_DB_USERNAME=shop \
  --env GOMIGRATE_DB_PASSWORD \
  shop migrator migrate
```

The exit code is 1 when a migration fails, so a deploy can stop there. More about that in
[Concurrency and locking](../migrations/concurrency-and-locking.md#how-to-deploy).
