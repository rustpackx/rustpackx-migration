---
title: Configuration
description: The file migration.json, its options, and the variables that replace it.
---

# Configuration

The command line tool reads `migration.json` in the folder where you run it, or the file of
`--config`. It is the same file as that of the Go version. Your own application does not need it.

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

`${NAME}` is a variable of the environment, which has to exist. Its value can have any character, also
a `"`. Write `$${NAME}` for the text `${NAME}` itself. The tool does not read a file `.env`.

## Settings

| Setting | Default | |
|---|---|---|
| `default` | | The connection to use. It is only needed when there are several |
| `connections` | | The databases, by name |
| `migration_table` | `migrations` | The [table](../migrations/batch-tracking.md#another-name) that remembers what ran |
| `migration_dir` | `database/migrations` | Where `make:migration` writes |
| `seeder_dir` | `database/seeders` | Where `make:seeder` writes |
| `factory_dir` | `database/factories` | Where `make:factory` writes |
| `log_level` | `info` | `debug`, `info`, `warn` or `error` |
| `log_output` | `console` | `console`, `file` or `both` |
| `log_file` | `migration.log` | |

## Connections

| Setting | Default | |
|---|---|---|
| `driver` | | `postgres`, `mysql` or `sqlite` |
| `host` | | Not for SQLite |
| `port` | 5432 or 3306 | |
| `database` | | The name. For SQLite, the path of the file, or `:memory:` |
| `username`, `password` | | Not for SQLite |
| `options` | | See below |
| `max_open_conns` | 10 | The lock needs at least 2 |
| `conn_max_lifetime` | never | Such as `"5m"` |

## Options

| Name | Database | Value |
|---|---|---|
| `sslmode` | PostgreSQL | `disable` (the default), `allow`, `prefer`, `require`, `verify-ca` or `verify-full` |
| `sslmode` | MySQL | `disabled`, `preferred` (the default), `required`, `verify_ca` or `verify_identity` |
| `charset`, `collation` | MySQL | Such as `utf8mb4` and `utf8mb4_unicode_ci` |
| `_pragma` | SQLite | Such as `foreign_keys(1)`. For two: `foreign_keys(1)&_pragma=busy_timeout(5000)` |

Any other option is an error. `parseTime` and `loc` of the Go version are ignored on MySQL.

Encryption also needs one of the `tls-*` features of `sqlx`. Without one, `require` is an error.

## Without a file

When there is no `migration.json`, the tool reads one connection from the environment. That is useful
in a container:

| Variable | |
|---|---|
| `GOMIGRATE_DB_DRIVER` | `postgres`, `mysql` or `sqlite` |
| `GOMIGRATE_DB_HOST`, `GOMIGRATE_DB_PORT` | |
| `GOMIGRATE_DB_DATABASE` | |
| `GOMIGRATE_DB_USERNAME`, `GOMIGRATE_DB_PASSWORD` | |
| `GOMIGRATE_DEFAULT_CONNECTION` | The name of that connection, for error messages |
| `GOMIGRATE_MIGRATION_TABLE`, `GOMIGRATE_LOG_LEVEL`, and so on | The settings above |

They have the names of the Go version. **With a file, they do nothing**, so write `${GOMIGRATE_DB_HOST}`
in the file when you want both. There is no variable for `options`.

## In your own code

With the feature `cli`:

```rust
use rustpackx_migration::Result;
use rustpackx_migration::config::Config;

async fn connect() -> Result<rustpackx_migration::Db> {
    let config = Config::load("migration.json")?;
    config.manager()?.default_connection().await
}
```

`manager` checks everything first. The error, `Error::InvalidConfig`, has all problems at once.
