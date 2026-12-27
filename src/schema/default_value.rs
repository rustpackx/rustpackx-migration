/// The default value of a column. [`ColumnDefinition::default`] makes it from the values that
/// have a `From` below. Your own type can have one too:
///
/// ```
/// use rustpackx_migration::schema::DefaultValue;
///
/// enum Status {
///     Draft,
///     Published,
/// }
///
/// impl From<Status> for DefaultValue {
///     fn from(status: Status) -> Self {
///         match status {
///             Status::Draft => "draft".into(),
///             Status::Published => "published".into(),
///         }
///     }
/// }
/// ```
///
/// [`ColumnDefinition::default`]: super::ColumnDefinition::default
#[derive(Debug, Clone, PartialEq)]
pub struct DefaultValue(pub(crate) Literal);

/// How a default value is written in SQL.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Literal {
    Null,
    /// A number or a boolean, which all databases write the same.
    Plain(String),
    /// A text that still has to be quoted.
    Text(String),
    /// An expression that is used as it is.
    Raw(String),
    #[cfg(feature = "time")]
    Date(time::Date),
    #[cfg(feature = "time")]
    Timestamp(time::OffsetDateTime),
}

impl DefaultValue {
    pub(super) fn raw(expression: String) -> Self {
        Self(Literal::Raw(expression))
    }
}

impl From<&str> for DefaultValue {
    fn from(value: &str) -> Self {
        Self(Literal::Text(value.to_owned()))
    }
}

impl From<String> for DefaultValue {
    fn from(value: String) -> Self {
        Self(Literal::Text(value))
    }
}

impl From<bool> for DefaultValue {
    fn from(value: bool) -> Self {
        Self(Literal::Plain(
            if value { "TRUE" } else { "FALSE" }.to_owned(),
        ))
    }
}

macro_rules! from_integers {
    ($($integer:ty),*) => {
        $(impl From<$integer> for DefaultValue {
            fn from(value: $integer) -> Self {
                Self(Literal::Plain(value.to_string()))
            }
        })*
    };
}

from_integers!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

impl From<f32> for DefaultValue {
    fn from(value: f32) -> Self {
        Self(Literal::Plain(shorter(
            value.to_string(),
            format!("{value:e}"),
        )))
    }
}

impl From<f64> for DefaultValue {
    fn from(value: f64) -> Self {
        Self(Literal::Plain(shorter(
            value.to_string(),
            format!("{value:e}"),
        )))
    }
}

/// `None` is `NULL`.
impl<T: Into<DefaultValue>> From<Option<T>> for DefaultValue {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self(Literal::Null), Into::into)
    }
}

#[cfg(feature = "time")]
impl From<time::Date> for DefaultValue {
    fn from(value: time::Date) -> Self {
        Self(Literal::Date(value))
    }
}

/// On a date column, only the date is used, in the time zone of the value.
#[cfg(feature = "time")]
impl From<time::OffsetDateTime> for DefaultValue {
    fn from(value: time::OffsetDateTime) -> Self {
        Self(Literal::Timestamp(value))
    }
}

/// Picks one of the two ways to write a number, `plain` like `0.5` or `scientific` like `5e-1`,
/// at the same limits as Go's `strconv.FormatFloat(value, 'g', -1, bits)`.
fn shorter(plain: String, scientific: String) -> String {
    let Some((digits, exponent)) = scientific.split_once('e') else {
        return plain; // Infinity and NaN have no exponent.
    };
    match exponent.parse::<i32>() {
        Ok(exponent) if !(-4..6).contains(&exponent) => {
            let sign = if exponent < 0 { '-' } else { '+' };
            format!("{digits}e{sign}{:02}", exponent.abs())
        }
        _ => plain,
    }
}
