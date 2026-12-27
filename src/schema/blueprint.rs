use super::{ColumnDefinition, ForeignKeyDefinition, IndexDefinition};
use super::{column::ColumnType, index::IndexType};

/// A change to a table that exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Command {
    DropColumn(String),
    RenameColumn { from: String, to: String },
    DropIndex(String),
    DropForeign(String),
}

/// The columns, indexes and foreign keys of a table. [`Schema::create`](super::Schema::create)
/// and [`Schema::alter`](super::Schema::alter) give one to your function.
///
/// The methods that change an existing table, such as [`drop_column`](Self::drop_column), only
/// have an effect in `alter`.
#[derive(Debug)]
pub struct Blueprint {
    table: String,
    columns: Vec<ColumnEntry>,
    indexes: Vec<IndexDefinition>,
    foreign_keys: Vec<ForeignKeyDefinition>,
    commands: Vec<Command>,
}

#[derive(Debug)]
struct ColumnEntry {
    definition: ColumnDefinition,
    /// The number of commands that were given before this column.
    commands_before: usize,
}

impl Blueprint {
    pub(crate) fn new(table: &str) -> Self {
        Self {
            table: table.to_owned(),
            columns: Vec::new(),
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
            commands: Vec::new(),
        }
    }

    pub(crate) fn table(&self) -> &str {
        &self.table
    }

    pub(crate) fn columns(&self) -> impl Iterator<Item = &ColumnDefinition> {
        self.columns.iter().map(|column| &column.definition)
    }

    /// The columns to add before the commands, and those to add after them. A column comes after
    /// when it takes the name of a column that was dropped or renamed earlier:
    ///
    /// ```text
    /// bp.rename_column("name", "full_name");
    /// bp.text("name");
    /// ```
    pub(crate) fn alter_columns(&self) -> (Vec<&ColumnDefinition>, Vec<&ColumnDefinition>) {
        let mut before = Vec::new();
        let mut after = Vec::new();
        for ColumnEntry {
            definition,
            commands_before,
        } in &self.columns
        {
            let name_was_taken = self.commands[..*commands_before].iter().any(|command| {
                matches!(command, Command::DropColumn(name) | Command::RenameColumn { from: name, .. }
                    if *name == definition.name)
            });
            if name_was_taken {
                &mut after
            } else {
                &mut before
            }
            .push(definition);
        }
        (before, after)
    }

    pub(crate) fn indexes(&self) -> &[IndexDefinition] {
        &self.indexes
    }

    pub(crate) fn foreign_keys(&self) -> &[ForeignKeyDefinition] {
        &self.foreign_keys
    }

    pub(crate) fn commands(&self) -> &[Command] {
        &self.commands
    }

    fn add_column(
        &mut self,
        name: impl Into<String>,
        column_type: ColumnType,
    ) -> &mut ColumnDefinition {
        let column = ColumnEntry {
            definition: ColumnDefinition::new(name, column_type),
            commands_before: self.commands.len(),
        };
        &mut push(&mut self.columns, column).definition
    }

    /// `id`: a big integer that counts up, and the primary key.
    pub fn id(&mut self) -> &mut ColumnDefinition {
        self.big_integer("id").primary().auto_increment().unsigned()
    }

