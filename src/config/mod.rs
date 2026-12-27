//! Reads `migration.json`, the configuration of the command line tool. An application can use the
//! same file for its own connections:
//!
//! ```no_run
//! # async fn example() -> rustpackx_migration::Result<()> {
//! use rustpackx_migration::config::Config;
//!
//! let manager = Config::load("migration.json")?.manager()?;
//! let db = manager.default_connection().await?;
//! # Ok(())
//! # }
//! ```

mod interpolate;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use interpolate::{interpolate, rewrite};
use serde_json::{Map, Value};

use crate::database::{ConnectionConfig, Manager};
use crate::{Error, Migrator, Result, duration};

/// What is in `migration.json`. The Go version reads the same file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Config {
    /// The databases, by name.
    pub connections: BTreeMap<String, ConnectionConfig>,
    /// The name of the connection to use. It can be left out when there is only one.
    pub default: Option<String>,
    /// The table that remembers which migrations ran: `migrations`.
    pub migration_table: String,
    /// Where `make:migration` puts a file: `database/migrations`.
    pub migration_dir: String,
    /// Where `make:seeder` puts a file: `database/seeders`.
    pub seeder_dir: String,
    /// Where `make:factory` puts a file: `database/factories`.
    pub factory_dir: String,
    /// The least important messages to log: `debug`, `info` (the default), `warn` or `error`.
    pub log_level: String,
    /// Where messages go: `console` (the default), `file` or `both`.
    pub log_output: String,
    /// The file for messages: `migration.log`.
    pub log_file: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            connections: BTreeMap::new(),
            default: None,
            migration_table: Migrator::DEFAULT_TABLE_NAME.to_owned(),
            migration_dir: "database/migrations".to_owned(),
            seeder_dir: "database/seeders".to_owned(),
            factory_dir: "database/factories".to_owned(),
            log_level: "info".to_owned(),
            log_output: "console".to_owned(),
            log_file: "migration.log".to_owned(),
        }
    }
}

/// Finds a variable of the environment.
type Lookup<'a> = &'a dyn Fn(&str) -> Option<String>;

fn environment(name: &str) -> Option<String> {
    let value = std::env::var_os(name)?;
    Some(value.to_string_lossy().into_owned())
}

