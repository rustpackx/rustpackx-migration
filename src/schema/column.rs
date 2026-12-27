use super::DefaultValue;

/// The type of a column, and what belongs to that type only.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ColumnType {
    String { length: u32 },
    Char { length: u32 },
    Text,
    MediumText,
    LongText,
    TinyInt,
    SmallInt,
    Integer,
    BigInteger,
    Decimal { precision: u32, scale: u32 },
    Float,
    Boolean,
    Date,
    Timestamp,
    Uuid,
    Json,
    Binary,
    Enum { allowed: Vec<String> },
}

impl ColumnType {
    /// Whether this is one of the types that can count up by itself.
    pub(crate) fn is_integer(&self) -> bool {
        matches!(
            self,
            Self::TinyInt | Self::SmallInt | Self::Integer | Self::BigInteger
        )
    }
}

/// A column of a [`Blueprint`](super::Blueprint). Its methods change the column, and can be
/// written one after the other.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnDefinition {
    pub(crate) name: String,
    pub(crate) column_type: ColumnType,
    pub(crate) is_nullable: bool,
    pub(crate) default: Option<DefaultValue>,
    pub(crate) is_primary: bool,
    pub(crate) is_unique: bool,
    pub(crate) is_unsigned: bool,
    pub(crate) is_auto_increment: bool,
}

impl ColumnDefinition {
    pub(super) fn new(name: impl Into<String>, column_type: ColumnType) -> Self {
        Self {
            name: name.into(),
            column_type,
            is_nullable: false,
            default: None,
            is_primary: false,
            is_unique: false,
            is_unsigned: false,
            is_auto_increment: false,
        }
    }

    /// Allows `NULL`. Without this, a column is `NOT NULL`.
    pub fn nullable(&mut self) -> &mut Self {
        self.is_nullable = true;
        self
    }

    /// The value of rows that do not give one: a text, a number, a `bool`, or an `Option` of
    /// these, where `None` is `NULL`. With the feature `time` also a `time::Date` or a
    /// `time::OffsetDateTime`.
    ///
    /// ```
    /// # use rustpackx_migration::schema::Blueprint;
    /// # fn define(bp: &mut Blueprint) {
    /// bp.string("status", 20).default("draft");
    /// bp.integer("score").default(0);
    /// bp.boolean("active").default(true);
    /// # }
    /// ```
    pub fn default(&mut self, value: impl Into<DefaultValue>) -> &mut Self {
        self.default = Some(value.into());
        self
    }

    /// Like [`default`](Self::default), but with an SQL expression, which is not quoted or
    /// checked. An empty expression changes nothing.
    ///
    /// ```
    /// # use rustpackx_migration::schema::Blueprint;
    /// # fn define(bp: &mut Blueprint) {
    /// bp.timestamp("published_at").default_raw("CURRENT_TIMESTAMP");
    /// # }
    /// ```
    pub fn default_raw(&mut self, expression: impl Into<String>) -> &mut Self {
        let expression = expression.into();
        if !expression.is_empty() {
            self.default = Some(DefaultValue::raw(expression));
        }
        self
    }

    /// Makes the column the primary key. On several columns, they form it together.
    pub fn primary(&mut self) -> &mut Self {
        self.is_primary = true;
        self
    }

    /// Refuses a value that another row has already.
    pub fn unique(&mut self) -> &mut Self {
        self.is_unique = true;
        self
    }

    /// Allows no negative numbers, and twice as large ones. Only MySQL has this; the other
    /// databases ignore it.
    pub fn unsigned(&mut self) -> &mut Self {
        self.is_unsigned = true;
        self
    }

    /// Gives every new row the next number. MySQL and SQLite need
    /// [`primary`](Self::primary) as well. Columns that hold no integer ignore it.
    pub fn auto_increment(&mut self) -> &mut Self {
        self.is_auto_increment = true;
        self
    }
}
