//! The files of `make:migration`, `make:seeder` and `make:factory`.

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use jiff::ZonedDateTime;

use crate::seeder::factory::Faker;
use crate::{Error, Result};

const MIGRATION: &str = r#"use rustpackx_migration::{Migration, Result, Schema};

pub struct {name};

impl Migration for {name} {
    async fn up(&self, _s: &mut Schema<'_>) -> Result<()> {
        // TODO: make the change
        Ok(())
    }

    async fn down(&self, _s: &mut Schema<'_>) -> Result<()> {
        // TODO: undo the change
        Ok(())
    }
}
"#;

const CREATE_MIGRATION: &str = r#"use rustpackx_migration::{Migration, Result, Schema};

pub struct {name};

impl Migration for {name} {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.create({table}, |bp| {
            bp.id();
            bp.timestamps();
        })
        .await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.drop({table}).await
    }
}
"#;

const ALTER_MIGRATION: &str = r#"use rustpackx_migration::{Migration, Result, Schema};

pub struct {name};

impl Migration for {name} {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        s.alter({table}, |_bp| {
            // TODO: change the table
        })
        .await
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        s.alter({table}, |_bp| {
            // TODO: undo the change
        })
        .await
    }
}
"#;

const SEEDER: &str = r#"use rustpackx_migration::seeder::Seeder;
use rustpackx_migration::{Db, Result};

pub struct {name};

impl Seeder for {name} {
    async fn run(&self, _db: &Db) -> Result<()> {
        // TODO: add the data, such as with `db.create_many`
        Ok(())
    }
}
"#;

const FACTORY: &str = r#"use rustpackx_migration::seeder::factory::Factory;

pub struct {name} {
    // TODO: add the fields
}

impl {name} {
    /// Makes one with made-up data: `{name}::factory().make()`.
    pub fn factory() -> Factory<Self> {
        Factory::new(|_faker| Self {
            // TODO: fill the fields, such as with `_faker.name()`
        })
    }
}
"#;

/// A `mod.rs` that has nothing in its list yet. With the comment, rustfmt keeps every entry on a
/// line of its own.
pub(super) const MIGRATIONS: &str = "\
//! The migrations of the database.

rustpackx_migration::migrations![
    // `make:migration` adds a line for each new one.
];
";

pub(super) const SEEDERS: &str = "\
//! The seeders of the database.

rustpackx_migration::seeders![
    // `make:seeder` adds a line for each new one.
];
";

pub(super) const FACTORIES: &str = "\
//! The factories for the seeders. `make:factory` adds a line for each new one.

#![allow(dead_code, reason = \"not every factory is always in use\")]

";

/// What a new migration does with a table.
pub(super) enum Change {
    Create(String),
    Alter(String),
    Other,
}

/// Makes a migration, adds it to the list, and returns the path of its file.
pub(super) fn migration(folder: &str, description: &str, change: &Change) -> Result<PathBuf> {
    let name = type_name("migration", description, &["Migration", "Result", "Schema"])?;
    let time = ZonedDateTime::now().strftime("%Y_%m_%d_%H%M%S");
    let random = Faker::random().int_between(0, 9999);
    let module = format!("m{time}_{random:04}_{description}");
    let content = match change {
        Change::Create(table) => CREATE_MIGRATION.replace("{table}", &format!("{table:?}")),
        Change::Alter(table) => ALTER_MIGRATION.replace("{table}", &format!("{table:?}")),
        Change::Other => MIGRATION.to_owned(),
    };
    let entry = format!("{module}::{name}");
    write(folder, &module, &content.replace("{name}", &name), |list| {
        let list = list.unwrap_or(MIGRATIONS);
        add_to_macro(list, "migrations!", &entry)
    })
}

/// Makes a seeder, adds it to the list, and returns the path of its file.
pub(super) fn seeder(folder: &str, description: &str) -> Result<PathBuf> {
    let name = type_name("seeder", description, &["Db", "Result", "Seeder"])?;
    let module = format!("{description}_seeder");
    let entry = format!("{module}::{name}");
    write(folder, &module, &SEEDER.replace("{name}", &name), |list| {
        add_to_macro(list.unwrap_or(SEEDERS), "seeders!", &entry)
    })
}