impl Config {
    /// Reads a JSON file. `${NAME}` in it is replaced with the variable `NAME` of the environment,
    /// which has to exist and can have any character. `$${NAME}` is the text `${NAME}`.
    ///
    /// What is not in the file gets its default. Whether everything makes sense is only checked by
    /// [`validate`](Self::validate) and [`manager`](Self::manager).
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        Self::parse(&read(path.as_ref())?, &environment)
    }

    /// Like [`load`](Self::load), but without the connections. Their variables do not have to
    /// exist.
    pub fn load_settings(path: impl AsRef<Path>) -> Result<Self> {
        Self::parse_settings(&read(path.as_ref())?, &environment)
    }

    /// Reads the variables that the tool uses when there is no file: `GOMIGRATE_MIGRATION_TABLE`
    /// and so on for the settings, and one connection from `GOMIGRATE_DB_DRIVER`,
    /// `GOMIGRATE_DB_HOST`, `GOMIGRATE_DB_PORT`, `GOMIGRATE_DB_DATABASE`,
    /// `GOMIGRATE_DB_USERNAME` and `GOMIGRATE_DB_PASSWORD`. Its name is that in
    /// `GOMIGRATE_DEFAULT_CONNECTION`, or `default`.
    pub fn from_env() -> Result<Self> {
        Self::from_variables(&environment)
    }

    fn parse(text: &str, lookup: Lookup<'_>) -> Result<Self> {
        let text = interpolate(text, lookup)?;
        let mut config = Self::default();
        for (key, value) in object(&text)? {
            // The JSON of Go does not see the difference between upper and lower case either.
            let setting = match key.to_ascii_lowercase().as_str() {
                "connections" => {
                    config.connections = connections(value)?;
                    continue;
                }
                "default" => {
                    config.default = Some(string(&key, value)?).filter(|name| !name.is_empty());
                    continue;
                }
                "migration_table" => &mut config.migration_table,
                "migration_dir" => &mut config.migration_dir,
                "seeder_dir" => &mut config.seeder_dir,
                "factory_dir" => &mut config.factory_dir,
                "log_level" => &mut config.log_level,
                "log_output" => &mut config.log_output,
                "log_file" => &mut config.log_file,
                _ => continue,
            };
            replace(setting, string(&key, value)?);
        }
        Ok(config)
    }

    fn parse_settings(text: &str, lookup: Lookup<'_>) -> Result<Self> {
        // `"port": ${DB_PORT}` is not JSON until it has quotes.
        let quoted = rewrite(text, |placeholder| {
            if placeholder.escaped || placeholder.in_string {
                placeholder.text.into()
            } else {
                format!("\"{}\"", placeholder.text).into()
            }
        });
        let mut settings = object(&quoted)?;
        settings.retain(|key, _| !key.eq_ignore_ascii_case("connections"));
        Self::parse(&Value::Object(settings).to_string(), lookup)
    }

    fn from_variables(lookup: Lookup<'_>) -> Result<Self> {
        let get = |name: &str| lookup(&format!("GOMIGRATE_{name}")).unwrap_or_default();
        let mut config = Self::default();
        replace(&mut config.migration_table, get("MIGRATION_TABLE"));
        replace(&mut config.migration_dir, get("MIGRATION_DIR"));
        replace(&mut config.seeder_dir, get("SEEDER_DIR"));
        replace(&mut config.factory_dir, get("FACTORY_DIR"));
        replace(&mut config.log_level, get("LOG_LEVEL"));
        replace(&mut config.log_output, get("LOG_OUTPUT"));
        replace(&mut config.log_file, get("LOG_FILE"));

        let mut name = "default".to_owned();
        replace(&mut name, get("DEFAULT_CONNECTION"));
        let connection = ConnectionConfig {
            driver: get("DB_DRIVER"),
            host: get("DB_HOST"),
            port: number(&get("DB_PORT"))
                .map_err(|problem| Error::InvalidConfig(format!("GOMIGRATE_DB_PORT {problem}")))?,
            database: get("DB_DATABASE"),
            username: get("DB_USERNAME"),
            password: get("DB_PASSWORD"),
            ..ConnectionConfig::default()
        };
        let needed = [&connection.driver, &connection.host, &connection.database];
        if needed.iter().any(|value| !value.is_empty()) {
            config.connections.insert(name.clone(), connection);
        }
        config.default = Some(name);
        Ok(config)
    }

    /// Checks all settings and connections. The error has every problem, and not only the first.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Vec::new();
        if self.connections.is_empty() {
            problems.push("at least one connection must be defined".to_owned());
        }
        for (name, connection) in &self.connections {
            let mut problem = |text: &str| problems.push(format!("connections.{name}.{text}"));
            let is_sqlite = matches!(connection.driver.as_str(), "sqlite" | "sqlite3");
            match connection.driver.as_str() {
                "" => problem("driver is required"),
                "postgres" | "mysql" | "sqlite" | "sqlite3" => {}
                _ => problem("driver must be one of: postgres, mysql, sqlite, sqlite3"),
            }
            if connection.host.is_empty() && !is_sqlite {
                problem("host is required");
            }
            if connection.database.is_empty() {
                problem("database is required");
            }
        }
        if !["debug", "info", "warn", "error"].contains(&self.log_level.as_str()) {
            problems.push("log_level must be one of: debug, info, warn, error".to_owned());
        }
        if !["console", "file", "both"].contains(&self.log_output.as_str()) {
            problems.push("log_output must be one of: console, file, both".to_owned());
        }
        if problems.is_empty() {
            return Ok(());
        }
        Err(not_valid(&problems.join(", ")))
    }

    /// Checks everything, and makes a [`Manager`] with these connections and this default. It does
    /// not connect yet.
    pub fn manager(&self) -> Result<Manager> {
        self.validate()?;
        let mut manager = Manager::new();
        for (name, connection) in &self.connections {
            manager.add_connection(name, connection.clone())?;
        }
        match &self.default {
            Some(name) => manager.set_default(name)?,
            None if self.connections.len() > 1 => {
                let names: Vec<_> = self.connections.keys().map(String::as_str).collect();
                let names = names.join(", ");
                return Err(not_valid(&format!(
                    "\"default\" must name the connection to use, one of: {names}"
                )));
            }
            None => {}
        }
        Ok(manager)
    }
}

