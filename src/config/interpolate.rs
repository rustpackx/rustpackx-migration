//! Replaces `${NAME}` in the text of a JSON file with the variable of the environment.

use std::borrow::Cow;

use crate::{Error, Result};

/// `${NAME}`, or `$${NAME}`, which stands for the text `${NAME}` itself.
pub(super) struct Placeholder<'a> {
    pub(super) text: &'a str,
    name: &'a str,
    pub(super) escaped: bool,
    /// Whether it is in a string of JSON. The other place is a value: `"port": ${DB_PORT}`.
    pub(super) in_string: bool,
}

impl<'a> Placeholder<'a> {
    /// The one that `text` starts with.
    fn at_start(text: &'a str, in_string: bool) -> Option<Self> {
        let escaped = text.starts_with("$$");
        let before = if escaped { "$${" } else { "${" };
        let (name, _) = text.strip_prefix(before)?.split_once('}')?;
        let valid = !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        valid.then(|| Self {
            text: &text[..before.len() + name.len() + 1],
            name,
            escaped,
            in_string,
        })
    }
}

/// Replaces every placeholder, and leaves everything else as it is.
pub(super) fn rewrite<'a>(
    text: &'a str,
    mut replace: impl FnMut(&Placeholder<'a>) -> Cow<'a, str>,
) -> String {
    let mut result = String::with_capacity(text.len());
    let mut in_string = false;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(placeholder) = Placeholder::at_start(rest, in_string) {
            result.push_str(&replace(&placeholder));
            rest = &rest[placeholder.text.len()..];
            continue;
        }
        let mut length = c.len_utf8();
        match c {
            '"' => in_string = !in_string,
            // The next character belongs to it: `\"` does not end the string.
            '\\' if in_string => {
                length += rest[1..].chars().next().map_or(0, char::len_utf8);
            }
            _ => {}
        }
        let (done, after) = rest.split_at(length);
        result.push_str(done);
        rest = after;
    }
    result
}

/// Replaces the placeholders with their variables, which `lookup` finds. In a string, the value
/// can have any character.
pub(super) fn interpolate(text: &str, lookup: &dyn Fn(&str) -> Option<String>) -> Result<String> {
    let mut missing: Vec<&str> = Vec::new();
    let result = rewrite(text, |placeholder| {
        if placeholder.escaped {
            return placeholder.text[1..].into();
        }
        match lookup(placeholder.name) {
            None => {
                if !missing.contains(&placeholder.name) {
                    missing.push(placeholder.name);
                }
                placeholder.text.into()
            }
            Some(value) if placeholder.in_string => {
                let quoted = serde_json::Value::String(value).to_string();
                quoted[1..quoted.len() - 1].to_owned().into()
            }
            Some(value) => value.into(),
        }
    });
    if missing.is_empty() {
        return Ok(result);
    }
    Err(Error::InvalidConfig(format!(
        "failed to interpolate env variables in config: unresolved environment variables: {}",
        missing.join(", ")
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(name: &str) -> Option<String> {
        let value = match name {
            "A" => "a",
            "_B2" => "b",
            "QUOTE" => "x\"y\\z\n",
            "LIKE_A_PLACEHOLDER" => "${A}",
            "EMPTY" => "",
            _ => return None,
        };
        Some(value.to_owned())
    }

    /// Go: `TestInterpolateEnv_*` and `TestLoad_JSONPlaceholderForms`.
    #[test]
    fn replaces_placeholders() {
        let cases = [
            (r#"{"x": "${A}"}"#, r#"{"x": "a"}"#),
            (r#"{"x": "1${A}2${_B2}3"}"#, r#"{"x": "1a2b3"}"#),
            (r#"{"x": ${A}}"#, r#"{"x": a}"#),
            (r#"{"x": "${EMPTY}"}"#, r#"{"x": ""}"#),
            (r#"{"${A}": 1}"#, r#"{"a": 1}"#),
            // The value is not looked at again.
            (r#""${LIKE_A_PLACEHOLDER}""#, r#""${A}""#),
            // Escaped, also when there is no such variable.
            (r#""$${A} ${A} $${NONE}""#, r#""${A} a ${NONE}""#),
            (r#""$$${A}""#, r#""$${A}""#),
            // In a string with its quotes, and otherwise as it is.
            (r#""${QUOTE}""#, r#""x\"y\\z\n""#),
            (r#""\"${QUOTE}""#, r#""\"x\"y\\z\n""#),
            (r#""\\" ${QUOTE}"#, "\"\\\\\" x\"y\\z\n"),
            // Not a placeholder.
            ("$A ${} ${1A} ${A-B} ${A $", "$A ${} ${1A} ${A-B} ${A $"),
            ("\"\u{e9}\\\u{e9}${A}\"", "\"\u{e9}\\\u{e9}a\""),
            ("", ""),
            ("\"\\", "\"\\"),
        ];
        for (text, expected) in cases {
            let result = interpolate(text, &lookup).expect(text);
            assert_eq!(result, expected, "{text}");
        }
    }

    /// Go: `TestLoad_ReportsEveryUnsetVariableOnce`.
    #[test]
    fn names_every_missing_variable_once() {
        let error = interpolate(r#""${NO_2} ${A} ${NO_1}", ${NO_2}"#, &lookup);
        let error = error.expect_err("two are missing").to_string();
        assert_eq!(
            error,
            "failed to interpolate env variables in config: \
             unresolved environment variables: NO_2, NO_1"
        );
    }
}
