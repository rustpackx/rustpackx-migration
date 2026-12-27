use std::collections::BTreeMap;

/// One row for [`Db::create_many`](crate::Db::create_many): the names of columns with their
/// values. The macro [`record!`](crate::record!) makes it.
///
/// With a `From` for your own type, `create_many` takes that type too:
///
/// ```
/// use rustpackx_migration::seeder::Record;
/// use rustpackx_migration::{Db, Result, record};
///
/// struct User {
///     name: String,
///     age: i64,
/// }
///
/// impl From<User> for Record {
///     fn from(user: User) -> Self {
///         record! { "name" => user.name, "age" => user.age }
///     }
/// }
///
/// async fn add(db: &Db, users: Vec<User>) -> Result<()> {
///     db.create_many("users", users).await
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Record(pub(super) BTreeMap<String, Value>);

impl Record {
    /// Without any column.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the value of a column.
    #[must_use]
    pub fn with(mut self, column: impl Into<String>, value: impl Into<Value>) -> Self {
        self.0.insert(column.into(), value.into());
        self
    }
}

/// Makes a [`Record`](crate::seeder::Record) of columns and their values. A value can be of any
/// type that has a `From` for [`Value`](crate::seeder::Value).
///
/// ```
/// use rustpackx_migration::record;
///
/// let nickname: Option<&str> = None;
/// let user = record! {
///     "name" => "Ann",
///     "age" => 31,
///     "active" => true,
///     "nickname" => nickname, // NULL
/// };
/// ```
#[macro_export]
macro_rules! record {
    ($($column:expr => $value:expr),* $(,)?) => {
        $crate::seeder::Record::new()$(.with($column, $value))*
    };
}

/// The value of a column in a [`Record`]. Text works for every type of column, such as `JSON`,
/// `UUID`, `DECIMAL` or a date, when it is written like the database wants it.
///
/// Your own type can be a value too:
///
/// ```
/// use rustpackx_migration::seeder::Value;
///
/// enum Status {
///     Draft,
///     Published,
/// }
///
/// impl From<Status> for Value {
///     fn from(status: Status) -> Self {
///         match status {
///             Status::Draft => "draft".into(),
///             Status::Published => "published".into(),
///         }
///     }
/// }
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Value(pub(super) Data);

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Data {
    Null,
    Bool(bool),
    Integer(i64),
    /// Only a number that is too large for `Integer`.
    Unsigned(u64),
    Float(f64),
    Text(String),
    Bytes(Vec<u8>),
    #[cfg(feature = "time")]
    Date(time::Date),
    #[cfg(feature = "time")]
    Timestamp(time::OffsetDateTime),
}

macro_rules! from_types {
    ($($(#[$attribute:meta])* $type:ty: $value:ident => $data:expr;)*) => {
        $($(#[$attribute])*
        impl From<$type> for Value {
            fn from($value: $type) -> Self {
                Self($data)
            }
        })*
    };
}

from_types! {
    bool: value => Data::Bool(value);
    i8: value => Data::Integer(value.into());
    i16: value => Data::Integer(value.into());
    i32: value => Data::Integer(value.into());
    i64: value => Data::Integer(value);
    isize: value => Data::Integer(value as i64);
    u8: value => Data::Integer(value.into());
    u16: value => Data::Integer(value.into());
    u32: value => Data::Integer(value.into());
    u64: value => i64::try_from(value).map_or(Data::Unsigned(value), Data::Integer);
    usize: value => Self::from(value as u64).0;
    f32: value => Data::Float(value.into());
    f64: value => Data::Float(value);
    &str: value => Data::Text(value.to_owned());
    String: value => Data::Text(value);
    &[u8]: value => Data::Bytes(value.to_owned());
    Vec<u8>: value => Data::Bytes(value);
    #[cfg(feature = "time")]
    time::Date: value => Data::Date(value);
    /// MySQL and SQLite get the time in UTC. PostgreSQL gets it with its offset, which a column
    /// without a time zone ignores.
    #[cfg(feature = "time")]
    time::OffsetDateTime: value => Data::Timestamp(value);
}

/// `None` is `NULL`.
impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self(Data::Null), Into::into)
    }
}
