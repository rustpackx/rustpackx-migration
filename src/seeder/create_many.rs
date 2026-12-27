//! `create_many`: many rows with few statements.

use std::collections::BTreeSet;

use sqlx::{AssertSqlSafe, query};

use super::Record;
#[cfg(feature = "postgres")]
use super::postgres;
#[cfg(any(feature = "mysql", feature = "sqlite"))]
use super::record::Data;
use crate::connection::Connection;
#[cfg(all(feature = "time", any(feature = "mysql", feature = "sqlite")))]
use crate::schema::grammar::{format_date, format_utc};
use crate::{Db, Error, Result};

const DEFAULT_CHUNK_SIZE: usize = 500;

impl Db {
    /// Inserts many rows, 500 with every statement. It takes [`Record`]s, or a type of your own
    /// that has a `From` for them.
    ///
    /// ```no_run
    /// use rustpackx_migration::{Db, Result, record};
    ///
    /// # async fn example(db: &Db) -> Result<()> {
    /// let users = [
    ///     record! { "name" => "Ann", "email" => "ann@example.com" },
    ///     record! { "name" => "Ben", "email" => "ben@example.com" },
    /// ];
    /// db.create_many("users", users).await
    /// # }
    /// ```
    ///
    /// All records need the same columns, which is checked before anything is inserted. It is an
    /// error when there are no records.
    ///
    /// The statements do not run in one transaction. When one fails, the rows before it stay.
    pub async fn create_many<R: Into<Record>>(
        &self,
        table: &str,
        records: impl IntoIterator<Item = R>,
    ) -> Result<()> {
        self.create_many_in_chunks(table, records, DEFAULT_CHUNK_SIZE)
            .await
    }

    /// Like [`create_many`](Self::create_many), with this many rows in every statement, or 500
    /// when it is 0. There are less when the database does not allow that many values.
    pub async fn create_many_in_chunks<R: Into<Record>>(
        &self,
        table: &str,
        records: impl IntoIterator<Item = R>,
        chunk_size: usize,
    ) -> Result<()> {
        let records: Vec<Record> = records.into_iter().map(Into::into).collect();
        let columns = check(&records)?;
        let mut connection = self.acquire().await?;
        let mut insert = Insert::new(connection.get(), self, table, &columns).await?;

        let chunk_size = match chunk_size {
            0 => DEFAULT_CHUNK_SIZE,
            size => size,
        };
        let mut start = 0;
        for chunk in records.chunks(chunk_size.min(insert.max_rows)) {
            let end = start + chunk.len();
            let inserted = insert.run(chunk).await;
            inserted.map_err(|source| Error::CreateMany { start, end, source })?;
            start = end;
        }
        Ok(())
    }
}

/// Returns the columns, which all records have to have.
fn check(records: &[Record]) -> Result<Vec<String>> {
    let Some(first) = records.first() else {
        return Err(Error::InvalidRecords("no records to insert".to_owned()));
    };
    let columns: BTreeSet<_> = first.0.keys().collect();
    if columns.is_empty() {
        return Err(Error::InvalidRecords("record 0 has no columns".to_owned()));
    }
    for (index, record) in records.iter().enumerate() {
        let own: BTreeSet<_> = record.0.keys().collect();
        if own == columns {
            continue;
        }
        let mut differences = Vec::new();
        for (kind, names) in [("missing", &columns - &own), ("extra", &own - &columns)] {
            if !names.is_empty() {
                let names: Vec<_> = names.into_iter().map(String::as_str).collect();
                differences.push(format!("{kind}: [{}]", names.join(", ")));
            }
        }
        return Err(Error::InvalidRecords(format!(
            "record {index} has mismatched keys; {}",
            differences.join("; ")
        )));
    }
    Ok(first.0.keys().cloned().collect())
}

/// Makes a query of the statement and the values of the records. It is a macro, because the
/// queries of MySQL and SQLite are different types.
#[cfg(any(feature = "mysql", feature = "sqlite"))]
macro_rules! bind_values {
    ($sql:expr, $records:expr, $unsigned:expr) => {{
        let mut sql = query(AssertSqlSafe($sql)).persistent(false);
        for value in $records.iter().flat_map(|record| record.0.values()) {
            sql = match &value.0 {
                Data::Null => sql.bind(None::<&str>),
                Data::Bool(value) => sql.bind(value),
                Data::Integer(value) => sql.bind(value),
                Data::Unsigned(value) => sql.bind(($unsigned)(*value)?),
                Data::Float(value) => sql.bind(value),
                Data::Text(value) => sql.bind(value),
                Data::Bytes(value) => sql.bind(value),
                #[cfg(feature = "time")]
                Data::Date(value) => sql.bind(format_date(*value)),
                #[cfg(feature = "time")]
                Data::Timestamp(value) => sql.bind(format_utc(*value)),
            };
        }
        sql
    }};
}

struct Insert<'c> {
    connection: Connection<'c>,
    /// The statement, on MySQL and SQLite without the rows.
    sql: String,
    /// How many rows fit in one statement.
    max_rows: usize,
}

impl<'c> Insert<'c> {
    async fn new(
        mut connection: Connection<'c>,
        db: &Db,
        table: &str,
        columns: &[String],
    ) -> Result<Self> {
        let grammar = db.grammar();
        let (rows, max_rows) = match &mut connection {
            #[cfg(feature = "postgres")]
            Connection::Postgres(connection) => {
                let rows = postgres::select(connection, grammar, table, columns).await?;
                (rows, usize::MAX) // All rows are one parameter.
            }
            #[cfg(feature = "mysql")]
            Connection::MySql(_) => ("VALUES ".to_owned(), 65_535 / columns.len()),
            #[cfg(feature = "sqlite")]
            Connection::Sqlite(_) => ("VALUES ".to_owned(), 32_766 / columns.len()),
        };
        let (table, names) = (grammar.quote(table), grammar.quote_list(columns));
        Ok(Self {
            connection,
            sql: format!("INSERT INTO {table} ({names}) {rows}"),
            max_rows: max_rows.max(1),
        })
    }

    async fn run(&mut self, records: &[Record]) -> sqlx::Result<()> {
        match &mut self.connection {
            #[cfg(feature = "postgres")]
            Connection::Postgres(connection) => {
                let sql = query(AssertSqlSafe(self.sql.as_str())).persistent(false);
                let sql = sql.bind(postgres::to_json(records));
                sql.execute(&mut **connection).await?;
            }
            #[cfg(feature = "mysql")]
            Connection::MySql(connection) => {
                let sql = with_placeholders(&self.sql, records);
                let sql = bind_values!(sql, records, Ok::<u64, sqlx::Error>);
                sql.execute(&mut **connection).await?;
            }
            #[cfg(feature = "sqlite")]
            Connection::Sqlite(connection) => {
                let sql = with_placeholders(&self.sql, records);
                // SQLite has no larger numbers than an `i64`.
                let sql = bind_values!(sql, records, |number: u64| {
                    i64::try_from(number).map_err(|error| sqlx::Error::Encode(Box::new(error)))
                });
                sql.execute(&mut **connection).await?;
            }
        }
        Ok(())
    }
}

/// Adds `(?, ?), (?, ?)` to a statement.
#[cfg(any(feature = "mysql", feature = "sqlite"))]
fn with_placeholders(sql: &str, records: &[Record]) -> String {
    let rows = records
        .iter()
        .map(|record| format!("({})", vec!["?"; record.0.len()].join(", ")));
    format!("{sql}{}", rows.collect::<Vec<_>>().join(", "))
}