fn read(path: &Path) -> Result<String> {
    let text = std::fs::read_to_string(path).map_err(|source| Error::ReadConfig {
        path: path.to_owned(),
        source,
    })?;
    let extension = path.extension().unwrap_or_default();
    if !extension.eq_ignore_ascii_case("json") {
        return Err(Error::InvalidConfig(format!(
            "unsupported config file format: {}",
            path.display()
        )));
    }
    Ok(text)
}

fn not_valid(problems: &str) -> Error {
    Error::InvalidConfig(format!("configuration validation failed: {problems}"))
}

fn not_readable(problem: impl std::fmt::Display) -> Error {
    Error::InvalidConfig(format!("failed to parse JSON config: {problem}"))
}

fn object(text: &str) -> Result<Map<String, Value>> {
    serde_json::from_str(text).map_err(not_readable)
}

/// An empty value means that the setting is not set.
fn replace(setting: &mut String, value: String) {
    if !value.is_empty() {
        *setting = value;
    }
}

fn string(field: &str, value: Value) -> Result<String> {
    match value {
        Value::Null => Ok(String::new()),
        Value::String(text) => Ok(text),
        // Without the value, because it can be a password.
        _ => Err(not_readable(format!("{field} must be a text"))),
    }
}

fn members(field: &str, value: Value) -> Result<Map<String, Value>> {
    match value {
        Value::Null => Ok(Map::new()),
        Value::Object(members) => Ok(members),
        _ => Err(not_readable(format!("{field} must be an object"))),
    }
}

fn connections(value: Value) -> Result<BTreeMap<String, ConnectionConfig>> {
    let connections = members("connections", value)?.into_iter();
    connections
        .map(|(name, value)| {
            let connection = connection(&name, members(&name, value)?)?;
            Ok((name, connection))
        })
        .collect()
}

fn connection(name: &str, settings: Map<String, Value>) -> Result<ConnectionConfig> {
    let mut connection = ConnectionConfig::default();
    for (key, value) in settings {
        let key = key.to_ascii_lowercase();
        // A number can be in a string, because that is what `"${DB_PORT}"` becomes.
        let scalar = match &value {
            Value::Null => String::new(),
            Value::String(text) => text.trim().to_owned(),
            other => other.to_string(),
        };
        let wrong = |problem| not_readable(format!("connections.{name}.{key} {problem}"));
        match key.as_str() {
            "driver" => connection.driver = string(&key, value)?,
            "host" => connection.host = string(&key, value)?,
            "database" => connection.database = string(&key, value)?,
            "username" => connection.username = string(&key, value)?,
            "password" => connection.password = string(&key, value)?,
            "port" => connection.port = number(&scalar).map_err(wrong)?,
            "max_open_conns" => connection.max_open_conns = number(&scalar).map_err(wrong)?,
            "max_idle_conns" => connection.max_idle_conns = number(&scalar).map_err(wrong)?,
            "conn_max_lifetime" => {
                connection.conn_max_lifetime = lifetime(&scalar).map_err(wrong)?;
            }
            "options" => {
                for (option, value) in members(&key, value)? {
                    let value = string(&option, value)?;
                    connection.options.insert(option, value);
                }
            }
            _ => {}
        }
    }
    Ok(connection)
}

/// Reads a number that is not negative, or says what is wrong with it. An empty text is 0, which
/// means that it is not set.
fn number<T: TryFrom<u64>>(text: &str) -> Result<T, String> {
    let number = match text {
        "" => 0,
        _ => text
            .parse::<i64>()
            .map_err(|_| format!("must be a whole number, got {text:?}"))?,
    };
    let number = u64::try_from(number).map_err(|_| format!("must be non-negative, got {text}"))?;
    T::try_from(number).map_err(|_| format!("is too large: {text}"))
}

/// Reads `5m`, or a number of nanoseconds, which is how Go writes a duration as a number.
fn lifetime(text: &str) -> Result<Duration, String> {
    if text.is_empty() {
        return Ok(Duration::ZERO);
    }
    if let Ok(nanos) = text.parse::<i64>() {
        return Ok(Duration::from_nanos(nanos.max(0).unsigned_abs()));
    }
    duration::parse(text)
        .ok_or_else(|| format!("must be a duration such as \"5m\" or \"30s\", got {text:?}"))
}

#[cfg(test)]
mod tests;
