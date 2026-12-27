//! Makes values of your own types, filled with made-up data.
//!
//! ```
//! use rustpackx_migration::seeder::factory::Factory;
//!
//! struct User {
//!     name: String,
//!     email: String,
//!     age: i64,
//!     admin: bool,
//! }
//!
//! let users = Factory::new(|fake| User {
//!     name: fake.name(),
//!     email: fake.email(),
//!     age: fake.int_between(18, 65),
//!     admin: false,
//! })
//! .state("admin", |_, user| User { admin: true, ..user });
//!
//! let user = users.make();
//! let ten = users.make_many(10);
//! let admin = users.with_state("admin").make();
//! # assert!(!user.name.is_empty() && !user.email.is_empty() && user.age >= 18 && !user.admin);
//! # assert!(ten.len() == 10 && admin.admin);
//! ```

mod faker;
mod random;
mod words;

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

pub use faker::Faker;

type Definition<T> = Arc<dyn Fn(&Faker) -> T + Send + Sync>;
type State<T> = Arc<dyn Fn(&Faker, T) -> T + Send + Sync>;

/// Makes values of one type. See the [module](self) for an example.
///
/// A copy, such as one from [`with_state`](Self::with_state), continues with the same series of
/// random values. So the values of the copy are different from those of the original.
pub struct Factory<T> {
    definition: Definition<T>,
    states: BTreeMap<String, State<T>>,
    active: Vec<String>,
    faker: Faker,
}

impl<T> Factory<T> {
    /// The function makes one value. The data is different every time; see
    /// [`with_faker`](Self::with_faker) for data that stays the same.
    pub fn new(definition: impl Fn(&Faker) -> T + Send + Sync + 'static) -> Self {
        Self {
            definition: Arc::new(definition),
            states: BTreeMap::new(),
            active: Vec::new(),
            faker: Faker::random(),
        }
    }

    /// Adds a variant with a name. It gets a value and returns the changed one, but only in a
    /// factory from [`with_state`](Self::with_state).
    #[must_use]
    pub fn state(
        mut self,
        name: impl Into<String>,
        change: impl Fn(&Faker, T) -> T + Send + Sync + 'static,
    ) -> Self {
        self.states.insert(name.into(), Arc::new(change));
        self
    }

    /// A copy that uses this state, after the states that it already uses. A name without a
    /// [`state`](Self::state) changes nothing.
    #[must_use]
    pub fn with_state(&self, name: impl Into<String>) -> Self {
        let mut copy = self.clone();
        copy.active.push(name.into());
        copy
    }

    /// A copy that takes its data from this faker. With `Faker::new(42)`, it makes the same
    /// values every time.
    #[must_use]
    pub fn with_faker(&self, faker: Faker) -> Self {
        Self {
            faker,
            ..self.clone()
        }
    }

    /// Makes one value.
    #[must_use]
    pub fn make(&self) -> T {
        let states = self.active.iter().filter_map(|name| self.states.get(name));
        states.fold((self.definition)(&self.faker), |value, change| {
            change(&self.faker, value)
        })
    }

    /// Makes this many values.
    #[must_use]
    pub fn make_many(&self, count: usize) -> Vec<T> {
        (0..count).map(|_| self.make()).collect()
    }
}

// Not derived, because that needs `T: Clone`.
impl<T> Clone for Factory<T> {
    fn clone(&self) -> Self {
        Self {
            definition: Arc::clone(&self.definition),
            states: self.states.clone(),
            active: self.active.clone(),
            faker: self.faker.clone(),
        }
    }
}

impl<T> fmt::Debug for Factory<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Factory")
            .field("states", &self.states.keys())
            .field("active", &self.active)
            .finish_non_exhaustive()
    }
}
