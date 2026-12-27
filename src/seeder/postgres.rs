//! `create_many` on PostgreSQL sends all rows as one parameter with JSON. A normal parameter has a
//! type, and PostgreSQL does not take a text for a `uuid`, `timestamptz` or `jsonb`. In JSON
//! everything can be text, and PostgreSQL turns it into the type of the column.

use std::fmt::Write;

use sqlx::{PgConnection, query_as};

use super::Record;
use super::record::Data;
use crate::schema::grammar::Grammar;

/// Where the rows of `INSERT INTO` come from.
pub(super) async fn select(
    connection: &mut PgConnection,
    grammar: &dyn Grammar,
    table: &str,
    columns: &[String],
) -> sqlx::Result<String> {
    // The type of a row has the name of the table. It needs the schema too, because without it
    // the type of a table `path` is the one that PostgreSQL has itself.
    let found: Option<(String, Vec<String>)> = query_as(
        "SELECT n.nspname::text, ARRAY( \
             SELECT a.attname::text FROM pg_attribute a \
             WHERE a.attrelid = c.oid AND a.atttypid IN ('json'::regtype, 'jsonb'::regtype) \
         ) \
         FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE c.oid = to_regclass($1)",
    )
    .persistent(false)
    .bind(grammar.quote(table))
    .fetch_optional(connection)
    .await?;
    let (row_type, json_columns) = match found {
        Some((schema, json_columns)) => {
            let row_type = format!("{}.{}", grammar.quote(&schema), grammar.quote(table));
            (row_type, json_columns)
        }
        // The statement will say that the table does not exist.
        None => (grammar.quote(table), Vec::new()),
    };

    let values: Vec<_> = columns
        .iter()
        .map(|column| {
            let name = grammar.quote(column);
            if json_columns.contains(column) {
                // The text `{"a": 1}` has to become an object, and not a text in JSON.
                format!("({name} #>> '{{}}')::json")
            } else {
                name
            }
        })
        .collect();
    Ok(format!(
        "SELECT {} FROM json_populate_recordset(NULL::{row_type}, $1::json)",
        values.join(", ")
    ))
}

/// A list with an object for every record.
pub(super) fn to_json(records: &[Record]) -> String {
    let mut json = String::from("[");
    for (index, record) in records.iter().enumerate() {
        json.push_str(if index == 0 { "{" } else { ",{" });
        for (index, (column, value)) in record.0.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            push_text(&mut json, column);
            json.push(':');
            push_value(&mut json, &value.0);
        }
        json.push('}');
    }
    json.push(']');
    json
}

fn push_value(json: &mut String, value: &Data) {
    match value {
        Data::Null => json.push_str("null"),
        Data::Bool(value) => json.push_str(if *value { "true" } else { "false" }),
        Data::Integer(value) => json.push_str(&value.to_string()),
        Data::Unsigned(value) => json.push_str(&value.to_string()),
        Data::Float(value) if value.is_finite() => json.push_str(&value.to_string()),
        // JSON has no NaN and no infinity, but PostgreSQL reads them from a text.
        Data::Float(value) => push_text(json, &value.to_string()),
        Data::Text(value) => push_text(json, value),
        Data::Bytes(value) => {
            let hex = value.iter().fold(String::from(r"\x"), |mut hex, byte| {
                let _ = write!(hex, "{byte:02x}"); // A String never fails.
                hex
            });
            push_text(json, &hex);
        }
        #[cfg(feature = "time")]
        Data::Date(value) => push_text(json, &crate::schema::grammar::format_date(*value)),
        #[cfg(feature = "time")]
        Data::Timestamp(value) => {
            let grammar = crate::schema::grammar::PostgresGrammar;
            push_text(json, &grammar.format_timestamp(*value));
        }
    }
}

fn push_text(json: &mut String, text: &str) {
    json.push('"');
    for character in text.chars() {
        match character {
            '"' | '\\' => json.extend(['\\', character]),
            '\0'..='\x1f' => {
                let _ = write!(json, "\\u{:04x}", u32::from(character));
            }
            _ => json.push(character),
        }
    }
    json.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record;

    #[test]
    fn writes_json() {
        let nothing: Option<i32> = None;
        let records = [
            record! { "b" => "a \"quote\", a \\ and\na line\u{1}", "a" => 1 },
            record! { "b" => nothing, "a" => u64::MAX },
            record! { "b" => true, "a" => 0.5 },
            record! { "b" => vec![0_u8, 255], "a" => f64::NAN },
        ];
        let expected = r#"[{"a":1,"b":"a \"quote\", a \\ and\u000aa line\u0001"},"#.to_owned()
            + r#"{"a":18446744073709551615,"b":null},{"a":0.5,"b":true},"#
            + r#"{"a":"NaN","b":"\\x00ff"}]"#;
        assert_eq!(to_json(&records), expected);
        assert!(serde_json::from_str::<serde_json::Value>(&expected).is_ok());
    }
}
