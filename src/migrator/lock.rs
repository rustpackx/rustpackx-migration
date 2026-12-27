//! The lock that keeps two processes from migrating the same database at the same time. The Go
//! version takes the same one.

use std::time::{Duration, Instant};

use futures_timer::Delay;

use crate::connection::PoolConnection;
use crate::{Db, Error, Result};

const FIRST_WAIT: Duration = Duration::from_millis(100);
const LONGEST_WAIT: Duration = Duration::from_secs(1);

/// The migration lock, from [`Migrator::lock`](crate::Migrator::lock). Release it with
/// [`release`](Self::release). When it is dropped instead, for example because the future was
/// cancelled, its connection is closed, and the database releases the lock.
#[derive(Debug)]
#[must_use = "the lock is released when it is dropped"]
pub struct MigrationLock(Option<Held>);

#[derive(Debug)]
struct Held {
    /// `None` when the lock was released and the connection went back to the pool.
    connection: Option<PoolConnection>,
    unlock: &'static str,
    key: String,
}

impl MigrationLock {
    /// For SQLite, and for when locking is disabled.
    pub(super) fn none() -> Self {
        Self(None)
    }

    /// Tries to take the lock until it works or `timeout` is over.
    pub(super) async fn acquire(db: &Db, key: String, timeout: Duration) -> Result<Self> {
        let grammar = db.grammar();
        let (Some(try_lock), Some(unlock)) = (grammar.compile_try_lock(), grammar.compile_unlock())
        else {
            return Ok(Self::none());
        };
        if db.max_connections() < 2 {
            return Err(Error::PoolTooSmall);
        }

        let failed = |key: &str| {
            let key = key.to_owned();
            move |source| Error::Lock {
                action: "acquire",
                key,
                source,
            }
        };
        let connection = db.acquire().await.map_err(failed(&key))?;
        let start = Instant::now();
        // From here on the connection is closed when anything goes wrong, because then nobody
        // knows whether it has the lock.
        let mut held = Held {
            connection: Some(connection),
            unlock,
            key,
        };
        let mut wait = FIRST_WAIT;
        while !held.ask(try_lock).await.map_err(failed(&held.key))? {
            let remaining = timeout.saturating_sub(start.elapsed());
            if remaining.is_zero() {
                // The connection does not have the lock, so the pool can use it again.
                _ = held.connection.take();
                return Err(Error::LockTimeout {
                    key: std::mem::take(&mut held.key),
                    timeout,
                });
            }
            Delay::new(wait.min(remaining)).await;
            wait = (wait * 2).min(LONGEST_WAIT);
        }
        Ok(Self(Some(held)))
    }

    /// Releases the lock. After an error the connection is closed, so the database releases it
    /// anyway.
    pub async fn release(self) -> Result<()> {
        let Some(mut held) = self.0 else {
            return Ok(());
        };
        let released = match held.ask(held.unlock).await {
            Ok(true) => {
                _ = held.connection.take();
                return Ok(());
            }
            Ok(false) => sqlx::Error::Protocol("the lock was not held by this session".to_owned()),
            Err(error) => error,
        };
        Err(Error::Lock {
            action: "release",
            key: std::mem::take(&mut held.key),
            source: released,
        })
    }
}

impl Held {
    async fn ask(&mut self, sql: &'static str) -> sqlx::Result<bool> {
        match &mut self.connection {
            Some(connection) => connection.get().answer(sql, &self.key).await,
            None => Ok(false),
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(connection) = &mut self.connection {
            connection.close_on_drop();
        }
    }
}
