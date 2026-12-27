//! The SQL of each database. It has to stay the same as that of go-migration, letter by letter;
//! the tests compare it with the files in `tests/golden`.

use super::Dialect;
use super::blueprint::Blueprint;
use super::column::{ColumnDefinition, ColumnType};
use super::default_value::{DefaultValue, Literal};
use super::foreign_key::ForeignKeyDefinition;
use crate::{Error, Result};

#[cfg(feature = "mysql")]
mod mysql;
#[cfg(feature = "postgres")]
mod postgres;
#[cfg(feature = "sqlite")]
mod sqlite;
#[cfg(all(
    test,
    feature = "mysql",
    feature = "postgres",
    feature = "sqlite",
    feature = "time"
))]
mod tests;

#[cfg(feature = "mysql")]
pub(crate) use mysql::MySqlGrammar;
#[cfg(feature = "postgres")]
pub(crate) use postgres::PostgresGrammar;
#[cfg(feature = "sqlite")]
pub(crate) use sqlite::SqliteGrammar;

/// Turns definitions into the SQL of one database. Every `String` is a single statement, because
/// not every driver accepts several at once.
pub(crate) trait Grammar: std::fmt::Debug + Sync {
    fn dialect(&self) -> Dialect;

    /// Quotes the name of a table, column or index. A dot is part of the name.
    fn quote(&self, name: &str) -> String;

    /// Quotes a text.
    fn quote_text(&self, text: &str) -> String;

    /// The type of a column, with what belongs to it, such as `BIGINT UNSIGNED`.
    fn column_type(&self, column: &ColumnDefinition) -> Result<String>;

    /// A date and time without quotes, for a default value.
    #[cfg(feature = "time")]
    fn format_timestamp(&self, value: time::OffsetDateTime) -> String;

    fn compile_create(&self, blueprint: &Blueprint) -> Result<Vec<String>>;

    /// First the new columns, then the commands, the indexes, and the foreign keys.
    fn compile_alter(&self, blueprint: &Blueprint) -> Result<Vec<String>>;

    fn compile_drop(&self, table: &str) -> String {
        format!("DROP TABLE {}", self.quote(table))
    }

    fn compile_drop_if_exists(&self, table: &str) -> String {
        format!("DROP TABLE IF EXISTS {}", self.quote(table))
    }

    fn compile_rename(&self, from: &str, to: &str) -> String {
        format!(
            "ALTER TABLE {} RENAME TO {}",
            self.quote(from),
            self.quote(to)
        )
    }

    /// Counts the tables with this name, where `CREATE TABLE` would make one.
    fn compile_has_table(&self, table: &str) -> String;

    /// Counts the columns with this name.
    fn compile_has_column(&self, table: &str, column: &str) -> String;

    /// Like `compile_has_table`, but in another schema: a database on MySQL, and an attached
    /// file on SQLite.
    fn compile_has_table_in(&self, schema: &str, table: &str) -> String;

    fn compile_list_tables(&self) -> &'static str;

