//! From a [`ConnectionConfig`] to a pool of SQLx.

#[cfg(feature = "mysql")]
use sqlx::Executor;
use sqlx::pool::PoolOptions;
use sqlx::{ConnectOptions, Connection, Database, Pool};

use super::ConnectionConfig;
use crate::{Db, Error, Result};

type OptionsOf<DB> = <<DB as Database>::Connection as Connection>::Options;

pub(super) async fn open(name: &str, config: &ConnectionConfig) -> Result<Db> {
    match config.driver.as_str() {
        #[cfg(feature = "postgres")]
        "postgres" => {
            let options = postgres(name, config)?;
            pool::<sqlx::Postgres>(name, config, options, PoolOptions::new()).await
        }
        #[cfg(feature = "mysql")]
        "mysql" => {
            let options = mysql(name, config)?;
            let own_mode = sqlx::mysql::MySqlPoolOptions::new().after_connect(|connection, _| {
                Box::pin(async { connection.execute(WITHOUT_IGNORE_SPACE).await.map(|_| ()) })
            });
            pool::<sqlx::MySql>(name, config, options, own_mode).await
        }
        #[cfg(feature = "sqlite")]
        "sqlite" | "sqlite3" => {
            let options = sqlite(name, config)?;
            pool::<sqlx::Sqlite>(name, config, options, PoolOptions::new()).await
        }
        driver => Err(Error::DriverNotFound {
            connection: name.to_owned(),
            driver: driver.to_owned(),
        }),
    }
}

/// SQLx asks MySQL to ignore spaces before the bracket of a function. Then `CREATE TABLE count (`
/// is an error, and it is not in Go. There is no option for this, and the server can have the same
/// setting itself.
#[cfg(feature = "mysql")]
const WITHOUT_IGNORE_SPACE: &str = "SET sql_mode = IF(\
    FIND_IN_SET('IGNORE_SPACE', @@GLOBAL.sql_mode), \
    @@sql_mode, \
    REPLACE(@@sql_mode, 'IGNORE_SPACE', '')\
)";

async fn pool<DB: Database>(
    name: &str,
    config: &ConnectionConfig,
    options: OptionsOf<DB>,
    mut pool: PoolOptions<DB>,
) -> Result<Db>
where
    Db: From<Pool<DB>>,
{
    // While a server refuses connections, a pool of SQLx tries again for 30 seconds, and then only
    // says that it took too long. One connection without the pool gives the reason at once.
    let first = async { options.connect().await?.close().await };
    first.await.map_err(|source| Error::ConnectionFailed {
        connection: name.to_owned(),
        source,
    })?;

    let lifetime = config.conn_max_lifetime;
    pool = pool
        // SQLx closes a connection after half an hour, and Go does not.
        .max_lifetime((!lifetime.is_zero()).then_some(lifetime))
        .idle_timeout(None);
    if config.max_open_conns > 0 {
        pool = pool.max_connections(config.max_open_conns);
    }
    Ok(pool.connect_lazy_with(options).into())
}

fn invalid(connection: &str, option: &str, problem: impl std::fmt::Display) -> Error {
    Error::InvalidConfig(format!(
        "connection {connection:?}: options.{option}: {problem}"
    ))
}

/// A setting without an effect would be a surprise, so an unknown one is an error.
fn unknown(connection: &str, option: &str, known: &str) -> Error {
    let problem = format!("not supported; this database has {known}");
    invalid(connection, option, problem)
}

/// An address of IPv6 can be written as `[::1]`.
#[cfg(any(feature = "mysql", feature = "postgres"))]
fn host(config: &ConnectionConfig) -> &str {
    config.host.trim_matches(['[', ']'])
}

#[cfg(feature = "postgres")]
fn postgres(name: &str, config: &ConnectionConfig) -> Result<sqlx::postgres::PgConnectOptions> {
    use sqlx::postgres::{PgConnectOptions, PgSslMode};

    // What is empty comes from variables such as PGPORT, like in Go.
    let mut options = PgConnectOptions::new_without_pgpass().ssl_mode(PgSslMode::Disable);
    if !config.host.is_empty() {
        options = options.host(host(config));
    }
    if config.port != 0 {
        options = options.port(config.port);
    }
    if !config.username.is_empty() {
        options = options.username(&config.username);
    }
    if !config.password.is_empty() {
        options = options.password(&config.password);
    }
    if !config.database.is_empty() {
        options = options.database(&config.database);
    }
    for (key, value) in &config.options {
        options = match key.as_str() {
            "sslmode" => options.ssl_mode(value.parse().map_err(|e| invalid(name, key, e))?),
            _ => return Err(unknown(name, key, "sslmode")),
        };
    }
    Ok(options)
}