/// Makes a factory, adds it to the list, and returns the path of its file.
pub(super) fn factory(folder: &str, description: &str) -> Result<PathBuf> {
    let name = type_name("factory", description, &["Factory"])?;
    let module = format!("{description}_factory");
    let content = FACTORY.replace("{name}", &name);
    write(folder, &module, &content, |list| {
        let list = list.unwrap_or(FACTORIES);
        let newline = newline(list);
        let before = if list.is_empty() || list.ends_with('\n') {
            ""
        } else {
            newline
        };
        Some(format!("{list}{before}pub mod {module};{newline}"))
    })
}

/// `create_users_table` becomes `CreateUsersTable`. `taken` are the types that the file uses.
fn type_name(kind: &str, description: &str, taken: &[&str]) -> Result<String> {
    let valid = description.starts_with(|c: char| c.is_ascii_lowercase())
        && description
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !valid {
        return Err(Error::other(format!(
            "invalid description: {kind} name {description:?} must be lower snake_case matching \
             ^[a-z][a-z0-9_]*$ (e.g. \"create_users_table\")"
        )));
    }
    let mut name = String::new();
    for word in description.split('_') {
        let (first, rest) = word.split_at(word.len().min(1));
        name.push_str(&first.to_ascii_uppercase());
        name.push_str(rest);
    }
    if name == "Self" || taken.contains(&name.as_str()) {
        return Err(Error::other(format!(
            "invalid description: {kind} name {description:?} would make a second type {name:?} \
             in that file; use a longer name, such as \"{description}_table\""
        )));
    }
    Ok(name)
}

/// Writes a new file, and the `mod.rs` that `add` returns for the one that there is. A file that
/// exists is never overwritten: it can have code of the user.
fn write(
    folder: &str,
    module: &str,
    content: &str,
    add: impl FnOnce(Option<&str>) -> Option<String>,
) -> Result<PathBuf> {
    // With only one kind of separator on Windows.
    let folder: PathBuf = Path::new(folder).components().collect();
    let list_path = folder.join("mod.rs");
    let list = match fs::read_to_string(&list_path) {
        Ok(list) => Some(list),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(failed("read", &list_path, &error)),
    };
    // First, because without a line in the list the new file would do nothing.
    let Some(list) = add(list.as_deref()) else {
        return Err(Error::other(format!(
            "{} has no list to add the new file to; it should look like \
             rustpackx_migration::migrations![] or rustpackx_migration::seeders![]",
            list_path.display()
        )));
    };

    fs::create_dir_all(&folder).map_err(|error| failed("create", &folder, &error))?;
    let path = folder.join(format!("{module}.rs"));
    let file = File::create_new(&path).and_then(|mut file| file.write_all(content.as_bytes()));
    match file {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            return Err(Error::other(format!(
                "{} was not overwritten; choose another name or delete it first",
                path.display()
            )));
        }
        Err(error) => return Err(failed("create", &path, &error)),
    }
    fs::write(&list_path, list).map_err(|error| failed("write", &list_path, &error))?;
    Ok(path)
}