    /// `None` when views disappear together with the tables.
    fn compile_list_views(&self) -> Option<&'static str> {
        None
    }

    fn compile_drop_view(&self, view: &str) -> Option<String> {
        let _ = view;
        None
    }

    /// The statements have to run in this order, on one connection.
    fn compile_drop_all_tables(&self, tables: &[String]) -> Vec<String>;

    /// The table that remembers which migrations ran. Its name can have a schema:
    /// `app.migrations`.
    fn compile_tracking_table(&self, table: &str) -> String;

    /// The name of the parameter at this position, starting at 1.
    fn placeholder(&self, position: usize) -> String {
        let _ = position;
        "?".to_owned()
    }

    /// Tries to take a lock that belongs to the connection. Its name is the only parameter, and
    /// the result is 1 or `TRUE` when it worked. `None` when the database needs no lock.
    fn compile_try_lock(&self) -> Option<&'static str>;

    /// Releases that lock, on the same connection.
    fn compile_unlock(&self) -> Option<&'static str>;

    /// Quotes several names, separated by commas.
    fn quote_list(&self, names: &[String]) -> String {
        names
            .iter()
            .map(|name| self.quote(name))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Quotes the parts of a name like `app.migrations` one by one.
    fn quote_qualified(&self, name: &str) -> String {
        let parts: Vec<_> = name
            .split('.')
            .filter(|part| !part.is_empty())
            .map(|part| self.quote(part))
            .collect();
        if parts.is_empty() {
            self.quote(name)
        } else {
            parts.join(".")
        }
    }

    /// The allowed values of an enum: `'draft','published'`.
    fn enum_values(&self, column: &ColumnDefinition, allowed: &[String]) -> Result<String> {
        if allowed.is_empty() {
            return Err(Error::InvalidSchema(format!(
                "column {:?}: enum column requires at least one allowed value",
                column.name
            )));
        }
        Ok(allowed
            .iter()
            .map(|value| self.quote_text(value))
            .collect::<Vec<_>>()
            .join(","))
    }

    fn default_value(&self, column: &ColumnDefinition, value: &DefaultValue) -> String {
        #[cfg(not(feature = "time"))]
        let _ = column;
        match &value.0 {
            Literal::Null => "NULL".to_owned(),
            Literal::Plain(value) | Literal::Raw(value) => value.clone(),
            Literal::Text(text) => self.quote_text(text),
            #[cfg(feature = "time")]
            Literal::Date(date) => self.quote_text(&format_date(*date)),
            #[cfg(feature = "time")]
            Literal::Timestamp(value) if column.column_type == ColumnType::Date => {
                self.quote_text(&format_date(value.date()))
            }
            #[cfg(feature = "time")]
            Literal::Timestamp(value) => self.quote_text(&self.format_timestamp(*value)),
        }
    }

    fn compile_foreign_key(&self, key: &ForeignKeyDefinition) -> String {
        format!(
            "CONSTRAINT {} FOREIGN KEY ({}) {}",
            self.quote(&key.name),
            self.quote(&key.column),
            self.compile_references(key)
        )
    }

    fn compile_references(&self, key: &ForeignKeyDefinition) -> String {
        let mut sql = format!(
            "REFERENCES {} ({})",
            self.quote(&key.referenced_table),
            self.quote(&key.referenced_column)
        );
        if !key.on_delete.is_empty() {
            sql.push_str(&format!(" ON DELETE {}", key.on_delete));
        }
        if !key.on_update.is_empty() {
            sql.push_str(&format!(" ON UPDATE {}", key.on_update));
        }
        sql
    }
}

/// The names of the columns that form the primary key.
#[cfg(any(feature = "mysql", feature = "postgres"))]
fn primary_key(blueprint: &Blueprint) -> Vec<String> {
    blueprint
        .columns()
        .filter(|column| column.is_primary)
        .map(|column| column.name.clone())
        .collect()
}

fn check_columns(blueprint: &Blueprint) -> Result<()> {
    if blueprint.columns().next().is_none() {
        return Err(Error::InvalidSchema(format!(
            "table {:?}: no columns defined",
            blueprint.table()
        )));
    }
    Ok(())
}

/// SQLite would accept a foreign key that references nothing, and then refuse every new row.
fn check_foreign_keys(blueprint: &Blueprint) -> Result<()> {
    for key in blueprint.foreign_keys() {
        if key.referenced_table.is_empty() || key.referenced_column.is_empty() {
            return Err(Error::InvalidSchema(format!(
                "foreign key on column {column:?}: the referenced column and table are required, \
                 as in foreign({column:?}).references(\"id\").on(\"users\")",
                column = key.column
            )));
        }
    }
    Ok(())
}

/// Puts a text between two of the same quotes, and doubles those inside it.
fn surround(text: &str, quote: char) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push(quote);
    for character in text.chars() {
        if character == quote {
            quoted.push(quote);
        }
        quoted.push(character);
    }
    quoted.push(quote);
    quoted
}

#[cfg(feature = "time")]
pub(crate) fn format_date(date: time::Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// Without a fraction and a time zone.
#[cfg(feature = "time")]
fn format_seconds(value: time::OffsetDateTime) -> String {
    let (hour, minute, second) = value.to_hms();
    format!(
        "{} {hour:02}:{minute:02}:{second:02}",
        format_date(value.date())
    )
}

/// In UTC, like `CURRENT_TIMESTAMP` of MySQL and SQLite, because the text has no time zone.
#[cfg(all(feature = "time", any(feature = "mysql", feature = "sqlite")))]
pub(crate) fn format_utc(value: time::OffsetDateTime) -> String {
    let value = value.to_offset(time::UtcOffset::UTC);
    format!("{}{}", format_seconds(value), format_fraction(value))
}

/// The microseconds without zeros at the end, such as `.25`, or nothing.
#[cfg(feature = "time")]
fn format_fraction(value: time::OffsetDateTime) -> String {
    match value.microsecond() {
        0 => String::new(),
        microsecond => format!(".{microsecond:06}")
            .trim_end_matches('0')
            .to_owned(),
    }
}
