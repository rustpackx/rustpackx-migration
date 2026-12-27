use super::{Blueprint, ColumnDefinition, ColumnType, Grammar};
use super::{check_columns, check_foreign_keys, surround};
use crate::schema::{ForeignKeyDefinition, blueprint::Command, index::IndexType};
use crate::{Error, Result};

#[derive(Debug)]
pub(crate) struct SqliteGrammar;

impl SqliteGrammar {
    fn compile_column(&self, column: &ColumnDefinition) -> Result<String> {
        let mut sql = format!("{} {}", self.quote(&column.name), self.column_type(column)?);
        if is_row_id(column) {
            return Ok(sql); // The type says everything already.
        }
        if !column.is_nullable {
            sql.push_str(" NOT NULL");
        }
        if let Some(value) = &column.default {
            sql.push_str(&format!(" DEFAULT {}", self.default_value(column, value)));
        }
        if column.is_unique {
            sql.push_str(" UNIQUE");
        }
        Ok(sql)
    }

    /// A unique index is no constraint of the table, because SQLite cannot drop a constraint.
    fn compile_indexes(&self, blueprint: &Blueprint) -> Result<Vec<String>> {
        let mut statements = Vec::new();
        for index in blueprint.indexes() {
            let create = match index.index_type {
                IndexType::Regular => "CREATE INDEX",
                IndexType::Unique => "CREATE UNIQUE INDEX",
                IndexType::Fulltext => return Err(unsupported_index("fulltext")),
                IndexType::Spatial => return Err(unsupported_index("spatial")),
            };
            statements.push(format!(
                "{create} {} ON {} ({})",
                self.quote(&index.name),
                self.quote(blueprint.table()),
                self.quote_list(&index.columns)
            ));
        }
        Ok(statements)
    }
}

impl Grammar for SqliteGrammar {
    fn quote(&self, name: &str) -> String {
        surround(name, '"')
    }

    fn quote_text(&self, text: &str) -> String {
        surround(text, '\'')
    }

    fn column_type(&self, column: &ColumnDefinition) -> Result<String> {
        if is_row_id(column) {
            return Ok("INTEGER PRIMARY KEY AUTOINCREMENT".to_owned());
        }
        Ok(match &column.column_type {
            ColumnType::String { .. }
            | ColumnType::Char { .. }
            | ColumnType::Text
            | ColumnType::MediumText
            | ColumnType::LongText
            | ColumnType::Date
            | ColumnType::Timestamp
            | ColumnType::Uuid
            | ColumnType::Json => "TEXT".to_owned(),
            ColumnType::TinyInt
            | ColumnType::SmallInt
            | ColumnType::Integer
            | ColumnType::BigInteger
            | ColumnType::Boolean => "INTEGER".to_owned(),
            ColumnType::Decimal { .. } | ColumnType::Float => "REAL".to_owned(),
            ColumnType::Binary => "BLOB".to_owned(),
            ColumnType::Enum { allowed } => format!(
                "TEXT CHECK ({} IN ({}))",
                self.quote(&column.name),
                self.enum_values(column, allowed)?
            ),
        })
    }

    /// In UTC, like `CURRENT_TIMESTAMP`, because the text has no time zone.
    #[cfg(feature = "time")]
    fn format_timestamp(&self, value: time::OffsetDateTime) -> String {
        let value = value.to_offset(time::UtcOffset::UTC);
        format!(
            "{}{}",
            super::format_seconds(value),
            super::format_fraction(value)
        )
    }

    fn compile_create(&self, blueprint: &Blueprint) -> Result<Vec<String>> {
        check_columns(blueprint)?;
        check_foreign_keys(blueprint)?;

        let mut parts = Vec::new();
        for column in blueprint.columns() {
            parts.push(self.compile_column(column)?);
        }
        let primary_key: Vec<_> = blueprint
            .columns()
            .filter(|column| column.is_primary && !is_row_id(column))
            .map(|column| column.name.clone())
            .collect();
        if !primary_key.is_empty() {
            parts.push(format!("PRIMARY KEY ({})", self.quote_list(&primary_key)));
        }
        for key in blueprint.foreign_keys() {
            parts.push(self.compile_foreign_key(key));
        }

        let table = self.quote(blueprint.table());
        let mut statements = vec![format!("CREATE TABLE {table} ({})", parts.join(", "))];
        statements.extend(self.compile_indexes(blueprint)?);
        Ok(statements)
    }

