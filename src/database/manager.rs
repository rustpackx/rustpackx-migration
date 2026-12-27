use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::{ConnectionConfig, open};
use crate::{Db, Error, Result};

/// Connections by name. Each one is made when you ask for it for the first time, and then shared.
#[derive(Debug)]
pub struct Manager {
    configs: BTreeMap<String, ConnectionConfig>,
    open: Mutex<BTreeMap<String, Db>>,
    default: Option<String>,
}

#[expect(
    clippy::new_without_default,
    reason = "`Manager::default()` looks like the default connection"
)]
impl Manager {
    /// Without any connection.
    #[must_use]
    pub fn new() -> Self {
        Self {
            configs: BTreeMap::new(),
            open: Mutex::default(),
            default: None,
        }
    }

    /// Adds a connection, without connecting. The first one becomes the default.
    pub fn add_connection(
        &mut self,
        name: impl Into<String>,
        config: ConnectionConfig,
    ) -> Result<()> {
        let name = name.into();
        if config.driver.is_empty() {
            return Err(Error::InvalidConfig(format!(
                "connection {name:?}: driver is required"
            )));
        }
        self.default.get_or_insert_with(|| name.clone());
        self.configs.insert(name, config);
        Ok(())
    }

    /// Changes which connection is the default.
    pub fn set_default(&mut self, name: &str) -> Result<()> {
        if !self.configs.contains_key(name) {
            return Err(Error::ConnectionNotFound(name.to_owned()));
        }
        self.default = Some(name.to_owned());
        Ok(())
    }

    /// The connection with this name. The first time, this connects to the database, and returns
    /// [`Error::ConnectionFailed`] when that does not work.
    pub async fn connection(&self, name: &str) -> Result<Db> {
        if let Some(db) = self.opened().get(name) {
            return Ok(db.clone());
        }
        let Some(config) = self.configs.get(name) else {
            return Err(Error::ConnectionNotFound(name.to_owned()));
        };
        let db = open::open(name, config).await?;
        // Another task can have been faster. Then its connection is the one to share.
        Ok(self.opened().entry(name.to_owned()).or_insert(db).clone())
    }

    /// The default connection, like [`connection`](Self::connection).
    pub async fn default_connection(&self) -> Result<Db> {
        match &self.default {
            Some(name) => self.connection(name).await,
            None => Err(Error::NoDefaultConnection),
        }
    }

    /// Closes all connections, and waits until they are. A [`Db`] that you still have does not
    /// work after this, but the manager can connect again.
    pub async fn close(&self) {
        let opened = std::mem::take(&mut *self.opened());
        for db in opened.into_values() {
            db.close().await;
        }
    }

    fn opened(&self) -> MutexGuard<'_, BTreeMap<String, Db>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
