use super::{Blueprint, ColumnDefinition, ColumnType, Grammar};
use super::{check_columns, check_foreign_keys, primary_key, surround};
use crate::Result;
use crate::schema::{Dialect, IndexDefinition, blueprint::Command, index::IndexType};

#[derive(Debug)]
pub(crate) struct PostgresGrammar;

impl PostgresGrammar {
    fn compile_column(&self, column: &ColumnDefinition) -> Result<String> {
        let mut sql = format!("{} {}", self.quote(&column.name), self.column_type(column)?);
        // The SERIAL types are NOT NULL already.
        let is_serial = column.is_auto_increment && column.column_type.is_integer();
        if !column.is_nullable && !is_serial {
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

    fn compile_index(&self, table: &str, index: &IndexDefinition) -> String {
        let columns = self.quote_list(&index.columns);
        let (create, method, columns) = match index.index_type {
            IndexType::Regular => ("CREATE INDEX", "", columns),
            IndexType::Unique => ("CREATE UNIQUE INDEX", "", columns),
            // One search vector for each column. Unlike all columns in one vector, this still
            // finds a row in which another column is NULL.
            IndexType::Fulltext => {
                let vectors: Vec<_> = index
                    .columns
                    .iter()
                    .map(|column| format!("to_tsvector('english', {})", self.quote(column)))
                    .collect();
                ("CREATE INDEX", " USING GIN", vectors.join(", "))
            }
            IndexType::Spatial => ("CREATE INDEX", " USING GIST", columns),
        };
        format!(
            "{create} {} ON {}{method} ({columns})",
            self.quote(&index.name),
            self.quote(table)
        )
    }
}

impl Grammar for PostgresGrammar {
    fn dialect(&self) -> Dialect {
        Dialect::Postgres
    }

    fn quote(&self, name: &str) -> String {
        surround(name, '"')
    }

    fn quote_text(&self, text: &str) -> String {
        surround(text, '\'')
    }

    fn column_type(&self, column: &ColumnDefinition) -> Result<String> {
        let counts_up = column.is_auto_increment;
        Ok(match &column.column_type {
            ColumnType::String { length: 0 } => "VARCHAR(255)".to_owned(),
            ColumnType::String { length } => format!("VARCHAR({length})"),
            ColumnType::Char { length: 0 } => "CHAR(255)".to_owned(),
            ColumnType::Char { length } => format!("CHAR({length})"),
            ColumnType::Text | ColumnType::MediumText | ColumnType::LongText => "TEXT".to_owned(),
            ColumnType::TinyInt | ColumnType::SmallInt if counts_up => "SMALLSERIAL".to_owned(),
            ColumnType::TinyInt | ColumnType::SmallInt => "SMALLINT".to_owned(),
            ColumnType::Integer if counts_up => "SERIAL".to_owned(),
            ColumnType::Integer => "INTEGER".to_owned(),
            ColumnType::BigInteger if counts_up => "BIGSERIAL".to_owned(),
            ColumnType::BigInteger => "BIGINT".to_owned(),
            ColumnType::Decimal {
                precision: 0,
                scale,
            } => format!("DECIMAL(10, {scale})"),
            ColumnType::Decimal { precision, scale } => format!("DECIMAL({precision}, {scale})"),
            ColumnType::Float => "DOUBLE PRECISION".to_owned(),
            ColumnType::Boolean => "BOOLEAN".to_owned(),
            ColumnType::Date => "DATE".to_owned(),
            ColumnType::Timestamp => "TIMESTAMPTZ".to_owned(),
            ColumnType::Uuid => "UUID".to_owned(),
            ColumnType::Json => "JSONB".to_owned(),
            ColumnType::Binary => "BYTEA".to_owned(),
            ColumnType::Enum { allowed } => format!(
                "VARCHAR(255) CHECK ({} IN ({}))",
                self.quote(&column.name),
                self.enum_values(column, allowed)?
            ),
        })
    }

    #[cfg(feature = "time")]
    fn format_timestamp(&self, value: time::OffsetDateTime) -> String {
        let (hours, minutes, _) = value.offset().as_hms();
        let sign = if value.offset().is_negative() {
            '-'
        } else {
            '+'
        };
        format!(
            "{}{}{sign}{:02}:{:02}",
            super::format_seconds(value),
            super::format_fraction(value),
            hours.abs(),
            minutes.abs()
        )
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

        let table = self.quote(blueprint.table());
        // A foreign key to a unique index of this same table has to wait for that index.
        let mut waiting = Vec::new();
        for key in blueprint.foreign_keys() {
            let sql = self.compile_foreign_key(key);
            if key.referenced_table == blueprint.table()
                && has_unique_index(blueprint, &key.referenced_column)
            {
                waiting.push(format!("ALTER TABLE {table} ADD {sql}"));
            } else {
                parts.push(sql);
            }
        }

        let mut statements = vec![format!("CREATE TABLE {table} ({})", parts.join(", "))];
        // A unique index is no constraint of the table, because DROP INDEX refuses to remove
        // the index of a constraint.
        for index in blueprint.indexes() {
            statements.push(self.compile_index(blueprint.table(), index));
        }
        statements.append(&mut waiting);
        Ok(statements)
    }

    fn compile_alter(&self, blueprint: &Blueprint) -> Result<Vec<String>> {
        check_foreign_keys(blueprint)?;

        let alter = format!("ALTER TABLE {}", self.quote(blueprint.table()));
        let (before, after) = blueprint.alter_columns();
        let mut statements = Vec::new();
        for column in before {
            statements.push(format!(
                "{alter} ADD COLUMN {}",
                self.compile_column(column)?
            ));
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
                    format!("{alter} DROP CONSTRAINT {}", self.quote(name))
                }
            });
        }
        for column in after {
            statements.push(format!(
                "{alter} ADD COLUMN {}",
                self.compile_column(column)?
            ));
        }
        // After the commands, which may drop the column of the primary key before it.
        let primary_key = primary_key(blueprint);
        if !primary_key.is_empty() {
            statements.push(format!(
                "{alter} ADD PRIMARY KEY ({})",
                self.quote_list(&primary_key)
            ));
        }
        for index in blueprint.indexes() {
            statements.push(self.compile_index(blueprint.table(), index));
        }
        for key in blueprint.foreign_keys() {
            statements.push(format!("{alter} ADD {}", self.compile_foreign_key(key)));
        }
        Ok(statements)
    }

    /// Looks in the first schema of the `search_path` that exists, where `CREATE TABLE` makes
    /// a table.
    fn compile_has_table(&self, table: &str) -> String {
        format!(
            "SELECT COUNT(*) FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_name = {}",
            self.quote_text(table)
        )
    }

    fn compile_has_column(&self, table: &str, column: &str) -> String {
        format!(
            "SELECT COUNT(*) FROM information_schema.columns \
             WHERE table_schema = current_schema() AND table_name = {} AND column_name = {}",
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
        "SELECT tablename FROM pg_tables WHERE schemaname = current_schema()"
    }

    /// Makes the current schema again, and leaves the others alone. It is one statement, because
    /// `current_schema()` does not know the name any more once the schema is gone.
    fn compile_drop_all_tables(&self, _tables: &[String]) -> Vec<String> {
        vec![
            "DO $$ DECLARE s text := current_schema(); BEGIN \
             IF s IS NULL THEN RAISE EXCEPTION 'no schema in the search_path exists'; END IF; \
             EXECUTE format('DROP SCHEMA %I CASCADE', s); \
             EXECUTE format('CREATE SCHEMA %I', s); \
             END $$"
                .to_owned(),
        ]
    }

    fn compile_tracking_table(&self, table: &str) -> String {
        format!(
            "CREATE TABLE IF NOT EXISTS {} (
\t\tid         SERIAL PRIMARY KEY,
\t\tmigration  VARCHAR(255) NOT NULL UNIQUE,
\t\tbatch      INTEGER NOT NULL,
\t\tcreated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
\t)",
            self.quote_qualified(table)
        )
    }

    fn placeholder(&self, position: usize) -> String {
        format!("${position}")
    }

    fn compile_try_lock(&self) -> Option<&'static str> {
        Some("SELECT pg_try_advisory_lock(hashtext($1))")
    }

    fn compile_unlock(&self) -> Option<&'static str> {
        Some("SELECT pg_advisory_unlock(hashtext($1))")
    }
}

/// Whether there is a unique index on this column alone.
fn has_unique_index(blueprint: &Blueprint, column: &str) -> bool {
    blueprint
        .indexes()
        .iter()
        .any(|index| index.index_type == IndexType::Unique && index.columns == [column])
}