    /// SQLite can add a foreign key only together with its column. It cannot add a primary key
    /// or drop a foreign key at all. Those are errors, before anything has run.
    fn compile_alter(&self, blueprint: &Blueprint) -> Result<Vec<String>> {
        check_foreign_keys(blueprint)?;

        let table = self.quote(blueprint.table());
        let alter = format!("ALTER TABLE {table}");
        let mut foreign_keys: Vec<&ForeignKeyDefinition> =
            blueprint.foreign_keys().iter().collect();
        let mut unique_indexes = Vec::new();

        let mut add_column = |column: &ColumnDefinition| {
            if column.is_primary {
                return Err(Error::InvalidSchema(format!(
                    "column {:?}: SQLite cannot add a primary key to an existing table",
                    column.name
                )));
            }
            let mut column = column.clone();
            if column.is_unique {
                // SQLite cannot add a unique column. An index does the same, with the name
                // that `unique_index` gives it.
                column.is_unique = false;
                let name = format!("uniq_{}_{}", blueprint.table(), column.name);
                if !blueprint.indexes().iter().any(|index| index.name == name) {
                    unique_indexes.push(format!(
                        "CREATE UNIQUE INDEX {} ON {table} ({})",
                        self.quote(&name),
                        self.quote(&column.name)
                    ));
                }
            }
            let mut sql = format!("{alter} ADD COLUMN {}", self.compile_column(&column)?);
            foreign_keys.retain(|key| {
                let is_here = key.column == column.name;
                if is_here {
                    let references = self.compile_references(key);
                    sql.push_str(&format!(
                        " CONSTRAINT {} {references}",
                        self.quote(&key.name)
                    ));
                }
                !is_here
            });
            Ok(sql)
        };

        let (before, after) = blueprint.alter_columns();
        let mut statements = Vec::new();
        for column in before {
            statements.push(add_column(column)?);
        }
        for command in blueprint.commands() {
            statements.push(match command {
                Command::DropColumn(name) => format!("{alter} DROP COLUMN {}", self.quote(name)),
                Command::RenameColumn { from, to } => {
                    format!(
                        "{alter} RENAME COLUMN {} TO {}",
                        self.quote(from),
                        self.quote(to)
                    )
                }
                Command::DropIndex(name) => format!("DROP INDEX {}", self.quote(name)),
                Command::DropForeign(name) => {
                    return Err(Error::InvalidSchema(format!(
                        "foreign key {name:?}: SQLite cannot drop a foreign key; \
                         recreate the table without it"
                    )));
                }
            });
        }
        for column in after {
            statements.push(add_column(column)?);
        }
        if let Some(key) = foreign_keys.first() {
            return Err(Error::InvalidSchema(format!(
                "foreign key {:?}: SQLite cannot add a foreign key to the existing column {:?}, \
                 only to a column added in the same Alter",
                key.name, key.column
            )));
        }
        let mut indexes = self.compile_indexes(blueprint)?;
        statements.append(&mut unique_indexes);
        statements.append(&mut indexes);
        Ok(statements)
    }

    fn compile_has_table(&self, table: &str) -> String {
        format!(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name={}",
            self.quote_text(table)
        )
    }

    fn compile_has_column(&self, table: &str, column: &str) -> String {
        format!(
            "SELECT COUNT(*) FROM pragma_table_info({}) WHERE name={}",
            self.quote_text(table),
            self.quote_text(column)
        )
    }

    fn compile_has_table_in(&self, schema: &str, table: &str) -> String {
        format!(
            "SELECT COUNT(*) FROM {}.sqlite_master WHERE type='table' AND name={}",
            self.quote(schema),
            self.quote_text(table)
        )
    }

    /// Without the tables of SQLite itself.
    fn compile_list_tables(&self) -> &'static str {
        r"SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite\_%' ESCAPE '\'"
    }

    fn compile_list_views(&self) -> Option<&'static str> {
        Some("SELECT name FROM sqlite_master WHERE type='view'")
    }

    fn compile_drop_view(&self, view: &str) -> Option<String> {
        Some(format!("DROP VIEW IF EXISTS {}", self.quote(view)))
    }

    fn compile_drop_all_tables(&self, tables: &[String]) -> Vec<String> {
        let mut statements = vec!["PRAGMA foreign_keys = OFF".to_owned()];
        statements.extend(
            tables
                .iter()
                .map(|table| self.compile_drop_if_exists(table)),
        );
        statements
    }

    fn compile_tracking_table(&self, table: &str) -> String {
        format!(
            "CREATE TABLE IF NOT EXISTS {} (
\t\tid         INTEGER PRIMARY KEY AUTOINCREMENT,
\t\tmigration  VARCHAR(255) NOT NULL UNIQUE,
\t\tbatch      INTEGER NOT NULL,
\t\tcreated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
\t)",
            self.quote_qualified(table)
        )
    }

    /// The lock on the file of the database is enough.
    fn compile_try_lock(&self) -> Option<&'static str> {
        None
    }

    fn compile_unlock(&self) -> Option<&'static str> {
        None
    }
}

/// Whether the column is an integer that is the primary key and counts up. SQLite writes that as
/// part of the type.
fn is_row_id(column: &ColumnDefinition) -> bool {
    column.is_primary && column.is_auto_increment && column.column_type.is_integer()
}

fn unsupported_index(kind: &str) -> Error {
    Error::InvalidSchema(format!("{kind} indexes are not supported by SQLite"))
}
