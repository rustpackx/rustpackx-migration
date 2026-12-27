---
title: Pool configuration
description: How many connections there are, and how long they live.
---

# Pool configuration

In your application you make the pool with SQLx, with all its options:

```rust
use std::time::Duration;

use rustpackx_migration::Migrator;
use sqlx::postgres::PgPoolOptions;

async fn migrate(url: &str) -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(10))
        .connect(url)
        .await?;
    Migrator::new(pool).up().await?;
    Ok(())
}
```

On PostgreSQL and MySQL the pool needs **at least two** connections, because the
[lock](../migrations/concurrency-and-locking.md#what-the-pool-needs) uses one.

## With a manager or migration.json

| Field | Default | |
|---|---|---|
| `max_open_conns` | 10 | How many connections can be open at the same time |
| `conn_max_lifetime` | never | After how much time a new connection replaces an old one. In the file it is a text such as `"5m"` |
| `max_idle_conns` | | Has no effect, because SQLx has no such limit. It is there for the files of the Go version |

A value of 0 is the default.

## SQLite in memory

Every connection to `:memory:` has a database of its own. So such a pool can have only one, and it
has to stay open:

```rust
use rustpackx_migration::Migrator;
use sqlx::sqlite::SqlitePoolOptions;

async fn in_memory() -> Result<Migrator, sqlx::Error> {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await?;
    Ok(Migrator::new(pool))
}
```

One connection is enough here, because SQLite has no lock.
