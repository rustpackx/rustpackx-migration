//! Several databases, each with a name: the [`Manager`] connects to one when you ask for it.
//!
//! ```no_run
//! # async fn example() -> rustpackx_migration::Result<()> {
//! use rustpackx_migration::Migrator;
//! use rustpackx_migration::database::{ConnectionConfig, Manager};
//!
//! let mut manager = Manager::new();
//! manager.add_connection("primary", ConnectionConfig {
//!     driver: "postgres".to_owned(),
//!     host: "127.0.0.1".to_owned(),
//!     database: "shop".to_owned(),
//!     username: "app".to_owned(),
//!     password: "secret".to_owned(),
//!     ..ConnectionConfig::default()
//! })?;
//! manager.add_connection("reports", ConnectionConfig {
//!     driver: "sqlite".to_owned(),
//!     database: "reports.db".to_owned(),
//!     ..ConnectionConfig::default()
//! })?;
//!
//! // The first one is the default.
//! Migrator::new(manager.default_connection().await?).up().await?;
//! manager.connection("reports").await?.execute("DELETE FROM old").await?;
//! manager.close().await;
//! # Ok(())
//! # }
//! ```

mod manager;
mod open;

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

pub use manager::Manager;

/// How to connect to a database.
///
/// The connections follow the rules of the Go version, which are not always the defaults of SQLx:
/// a file of SQLite is made when it does not exist, SQLite does not check foreign keys unless
/// `options` asks for it, PostgreSQL has no encryption unless `options` asks for it, and MySQL
/// keeps the time zone and the `sql_mode` of the server.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ConnectionConfig {
    /// `postgres`, `mysql` or `sqlite`, which is also called `sqlite3`. It needs the feature with
    /// that name.
    pub driver: String,
    /// The address of the server. SQLite does not need it.
    pub host: String,
    /// The port of the server. 0 is the one that the database normally has.
    pub port: u16,
    /// The name of the database. For SQLite, this is the path of the file, or `:memory:`.
    pub database: String,
    /// The name of the user. SQLite does not need it.
    pub username: String,
    /// The password of the user. SQLite does not need it.
    pub password: String,
    /// How many connections can be open at the same time. 0 is the default of SQLx, which is 10.
    /// The lock of the migrations needs at least 2 on PostgreSQL and MySQL.
    pub max_open_conns: u32,
    /// This has no effect, because SQLx has no limit for connections that wait. It is here because
    /// `migration.json` of the Go version can have it.
    pub max_idle_conns: u32,
    /// After how much time a connection is replaced by a new one. Zero is never.
    pub conn_max_lifetime: Duration,
    /// Other settings of the connection:
    ///
    /// | Database | Name | Value |
    /// |---|---|---|
    /// | PostgreSQL | `sslmode` | `disable` (the default), `allow`, `prefer`, `require`, `verify-ca` or `verify-full` |
    /// | MySQL | `sslmode` | `disabled`, `preferred` (the default), `required`, `verify_ca` or `verify_identity` |
    /// | MySQL | `charset`, `collation` | Such as `utf8mb4` and `utf8mb4_unicode_ci` |
    /// | MySQL | `parseTime`, `loc` | Ignored: only the driver of Go needs them |
    /// | SQLite | `_pragma` | Such as `foreign_keys(1)`. Put `&_pragma=` before the next one |
    ///
    /// Any other name is an error.
    pub options: BTreeMap<String, String>,
}

impl fmt::Debug for ConnectionConfig {
    /// Without the password, because this ends up in logs.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectionConfig")
            .field("driver", &self.driver)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("database", &self.database)
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}
