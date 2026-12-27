//! The registered migrations, and the order of their names.

use std::cmp::Ordering;

use crate::migration::AnyMigration;
use crate::{Error, Result};

pub(super) struct Registered {
    pub(super) name: String,
    pub(super) migration: Box<dyn AnyMigration>,
}

/// The migrations in the order in which they run.
#[derive(Default)]
pub(super) struct Registry(Vec<Registered>);

impl Registry {
    pub(super) fn add(&mut self, name: String, migration: Box<dyn AnyMigration>) -> Result<()> {
        if !is_valid(&name) {
            return Err(Error::InvalidMigrationName(name));
        }
        match self.search(&name) {
            Ok(_) => Err(Error::DuplicateMigration(name)),
            Err(index) => {
                self.0.insert(index, Registered { name, migration });
                Ok(())
            }
        }
    }

    pub(super) fn all(&self) -> &[Registered] {
        &self.0
    }

    pub(super) fn get(&self, name: &str) -> Result<&Registered> {
        match self.search(name) {
            Ok(index) => Ok(&self.0[index]),
            Err(_) => Err(Error::MigrationNotFound(name.to_owned())),
        }
    }

    fn search(&self, name: &str) -> Result<usize, usize> {
        self.0
            .binary_search_by(|registered| compare(&registered.name, name))
    }
}

/// Whether a name looks like `20240215120000_create_users_table` or
/// `2024_02_15_120405_4827_create_users_table`.
fn is_valid(name: &str) -> bool {
    let description = after_digits(name, &[14]).or_else(|| after_digits(name, &[4, 2, 2, 6, 4]));
    description.is_some_and(|description| {
        description.starts_with(|c: char| c.is_ascii_lowercase())
            && description
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    })
}

/// What comes after groups of digits, each with an underscore behind it.
fn after_digits<'a>(name: &'a str, groups: &[usize]) -> Option<&'a str> {
    let mut rest = name;
    for &length in groups {
        let (digits, after) = rest.split_at_checked(length)?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        rest = after.strip_prefix('_')?;
    }
    Some(rest)
}

/// Orders names by the time in them, whichever of the two forms they have, and then by the whole
/// name. Everything that depends on the order has to use this. The order of the bytes is another
/// one when both forms are in use, and so is that of an `ORDER BY`.
pub(super) fn compare(a: &str, b: &str) -> Ordering {
    timestamp(a).cmp(timestamp(b)).then_with(|| a.cmp(b))
}

/// The digits `YYYYMMDDHHMMSS` of a name. It stops at anything that is not a digit or `_`.
fn timestamp(name: &str) -> impl Iterator<Item = u8> {
    name.bytes()
        .take_while(|b| b.is_ascii_digit() || *b == b'_')
        .filter(|b| *b != b'_')
        .take(14)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::Value;

    use super::*;
    use crate::{Migration, Schema};

    struct Nothing;

    impl Migration for Nothing {
        async fn up(&self, _: &mut Schema<'_>) -> Result<()> {
            Ok(())
        }
        async fn down(&self, _: &mut Schema<'_>) -> Result<()> {
            Ok(())
        }
    }

    /// The names of `tools/golden`: which ones Go accepts, and their order.
    fn golden() -> Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/go/names.json");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path:?}: {e}"))
    }

    fn names(value: &Value) -> Vec<&str> {
        let names = value.as_array().expect("a list");
        names
            .iter()
            .map(|name| name.as_str().expect("a text"))
            .collect()
    }

    #[test]
    fn accepts_the_names_that_go_accepts() {
        let golden = golden();
        for name in names(&golden["invalid"]) {
            let error = Registry::default().add(name.to_owned(), Box::new(Nothing));
            assert!(
                matches!(&error, Err(Error::InvalidMigrationName(n)) if n == name),
                "{name:?}: {error:?}"
            );
        }
        for name in names(&golden["ordered"]) {
            let added = Registry::default().add(name.to_owned(), Box::new(Nothing));
            assert!(added.is_ok(), "{name:?}: {added:?}");
        }
    }

    #[test]
    fn has_the_same_order_as_go() {
        let golden = golden();
        let ordered = names(&golden["ordered"]);
        for (i, a) in ordered.iter().enumerate() {
            for (j, b) in ordered.iter().enumerate() {
                assert_eq!(compare(a, b), i.cmp(&j), "{a:?} and {b:?}");
            }
        }

        // The order in which they are registered does not matter.
        let mut registry = Registry::default();
        for name in ordered.iter().rev() {
            registry
                .add((*name).to_owned(), Box::new(Nothing))
                .expect(name);
        }
        let all: Vec<_> = registry.all().iter().map(|r| r.name.as_str()).collect();
        assert_eq!(all, ordered);
        for name in ordered {
            assert_eq!(registry.get(name).expect(name).name, name);
        }
    }

    #[test]
    fn finds_nothing_and_refuses_a_name_twice() {
        let name = "20240215120000_create_users";
        let mut registry = Registry::default();
        assert!(matches!(registry.get(name), Err(Error::MigrationNotFound(n)) if n == name));
        registry
            .add(name.to_owned(), Box::new(Nothing))
            .expect("the first");
        let twice = registry.add(name.to_owned(), Box::new(Nothing));
        assert!(matches!(twice, Err(Error::DuplicateMigration(n)) if n == name));
        assert_eq!(registry.all().len(), 1);
    }
}
