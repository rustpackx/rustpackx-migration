/// A foreign key of a [`Blueprint`](super::Blueprint). It needs
/// [`references`](Self::references) and [`on`](Self::on).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignKeyDefinition {
    pub(crate) name: String,
    pub(crate) column: String,
    pub(crate) referenced_table: String,
    pub(crate) referenced_column: String,
    pub(crate) on_delete: String,
    pub(crate) on_update: String,
}

impl ForeignKeyDefinition {
    pub(super) fn new(table: &str, column: impl Into<String>) -> Self {
        let column = column.into();
        Self {
            name: format!("fk_{table}_{column}"),
            column,
            referenced_table: String::new(),
            referenced_column: String::new(),
            on_delete: String::new(),
            on_update: String::new(),
        }
    }

    /// The column in the other table.
    pub fn references(&mut self, column: impl Into<String>) -> &mut Self {
        self.referenced_column = column.into();
        self
    }

    /// The other table.
    pub fn on(&mut self, table: impl Into<String>) -> &mut Self {
        self.referenced_table = table.into();
        self
    }

    /// What happens to this row when the other one is deleted, such as `CASCADE`,
    /// `SET NULL` or `RESTRICT`. It is not quoted or checked.
    pub fn on_delete_action(&mut self, action: impl Into<String>) -> &mut Self {
        self.on_delete = action.into();
        self
    }

    /// What happens to this row when the column of the other one changes. It takes the same
    /// values as [`on_delete_action`](Self::on_delete_action).
    pub fn on_update_action(&mut self, action: impl Into<String>) -> &mut Self {
        self.on_update = action.into();
        self
    }
}
