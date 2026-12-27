use std::sync::{Arc, Mutex, PoisonError};

use super::random::Random;
use super::words;

/// Makes up data for a [`Factory`](super::Factory), or on its own.
///
/// ```
/// use rustpackx_migration::seeder::factory::Faker;
///
/// let fake = Faker::new(42);
/// let email = fake.email(); // such as alice.smith048213@example.com
/// # assert!(email.contains('@'));
/// assert_eq!(email, Faker::new(42).email());
/// ```
///
/// A copy continues with the same series of random values, so two copies do not make the same
/// data.
#[derive(Debug, Clone)]
pub struct Faker(Arc<Mutex<Random>>);

impl Default for Faker {
    fn default() -> Self {
        Self::random()
    }
}

impl Faker {
    /// Makes the same data every time, for the same seed. Do not fill a table twice with it: the
    /// second time, the UUIDs and email addresses are there already.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(Arc::new(Mutex::new(Random::new(seed))))
    }

    /// Makes different data every time.
    #[must_use]
    pub fn random() -> Self {
        Self(Arc::new(Mutex::new(Random::from_system())))
    }

    /// The lock is never held while code of the user runs.
    fn with<T>(&self, draw: impl FnOnce(&mut Random) -> T) -> T {
        draw(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn up_to(&self, max: u64) -> u64 {
        self.with(|random| random.up_to(max))
    }

    fn choose<'a, T>(&self, items: &'a [T]) -> Option<&'a T> {
        let last = items.len().checked_sub(1)?;
        items.get(self.up_to(last as u64) as usize)
    }

    fn one_of(&self, words: &[&'static str]) -> &'static str {
        self.choose(words).copied().unwrap_or_default()
    }

    fn digits(&self, count: u32) -> String {
        let number = self.up_to(10_u64.pow(count) - 1);
        format!("{number:0width$}", width = count as usize)
    }

    /// A first and a last name.
    #[must_use]
    pub fn name(&self) -> String {
        format!("{} {}", self.first_name(), self.last_name())
    }

    /// A first name.
    #[must_use]
    pub fn first_name(&self) -> String {
        self.one_of(words::FIRST_NAMES).to_owned()
    }

    /// A last name.
    #[must_use]
    pub fn last_name(&self) -> String {
        self.one_of(words::LAST_NAMES).to_owned()
    }

    /// An email address, such as `alice.smith048213@example.com`. The number is there for a column
    /// that is unique: two addresses are rarely the same.
    #[must_use]
    pub fn email(&self) -> String {
        let name = format!("{}.{}", self.first_name(), self.last_name()).to_lowercase();
        let number = self.digits(6);
        format!("{name}{number}@{}", self.one_of(words::EMAIL_DOMAINS))
    }

    /// A phone number, such as `+1-555-012-3456`.
    #[must_use]
    pub fn phone(&self) -> String {
        let (area, exchange, line) = (self.digits(3), self.digits(3), self.digits(4));
        format!("+1-{area}-{exchange}-{line}")
    }

    /// A house number and a street, such as `123 Main St`.
    #[must_use]
    pub fn address(&self) -> String {
        let number = self.up_to(9998) + 1;
        format!("{number} {}", self.one_of(words::STREETS))
    }

    /// A city.
    #[must_use]
    pub fn city(&self) -> String {
        self.one_of(words::CITIES).to_owned()
    }

    /// A country.
    #[must_use]
    pub fn country(&self) -> String {
        self.one_of(words::COUNTRIES).to_owned()
    }

    /// A UUID of version 4. Do not use it as a secret.
    #[must_use]
    pub fn uuid(&self) -> String {
        let (high, low) = self.with(|random| (random.next_u64(), random.next_u64()));
        let high = high & !0xf000 | 0x4000; // The version.
        let low = low & !(0b11 << 62) | 0b10 << 62; // The variant.
        format!(
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            high >> 32,
            high >> 16 & 0xffff,
            high & 0xffff,
            low >> 48,
            low & 0xffff_ffff_ffff
        )
    }

    /// 3 to 5 sentences.
    #[must_use]
    pub fn paragraph(&self) -> String {
        let count = 3 + self.up_to(2);
        let sentences: Vec<_> = (0..count).map(|_| self.sentence()).collect();
        sentences.join(" ")
    }

    /// 4 to 9 words, with a capital letter at the start and a dot at the end.
    #[must_use]
    pub fn sentence(&self) -> String {
        let count = 4 + self.up_to(5);
        let words: Vec<_> = (0..count).map(|_| self.one_of(words::WORDS)).collect();
        let mut sentence = words.join(" ");
        if let Some(first) = sentence.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        sentence.push('.');
        sentence
    }

    /// A word, in small letters.
    #[must_use]
    pub fn word(&self) -> String {
        self.one_of(words::WORDS).to_owned()
    }

    /// A whole number from `min` to `max`, and both can come out. It is `min` when `max` is not
    /// larger.
    #[must_use]
    pub fn int_between(&self, min: i64, max: i64) -> i64 {
        if min >= max {
            return min;
        }
        min.wrapping_add_unsigned(self.up_to(max.abs_diff(min)))
    }

    /// A number from `min` to `max`, without `max` itself. It is `min` when `max` is not larger.
    #[must_use]
    pub fn float_between(&self, min: f64, max: f64) -> f64 {
        if min >= max {
            return min;
        }
        min + self.with(Random::fraction) * (max - min)
    }

    /// `true` or `false`.
    #[must_use]
    pub fn bool(&self) -> bool {
        self.up_to(1) == 1
    }

    /// A time in the years 2000 to 2030.
    #[cfg(feature = "time")]
    #[must_use]
    pub fn date(&self) -> time::OffsetDateTime {
        const START: i64 = 946_684_800; // 2000-01-01 00:00:00
        const END: i64 = 1_924_991_999; // 2030-12-31 23:59:59
        let start = time::OffsetDateTime::UNIX_EPOCH + time::Duration::seconds(START);
        self.date_between(start, start + time::Duration::seconds(END - START))
    }

    /// A time from `start` to `end`, a whole number of seconds after `start`. It is `start` when
    /// `end` is not later.
    #[cfg(feature = "time")]
    #[must_use]
    pub fn date_between(
        &self,
        start: time::OffsetDateTime,
        end: time::OffsetDateTime,
    ) -> time::OffsetDateTime {
        // As in Go, the last second does not come out.
        let last = end.unix_timestamp() - start.unix_timestamp() - 1;
        start + time::Duration::seconds(self.int_between(0, last))
    }

    /// One of these texts, or an empty one when there are none.
    #[must_use]
    pub fn pick(&self, items: &[impl AsRef<str>]) -> String {
        self.choose(items)
            .map_or_else(String::new, |item| item.as_ref().to_owned())
    }
}