#[cfg(feature = "mysql")]
fn mysql(name: &str, config: &ConnectionConfig) -> Result<sqlx::mysql::MySqlConnectOptions> {
    // SQLx changes the time zone and the `sql_mode`. Then the same migration could do something
    // else than in Go.
    let mut options = sqlx::mysql::MySqlConnectOptions::new()
        .timezone(None)
        .pipes_as_concat(false)
        .no_engine_substitution(false);
    if !config.host.is_empty() {
        options = options.host(host(config));
    }
    if config.port != 0 {
        options = options.port(config.port);
    }
    if !config.username.is_empty() {
        options = options.username(&config.username);
    }
    if !config.password.is_empty() {
        options = options.password(&config.password);
    }
    if !config.database.is_empty() {
        options = options.database(&config.database);
    }
    for (key, value) in &config.options {
        options = match key.as_str() {
            "sslmode" => options.ssl_mode(value.parse().map_err(|e| invalid(name, key, e))?),
            // The driver of Go takes a list, and uses the first one that the server knows.
            "charset" => options.charset(value.split(',').next().unwrap_or(value).trim()),
            "collation" => options.collation(value),
            "parseTime" | "loc" => options,
            _ => return Err(unknown(name, key, "sslmode, charset and collation")),
        };
    }
    Ok(options)
}

#[cfg(feature = "sqlite")]
fn sqlite(name: &str, config: &ConnectionConfig) -> Result<sqlx::sqlite::SqliteConnectOptions> {
    use sqlx::sqlite::SqliteConnectOptions;

    let database = config.database.as_str();
    let (path, parameters) = database.split_once('?').unwrap_or((database, ""));
    // SQLite itself reads the parameters of such a name, and ignores those that it does not know.
    let is_uri = path.starts_with("file:");
    let mut options = match path {
        // All connections of the pool share it.
        ":memory:" => "sqlite::memory:"
            .parse()
            .map_err(|e| invalid(name, "database", e))?,
        _ if is_uri => SqliteConnectOptions::new().filename(database),
        _ => SqliteConnectOptions::new().filename(path),
    };
    options = options.create_if_missing(true).foreign_keys(false);

    let own = parameters.split('&').filter(|text| !text.is_empty());
    let own = own.filter(|text| !is_uri || text.starts_with("_pragma="));
    // The options are parameters too, so one value can have several: `a(1)&_pragma=b(2)`.
    let added = config.options.iter();
    let added: Vec<_> = added.map(|(key, value)| format!("{key}={value}")).collect();
    for parameter in own.chain(added.iter().flat_map(|text| text.split('&'))) {
        let (key, value) = parameter.split_once('=').unwrap_or((parameter, ""));
        if key != "_pragma" {
            return Err(unknown(name, key, "_pragma"));
        }
        let call = value
            .strip_suffix(')')
            .and_then(|call| call.split_once('('));
        let Some((pragma, value)) = call.or_else(|| value.split_once('=')) else {
            let problem = format!("{value:?} has to look like foreign_keys(1)");
            return Err(invalid(name, key, problem));
        };
        options = options.pragma(pragma.trim().to_owned(), value.trim().to_owned());
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(feature = "mysql", feature = "postgres"))]
    fn full() -> ConnectionConfig {
        ConnectionConfig {
            host: "[::1]".to_owned(),
            port: 1234,
            database: "shop/1?a=b".to_owned(),
            username: "me@home".to_owned(),
            password: "p:/?#@".to_owned(),
            ..ConnectionConfig::default()
        }
    }

    /// Go: `TestPostgresDriver_BuildDSN*`.
    #[cfg(feature = "postgres")]
    #[test]
    fn postgres_options() {
        use sqlx::postgres::PgSslMode;

        let options = postgres("a", &full()).expect("valid");
        assert_eq!(options.get_host(), "::1");
        assert_eq!(options.get_port(), 1234);
        assert_eq!(options.get_database(), Some("shop/1?a=b"));
        assert_eq!(options.get_username(), "me@home");
        // SQLx itself would try with encryption first.
        assert!(matches!(options.get_ssl_mode(), PgSslMode::Disable));

        let options = postgres("a", &ConnectionConfig::default()).expect("valid");
        assert_ne!(options.get_port(), 0);
        assert_eq!(options.get_database(), None);
    }

    /// Go: `TestMySQLDriver_BuildDSN` and `TestMySQLDSN_ParsesToTheConfig`.
    #[cfg(feature = "mysql")]
    #[test]
    fn mysql_options() {
        let options = mysql("a", &full()).expect("valid");
        assert_eq!(options.get_host(), "::1");
        assert_eq!(options.get_port(), 1234);
        assert_eq!(options.get_database(), Some("shop/1?a=b"));
        assert_eq!(options.get_username(), "me@home");

        let options = mysql("a", &ConnectionConfig::default()).expect("valid");
        assert_eq!(options.get_port(), 3306);
        assert_eq!(options.get_database(), None);
    }
}