    /// A text of at most `length` characters. A length of 0 means 255. SQLite has no limit.
    pub fn string(&mut self, name: impl Into<String>, length: u32) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::String { length })
    }

    /// A text of exactly `length` characters. A length of 0 means 255. SQLite has no limit.
    pub fn char(&mut self, name: impl Into<String>, length: u32) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::Char { length })
    }

    /// A text without a length. On MySQL it holds 64 KB.
    pub fn text(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::Text)
    }

    /// Like [`text`](Self::text), but on MySQL it holds 16 MB.
    pub fn medium_text(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::MediumText)
    }

    /// Like [`text`](Self::text), but on MySQL it holds 4 GB.
    pub fn long_text(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::LongText)
    }

    /// An integer of 1 byte. On PostgreSQL it has 2.
    pub fn tiny_int(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::TinyInt)
    }

    /// An integer of 2 bytes.
    pub fn small_int(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::SmallInt)
    }

    /// An integer of 4 bytes.
    pub fn integer(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::Integer)
    }

    /// An integer of 8 bytes. A column that references an [`id`](Self::id) has to be this,
    /// with [`unsigned`](ColumnDefinition::unsigned).
    pub fn big_integer(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::BigInteger)
    }

    /// An exact number with `precision` digits, of which `scale` are behind the point. A
    /// precision of 0 means 10. On SQLite it is a floating-point number.
    pub fn decimal(
        &mut self,
        name: impl Into<String>,
        precision: u32,
        scale: u32,
    ) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::Decimal { precision, scale })
    }

    /// A floating-point number of 8 bytes.
    pub fn float(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::Float)
    }

    /// `TRUE` or `FALSE`. On MySQL and SQLite it is 1 or 0.
    pub fn boolean(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::Boolean)
    }

    /// A date without a time.
    pub fn date(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::Date)
    }

    /// A date and time: `TIMESTAMPTZ` on PostgreSQL, `TIMESTAMP` on MySQL, and text on SQLite.
    pub fn timestamp(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::Timestamp)
    }

    /// A UUID. On MySQL it is a `CHAR(36)`, and on SQLite text.
    pub fn uuid(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::Uuid)
    }

    /// JSON: `JSONB` on PostgreSQL, and text on SQLite.
    pub fn json(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::Json)
    }

    /// Bytes. On MySQL it holds 64 KB.
    pub fn binary(&mut self, name: impl Into<String>) -> &mut ColumnDefinition {
        self.add_column(name, ColumnType::Binary)
    }

    /// One of the `allowed` texts. The name ends with `_` because `enum` is a word of Rust.
    ///
    /// ```
    /// # use rustpackx_migration::schema::Blueprint;
    /// # fn define(bp: &mut Blueprint) {
    /// bp.enum_("status", ["draft", "published"]).default("draft");
    /// # }
    /// ```
    pub fn enum_(
        &mut self,
        name: impl Into<String>,
        allowed: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut ColumnDefinition {
        let allowed = allowed.into_iter().map(Into::into).collect();
        self.add_column(name, ColumnType::Enum { allowed })
    }

    /// `created_at` and `updated_at`, which can be `NULL`.
    pub fn timestamps(&mut self) {
        self.timestamp("created_at").nullable();
        self.timestamp("updated_at").nullable();
    }

    /// `deleted_at`, which can be `NULL`.
    pub fn soft_deletes(&mut self) {
        self.timestamp("deleted_at").nullable();
    }

    /// An index on one or more columns, with the name `idx_{table}_{columns}`.
    ///
    /// ```
    /// # use rustpackx_migration::schema::Blueprint;
    /// # fn define(bp: &mut Blueprint) {
    /// bp.index(["email"]);
    /// bp.index(["last_name", "first_name"]).named("idx_full_name");
    /// # }
    /// ```
    pub fn index(
        &mut self,
        columns: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut IndexDefinition {
        self.add_index("idx", IndexType::Regular, columns)
    }

    /// Refuses a combination of values that another row has already. Its name is
    /// `uniq_{table}_{columns}`.
    pub fn unique_index(
        &mut self,
        columns: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut IndexDefinition {
        self.add_index("uniq", IndexType::Unique, columns)
    }

    /// An index to search for words, with the name `ft_{table}_{columns}`. On PostgreSQL it is
    /// for English. SQLite does not have it.
    pub fn fulltext_index(
        &mut self,
        columns: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut IndexDefinition {
        self.add_index("ft", IndexType::Fulltext, columns)
    }

    /// An index for places and shapes, with the name `sp_{table}_{columns}`. There is no column
    /// type for these, so make the column with [`Schema::raw_exec`](super::Schema::raw_exec).
    /// SQLite does not have it.
    pub fn spatial_index(
        &mut self,
        columns: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut IndexDefinition {
        self.add_index("sp", IndexType::Spatial, columns)
    }

    fn add_index(
        &mut self,
        prefix: &str,
        index_type: IndexType,
        columns: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut IndexDefinition {
        let columns: Vec<String> = columns.into_iter().map(Into::into).collect();
        let mut name = format!("{prefix}_{}", self.table);
        for column in &columns {
            name.push('_');
            name.push_str(column);
        }
        push(
            &mut self.indexes,
            IndexDefinition {
                name,
                columns,
                index_type,
            },
        )
    }

    /// Only allows values that exist in a column of another table. Its name is
    /// `fk_{table}_{column}`.
    ///
    /// ```
    /// # use rustpackx_migration::schema::Blueprint;
    /// # fn define(bp: &mut Blueprint) {
    /// bp.big_integer("user_id").unsigned();
    /// bp.foreign("user_id").references("id").on("users").on_delete_action("CASCADE");
    /// # }
    /// ```
    pub fn foreign(&mut self, column: impl Into<String>) -> &mut ForeignKeyDefinition {
        push(
            &mut self.foreign_keys,
            ForeignKeyDefinition::new(&self.table, column),
        )
    }

    /// Removes a column.
    pub fn drop_column(&mut self, name: impl Into<String>) {
        self.commands.push(Command::DropColumn(name.into()));
    }

    /// Changes the name of a column.
    pub fn rename_column(&mut self, from: impl Into<String>, to: impl Into<String>) {
        self.commands.push(Command::RenameColumn {
            from: from.into(),
            to: to.into(),
        });
    }

    /// Removes an index by its name, such as `idx_users_email`.
    pub fn drop_index(&mut self, name: impl Into<String>) {
        self.commands.push(Command::DropIndex(name.into()));
    }

    /// Removes a foreign key by its name, such as `fk_posts_user_id`. SQLite cannot do this.
    pub fn drop_foreign(&mut self, name: impl Into<String>) {
        self.commands.push(Command::DropForeign(name.into()));
    }
}

/// Adds an item, and returns it so that the caller can change it.
fn push<T>(items: &mut Vec<T>, item: T) -> &mut T {
    let index = items.len();
    items.push(item);
    &mut items[index]
}
