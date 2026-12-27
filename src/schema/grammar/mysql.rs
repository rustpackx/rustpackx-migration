use super::{Blueprint, ColumnDefinition, ColumnType, Grammar, Literal};
use super::{check_columns, check_foreign_keys, primary_key, surround};
use crate::Result;
use crate::schema::{Dialect, blueprint::Command, index::IndexType};

#[derive(Debug)]
pub(crate) struct MySqlGrammar;

impl MySqlGrammar {
    fn compile_column(&self, column: &ColumnDefinition) -> Result<String> {
        let mut sql = format!("{} {}", self.quote(&column.name), self.column_type(column)?);
        if !column.is_nullable {
            sql.push_str(" NOT NULL");
        } else if column.column_type == ColumnType::Timestamp {
            // Before MySQL 8.0 a TIMESTAMP is NOT NULL unless it says otherwise.
            sql.push_str(" NULL");
        }
        if let Some(value) = &column.default {
            let is_raw = matches!(value.0, Literal::Raw(_));
            let value = self.default_value(column, value);
            // These types only accept an expression, which has parentheses.
            let needs_expression = matches!(
                column.column_type,
                ColumnType::Text
                    | ColumnType::MediumText
                    | ColumnType::LongText
                    | ColumnType::Json
                    | ColumnType::Binary
            );
            if needs_expression && !is_raw {
                sql.push_str(&format!(" DEFAULT ({value})"));
            } else {
                sql.push_str(&format!(" DEFAULT {value}"));
            }
        }
        if column.is_unique {
            sql.push_str(" UNIQUE");
        }
        Ok(sql)
    }
}

impl Grammar for MySqlGrammar {
    fn dialect(&self) -> Dialect {
        Dialect::MySql
    }

    fn quote(&self, name: &str) -> String {
        surround(name, '`')
    }

    /// A backslash is special in a text of MySQL, unlike in the other databases.
    fn quote_text(&self, text: &str) -> String {
        surround(&text.replace('\\', r"\\"), '\'')
    }

    fn column_type(&self, column: &ColumnDefinition) -> Result<String> {
        let number = |name: &str| {
            let mut sql = name.to_owned();
            if column.is_unsigned {
                sql.push_str(" UNSIGNED");
            }
            if column.is_auto_increment && column.column_type.is_integer() {
                sql.push_str(" AUTO_INCREMENT");
            }
            sql
        };
        Ok(match &column.column_type {
            ColumnType::String { length: 0 } => "VARCHAR(255)".to_owned(),
            ColumnType::String { length } => format!("VARCHAR({length})"),
            ColumnType::Char { length: 0 } => "CHAR(255)".to_owned(),
            ColumnType::Char { length } => format!("CHAR({length})"),
            ColumnType::Text => "TEXT".to_owned(),
            ColumnType::MediumText => "MEDIUMTEXT".to_owned(),
            ColumnType::LongText => "LONGTEXT".to_owned(),
            ColumnType::TinyInt => number("TINYINT"),
            ColumnType::SmallInt => number("SMALLINT"),
            ColumnType::Integer => number("INT"),
            ColumnType::BigInteger => number("BIGINT"),
            ColumnType::Decimal {
                precision: 0,
                scale,
            } => number(&format!("DECIMAL(10, {scale})")),
            ColumnType::Decimal { precision, scale } => {
                number(&format!("DECIMAL({precision}, {scale})"))
            }
            ColumnType::Float => number("DOUBLE"),
            ColumnType::Boolean => "TINYINT(1)".to_owned(),
            ColumnType::Date => "DATE".to_owned(),
            ColumnType::Timestamp => "TIMESTAMP".to_owned(),
            ColumnType::Uuid => "CHAR(36)".to_owned(),
            ColumnType::Json => "JSON".to_owned(),
            ColumnType::Binary => "BLOB".to_owned(),
            ColumnType::Enum { allowed } => {
                format!("ENUM({})", self.enum_values(column, allowed)?)
            }
        })
    }

    /// In UTC and without a fraction, because the column holds neither.
    #[cfg(feature = "time")]
    fn format_timestamp(&self, value: time::OffsetDateTime) -> String {
        super::format_seconds(value.to_offset(time::UtcOffset::UTC))
    }

    fn compile_create(&self, blueprint: &Blueprint) -> Result<Vec<String>> {
        check_columns(blueprint)?;
        check_foreign_keys(blueprint)?;

        let mut parts = Vec::new();
        for column in blueprint.columns() {
            parts.push(self.compile_column(column)?);
        }
        let primary_key = primary_key(blueprint);
        if !primary_key.is_empty() {
            parts.push(format!("PRIMARY KEY ({})", self.quote_list(&primary_key)));
        }
        for index in blueprint.indexes() {
            let key = match index.index_type {
                IndexType::Regular => "KEY",
                IndexType::Unique => "UNIQUE KEY",
                IndexType::Fulltext => "FULLTEXT KEY",
                IndexType::Spatial => "SPATIAL KEY",
            };
            parts.push(format!(
                "{key} {} ({})",
                self.quote(&index.name),
                self.quote_list(&index.columns)
            ));
        }
        for key in blueprint.foreign_keys() {
            parts.push(self.compile_foreign_key(key));
        }
        Ok(vec![format!(
            "CREATE TABLE {} ({})",
            self.quote(blueprint.table()),
            parts.join(", ")
        )])
    }