pub(super) fn failed(action: &str, path: &Path, error: &std::io::Error) -> Error {
    Error::other(format!("{action} {}: {error}", path.display()))
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Adds a line at the end of `migrations![...]` or `seeders![...]`. It is `None` when the text
/// does not have that.
fn add_to_macro(text: &str, name: &str, entry: &str) -> Option<String> {
    let code = without_comments(text);
    let after_name = code.find(name)? + name.len();
    let brackets = code[after_name..].find(['[', '(', '{'])? + after_name;
    if !code[after_name..brackets].trim().is_empty() {
        return None;
    }
    let start = brackets + 1;
    let closing = match code.as_bytes()[brackets] {
        b'[' => ']',
        b'(' => ')',
        _ => '}',
    };
    let end = code[start..].find(closing)? + start;

    // Where the last entry ends. Comments can come after it.
    let last = start + code[start..end].trim_end().len();
    let needs_comma = last > start && !code[..last].ends_with(',');
    let comma = if needs_comma { "," } else { "" };
    let newline = newline(text);
    let comments = text[last..end].trim_end();
    Some(format!(
        "{}{comma}{comments}{newline}    {entry},{newline}{}",
        &text[..last],
        &text[end..]
    ))
}

/// The same text, with spaces instead of comments, so that every position is the same.
fn without_comments(text: &str) -> String {
    let mut code = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("//").into_iter().chain(rest.find("/*")).min() {
        let (before, comment) = rest.split_at(start);
        let length = if comment.starts_with("//") {
            comment.find('\n')
        } else {
            comment.find("*/").map(|end| end + 2)
        };
        let length = length.unwrap_or(comment.len());
        code.push_str(before);
        code.extend(std::iter::repeat_n(' ', length));
        rest = &comment[length..];
    }
    code.push_str(rest);
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Go: `TestToStructName`, `TestGenerator_AcceptsSnakeCaseDescriptions` and
    /// `TestGenerator_RejectsInvalidDescriptions`.
    #[test]
    fn makes_the_name_of_a_type() {
        for (description, expected) in [
            ("users", "Users"),
            ("create_users_table", "CreateUsersTable"),
            ("add_v2_index", "AddV2Index"),
            ("a", "A"),
            ("a__b_", "AB"),
            // Go refuses these, because it would not compile their files.
            ("add_test", "AddTest"),
            ("users_linux", "UsersLinux"),
        ] {
            let name = type_name("migration", description, &["Result"]);
            assert_eq!(name.expect(description), expected);
        }
        for description in [
            "",
            "Users",
            "createUsers",
            "create-users",
            "create users",
            "1_users",
            "_users",
            "../users",
            "a/b",
            "a.b",
            "\u{e9}t\u{e9}",
            // The type would be `Self`, which is a word of Rust, or have the name of another one.
            "self",
            "result",
        ] {
            let name = type_name("migration", description, &["Result"]);
            assert!(name.is_err(), "{description:?}: {name:?}");
        }
    }

    #[test]
    fn adds_to_the_list() {
        let cases = [
            ("migrations![];", "migrations![\n    new::New,\n];"),
            (
                "a::migrations! [ ] ;",
                "a::migrations! [\n    new::New,\n] ;",
            ),
            (
                "migrations![\n    a::A,\n];\n",
                "migrations![\n    a::A,\n    new::New,\n];\n",
            ),
            (
                "migrations![a::A, b::B];",
                "migrations![a::A, b::B,\n    new::New,\n];",
            ),
            (
                "migrations! {\r\n    a::A\r\n}\r\n",
                "migrations! {\r\n    a::A,\r\n    new::New,\r\n}\r\n",
            ),
            (
                "migrations!(a::A,);",
                "migrations!(a::A,\n    new::New,\n);",
            ),
            // Comments stay where they are, whatever is in them.
            (
                "// migrations![]\n/* migrations![ */ migrations![\n    a::A // the ] first\n    \
                 /* b::B, ] */\n];\nfn f() {}",
                "// migrations![]\n/* migrations![ */ migrations![\n    a::A, // the ] first\n    \
                 /* b::B, ] */\n    new::New,\n];\nfn f() {}",
            ),
            (
                "migrations![\n    // Nothing \u{e9}yet.\n];",
                "migrations![\n    // Nothing \u{e9}yet.\n    new::New,\n];",
            ),
        ];
        for (text, expected) in cases {
            let result = add_to_macro(text, "migrations!", "new::New");
            assert_eq!(result.as_deref(), Some(expected), "{text}");
        }
        for text in [
            "",
            "mod a;",
            "// migrations![]",
            "migrations!",
            "migrations![",
            "migrations! a [];",
            "seeders![];",
            "/* migrations![]",
        ] {
            let result = add_to_macro(text, "migrations!", "new::New");
            assert_eq!(result, None, "{text}");
        }
    }
}
