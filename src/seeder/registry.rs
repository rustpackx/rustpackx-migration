use std::collections::BTreeMap;
use std::fmt;

use super::{AnySeeder, Seeder, Seeders};
use crate::{Error, Result};

/// The seeders that a [`Runner`](super::Runner) can run, by name.
#[derive(Default)]
pub struct Registry(BTreeMap<String, Box<dyn AnySeeder>>);

impl Registry {
    /// Without any seeder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a seeder. The name cannot be empty, and has to be different from the others.
    pub fn register(
        &mut self,
        name: impl Into<String>,
        seeder: impl Seeder + 'static,
    ) -> Result<()> {
        self.add(name.into(), Box::new(seeder))
    }

    /// Adds the seeders of a folder, from the macro [`seeders!`](crate::seeders!).
    pub fn register_all(&mut self, seeders: Seeders) -> Result<()> {
        for (name, seeder) in seeders.0 {
            self.add(name, seeder)?;
        }
        Ok(())
    }

    fn add(&mut self, name: String, seeder: Box<dyn AnySeeder>) -> Result<()> {
        if name.trim().is_empty() {
            return Err(Error::InvalidSeederName(name));
        }
        if self.0.contains_key(&name) {
            return Err(Error::DuplicateSeeder(name));
        }
        self.0.insert(name, seeder);
        Ok(())
    }

    /// The names of all seeders, in alphabetical order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    pub(super) fn get(&self, name: &str) -> Result<&dyn AnySeeder> {
        match self.0.get(name) {
            Some(seeder) => Ok(&**seeder),
            None => Err(Error::SeederNotFound(name.to_owned())),
        }
    }

    pub(super) fn with_tag<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a str> {
        let tagged = self.0.iter().filter(move |(_, s)| s.tags().contains(&tag));
        tagged.map(|(name, _)| name.as_str())
    }

    /// These seeders and all that they depend on, each one once, in the order in which to run
    /// them.
    pub(super) fn resolve<'a>(
        &'a self,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Result<Vec<(&'a str, &'a dyn AnySeeder)>> {
        let mut order = Order {
            registry: self,
            path: Vec::new(),
            done: Vec::new(),
        };
        for name in names {
            order.visit(name)?;
        }
        Ok(order.done)
    }
}

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.keys()).finish()
    }
}

struct Order<'a> {
    registry: &'a Registry,
    /// The seeders that wait for the one that is visited now.
    path: Vec<&'a str>,
    done: Vec<(&'a str, &'a dyn AnySeeder)>,
}

impl<'a> Order<'a> {
    fn visit(&mut self, name: &'a str) -> Result<()> {
        if self.done.iter().any(|(done, _)| *done == name) {
            return Ok(());
        }
        if let Some(start) = self.path.iter().position(|waiting| *waiting == name) {
            let cycle = self.path[start..].iter().copied().chain([name]);
            return Err(Error::CircularDependency(
                cycle.map(str::to_owned).collect(),
            ));
        }
        let Some(seeder) = self.registry.0.get(name) else {
            return Err(Error::DependencyNotFound(name.to_owned()));
        };

        self.path.push(name);
        let mut dependencies = seeder.depends_on().to_vec();
        dependencies.sort_unstable();
        for dependency in dependencies {
            self.visit(dependency)?;
        }
        self.path.pop();
        self.done.push((name, &**seeder));
        Ok(())
    }
}
