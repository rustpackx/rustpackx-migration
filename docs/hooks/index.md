---
title: Hooks
description: Run your own code before and after every migration.
---

# Hooks

```rust
use rustpackx_migration::{Db, Migrator};

fn migrator(pool: impl Into<Db>) -> Migrator {
    let mut migrator = Migrator::new(pool);
    migrator.before_migrate(|name, direction| async move {
        println!("about to run {name} ({direction})");
        Ok(())
    });
    migrator.after_migrate(|name, _direction, duration| async move {
        println!("{name} took {duration:?}");
        Ok(())
    });
    migrator
}
```

| | `before_migrate` | `after_migrate` |
|---|---|---|
| Gets | The name and the direction, `up` or `down` | The same, and how long it took |
| When it returns an error | The migration does not run, and everything stops with `Error::BeforeHook` | Nothing stops, because the migration is saved already. The error goes to the log, with [`tracing`](https://docs.rs/tracing) |

- They run for every migration, also in a rollback.
- You can add several. They run in the order in which you add them.
- They are not in the transaction of the migration.
- In a [dry-run](../migrations/running-migrations.md#dry-run) they do not run.
- The command line tool has no hooks. Use a program of your own for that.

To show the progress, [`with_progress`](../migrations/running-migrations.md#progress) is simpler. It
also knows how many migrations there are.

## Stop a migration

This keeps somebody from undoing migrations in production:

```rust
use rustpackx_migration::{Direction, Error, Migrator};

fn never_down(migrator: &mut Migrator) {
    migrator.before_migrate(|name, direction| async move {
        if direction == Direction::Down {
            return Err(Error::other(format!("{name} cannot be undone in production")));
        }
        Ok(())
    });
}
```
