//! The table that remembers which migrations ran. The Go version uses the same one.

use super::registry::compare;
use crate::connection::{Connection, Record};
use crate::{Db, Error, Result};

/// The name of the table can have a schema: `app.migrations`. That is a database on MySQL, and an
/// attached file on SQLite.
#[derive(Clone, Copy)]
pub(super) struct Tracker<'a> {
    pub(super) db: &'a Db,
    pub(super) table: &'a str,
}

impl Tracker<'_> {
    pub(super) fn create_sql(self) -> String {
        self.db.grammar().compile_tracking_table(self.table)
    }

    /// Creates the table if it does not exist.
    pub(super) async fn create(self) -> Result<()> {
        let created = async {
            self.db
                .acquire()
                .await?
                .get()
                .execute(&self.create_sql())
                .await
        };
        self.explain(created.await, || {
            format!("ensure tracking table {:?}", self.table)
        })
    }

    pub(super) async fn exists(self) -> Result<bool> {
        let grammar = self.db.grammar();
        let sql = match split_qualified(self.table) {
            (None, table) => grammar.compile_has_table(table),
            (Some(schema), table) => grammar.compile_has_table_in(schema, table),
        };
        let count = async { self.db.acquire().await?.get().number(&sql).await };
        let count = self.explain(count.await, || {
            format!("check tracking table {:?}", self.table)
        })?;
        Ok(count > 0)
    }

    /// Whether the table is in a schema of its own, which `fresh` does not clear.
    pub(super) fn is_qualified(self) -> bool {
        split_qualified(self.table).0.is_some()
    }

    pub(super) fn drop_sql(self) -> String {
        format!("DROP TABLE IF EXISTS {}", self.quoted())
    }

    pub(super) async fn drop(self) -> Result<()> {
        let dropped = async {
            self.db
                .acquire()
                .await?
                .get()
                .execute(&self.drop_sql())
                .await
        };
        self.explain(dropped.await, || {
            format!("drop tracking table {:?}", self.table)
        })
    }

    /// All migrations that ran, in the order in which `up` runs them. The database does not sort
    /// them, because the order depends on its collation.
    pub(super) async fn applied(self) -> Result<Vec<Record>> {
        let sql = format!("SELECT migration, batch, created_at FROM {}", self.quoted());
        let records = async { self.db.acquire().await?.get().records(&sql).await };
        let mut records = self.explain(records.await, || "get applied migrations".to_owned())?;
        records.sort_by(|a, b| compare(&a.name, &b.name));
        Ok(records)
    }

    /// Writes that a migration ran, on the connection of the migration, so that both are saved
    /// together.
    pub(super) async fn record(
        self,
        mut connection: Connection<'_>,
        name: &str,
        batch: i64,
    ) -> Result<()> {
        let grammar = self.db.grammar();
        let sql = format!(
            "INSERT INTO {} (migration, batch) VALUES ({}, {})",
            self.quoted(),
            grammar.placeholder(1),
            grammar.placeholder(2)
        );
        let recorded = connection.execute_with(&sql, name, Some(batch)).await;
        self.explain(recorded, || format!("record migration {name:?}"))
    }

    /// Forgets a migration that was rolled back, on the connection of the migration.
    pub(super) async fn remove(self, mut connection: Connection<'_>, name: &str) -> Result<()> {
        let sql = format!(
            "DELETE FROM {} WHERE migration = {}",
            self.quoted(),
            self.db.grammar().placeholder(1)
        );
        let removed = connection.execute_with(&sql, name, None).await;
        self.explain(removed, || format!("remove migration {name:?}"))
    }

    fn quoted(self) -> String {
        self.db.grammar().quote_qualified(self.table)
    }

    fn explain<T>(self, result: sqlx::Result<T>, action: impl FnOnce() -> String) -> Result<T> {
        result.map_err(|source| Error::TrackingTable {
            action: action(),
            source,
        })
    }
}

/// The schema and the table of a name like `app.migrations`, with the same rules as
/// `Grammar::quote_qualified`: empty parts do not count.
fn split_qualified(name: &str) -> (Option<&str>, &str) {
    let mut parts = name.rsplit('.').filter(|part| !part.is_empty());
    match parts.next() {
        None => (None, name),
        Some(table) => (parts.next(), table),
    }
}

#[cfg(test)]
mod tests {
    use super::split_qualified;

    /// `TestSplitQualified` of Go.
    #[test]
    fn splits_a_name_into_schema_and_table() {
        for (name, schema, table) in [
            ("migrations", None, "migrations"),
            ("app.migrations", Some("app"), "migrations"),
            ("db.app.migrations", Some("app"), "migrations"),
            (".migrations", None, "migrations"),
            ("app.migrations.", Some("app"), "migrations"),
            ("app..migrations", Some("app"), "migrations"),
            ("..", None, ".."),
            ("", None, ""),
        ] {
            assert_eq!(split_qualified(name), (schema, table), "{name:?}");
        }
    }
}