    fn compile_alter(&self, blueprint: &Blueprint) -> Result<Vec<String>> {
        check_foreign_keys(blueprint)?;

        let table = self.quote(blueprint.table());
        let alter = format!("ALTER TABLE {table}");

        let primary_key = primary_key(blueprint);
        let mut add_primary_key = (!primary_key.is_empty())
            .then(|| format!("ADD PRIMARY KEY ({})", self.quote_list(&primary_key)));

        // MySQL only accepts an AUTO_INCREMENT column together with its key, so one statement
        // adds the columns and the primary key. It comes after a dropped column, which may be
        // the primary key before it.
        let in_one_statement = add_primary_key.is_some() && blueprint.columns().any(counts_up);
        let drops_a_column = blueprint
            .commands()
            .iter()
            .any(|command| matches!(command, Command::DropColumn(_)));
        let (before, after) = if in_one_statement && drops_a_column {
            (Vec::new(), blueprint.columns().collect())
        } else {
            blueprint.alter_columns()
        };

        let mut statements = Vec::new();
        let mut add_columns = |columns: Vec<&ColumnDefinition>, statements: &mut Vec<String>| {
            let mut additions = Vec::new();
            for column in &columns {
                additions.push(format!("ADD COLUMN {}", self.compile_column(column)?));
            }
            if in_one_statement && columns.iter().any(|column| counts_up(column)) {
                additions.extend(add_primary_key.take());
                statements.push(format!("{alter} {}", additions.join(", ")));
            } else {
                statements.extend(
                    additions
                        .iter()
                        .map(|addition| format!("{alter} {addition}")),
                );
            }
            Ok::<_, crate::Error>(())
        };

        add_columns(before, &mut statements)?;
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
                Command::DropIndex(name) => format!("{alter} DROP INDEX {}", self.quote(name)),
                Command::DropForeign(name) => {
                    format!("{alter} DROP FOREIGN KEY {}", self.quote(name))
                }
            });
        }
        add_columns(after, &mut statements)?;
        if let Some(add_primary_key) = add_primary_key {
            statements.push(format!("{alter} {add_primary_key}"));
        }
        for index in blueprint.indexes() {
            let create = match index.index_type {
                IndexType::Regular => "CREATE INDEX",
                IndexType::Unique => "CREATE UNIQUE INDEX",
                IndexType::Fulltext => "CREATE FULLTEXT INDEX",
                IndexType::Spatial => "CREATE SPATIAL INDEX",
            };
            statements.push(format!(
                "{create} {} ON {table} ({})",
                self.quote(&index.name),
                self.quote_list(&index.columns)
            ));
        }
        for key in blueprint.foreign_keys() {
            statements.push(format!("{alter} ADD {}", self.compile_foreign_key(key)));
        }
        Ok(statements)
    }

    fn compile_rename(&self, from: &str, to: &str) -> String {
        format!("RENAME TABLE {} TO {}", self.quote(from), self.quote(to))
    }

    fn compile_has_table(&self, table: &str) -> String {
        format!(
            "SELECT COUNT(*) FROM information_schema.tables \
             WHERE table_schema = DATABASE() AND table_name = {}",
            self.quote_text(table)
        )
    }

    fn compile_has_column(&self, table: &str, column: &str) -> String {
        format!(
            "SELECT COUNT(*) FROM information_schema.columns \
             WHERE table_schema = DATABASE() AND table_name = {} AND column_name = {}",
            self.quote_text(table),
            self.quote_text(column)
        )
    }

    fn compile_has_table_in(&self, schema: &str, table: &str) -> String {
        format!(
            "SELECT COUNT(*) FROM information_schema.tables \
             WHERE table_schema = {} AND table_name = {}",
            self.quote_text(schema),
            self.quote_text(table)
        )
    }

    fn compile_list_tables(&self) -> &'static str {
        "SELECT table_name FROM information_schema.tables \
         WHERE table_schema = DATABASE() AND table_type = 'BASE TABLE'"
    }

    fn compile_list_views(&self) -> Option<&'static str> {
        Some("SELECT table_name FROM information_schema.views WHERE table_schema = DATABASE()")
    }

    fn compile_drop_view(&self, view: &str) -> Option<String> {
        Some(format!("DROP VIEW IF EXISTS {}", self.quote(view)))
    }

    fn compile_drop_all_tables(&self, tables: &[String]) -> Vec<String> {
        let mut statements = vec!["SET FOREIGN_KEY_CHECKS = 0".to_owned()];
        statements.extend(
            tables
                .iter()
                .map(|table| self.compile_drop_if_exists(table)),
        );
        statements.push("SET FOREIGN_KEY_CHECKS = 1".to_owned());
        statements
    }

    fn compile_tracking_table(&self, table: &str) -> String {
        format!(
            "CREATE TABLE IF NOT EXISTS {} (
\t\tid         INT AUTO_INCREMENT PRIMARY KEY,
\t\tmigration  VARCHAR(255) NOT NULL UNIQUE,
\t\tbatch      INTEGER NOT NULL,
\t\tcreated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
\t)",
            self.quote_qualified(table)
        )
    }

    /// The lock is for the whole server, so its name starts with that of the database. MySQL
    /// allows 64 characters; a longer name is replaced by its hash.
    fn compile_try_lock(&self) -> Option<&'static str> {
        Some(
            "SELECT GET_LOCK(IF(CHAR_LENGTH(l.name) > 64, MD5(l.name), l.name), 0) \
             FROM (SELECT CONCAT(DATABASE(), ':', ?) AS name) AS l",
        )
    }

    fn compile_unlock(&self) -> Option<&'static str> {
        Some(
            "SELECT RELEASE_LOCK(IF(CHAR_LENGTH(l.name) > 64, MD5(l.name), l.name)) \
             FROM (SELECT CONCAT(DATABASE(), ':', ?) AS name) AS l",
        )
    }
}

fn counts_up(column: &ColumnDefinition) -> bool {
    column.is_auto_increment && column.column_type.is_integer()
}
