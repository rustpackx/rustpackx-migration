//! `factory_test.go`, `faker_test.go`, `faker_range_test.go` and `factory_property_test.go` of Go.

use std::collections::HashSet;

use rustpackx_migration::seeder::factory::{Factory, Faker};
use time::macros::datetime;
use time::{Duration, OffsetDateTime};

#[derive(Debug, Clone, PartialEq)]
struct User {
    name: String,
    email: String,
    age: i64,
}

fn users() -> Factory<User> {
    Factory::new(|fake| User {
        name: fake.name(),
        email: fake.email(),
        age: fake.int_between(18, 65),
    })
}

fn is_filled(user: &User) -> bool {
    !user.name.is_empty() && user.email.contains('@') && (18..=65).contains(&user.age)
}

#[test]
fn makes_values() {
    let user = users().with_faker(Faker::new(42)).make();
    assert!(is_filled(&user), "{user:?}");
    for count in [0, 1, 5, 100] {
        let many = users().make_many(count);
        assert_eq!(many.len(), count);
        assert!(many.iter().all(is_filled), "{many:?}");
    }
}

#[test]
fn a_state_changes_only_what_it_sets() {
    for seed in 0..100 {
        let admins = users()
            .with_faker(Faker::new(seed))
            .state("admin", |_, user| User {
                name: "Admin User".to_owned(),
                ..user
            });
        let admin = admins.with_state("admin").make();
        let user = users().with_faker(Faker::new(seed)).make();
        assert_eq!(admin.name, "Admin User");
        assert_eq!((admin.email, admin.age), (user.email, user.age));
    }
}

#[test]
fn a_state_belongs_to_the_copy() {
    let users = users().state("old", |_, user| User { age: 99, ..user });
    let old = users.with_state("old");
    assert_eq!(old.make().age, 99);
    assert!(is_filled(&users.make()), "the original has no state");
    assert!(is_filled(&users.with_state("unknown").make()));
}

#[test]
fn states_apply_in_the_order_in_which_they_were_chosen() {
    let users = users()
        .state("a", |_, user| User {
            name: user.name + "a",
            age: 1,
            ..user
        })
        .state("b", |fake, user| User {
            name: user.name + "b" + &fake.pick(&["!"]),
            age: 2,
            ..user
        });
    let user = users.with_state("b").with_state("a").make();
    assert!(user.name.ends_with("b!a"), "{user:?}");
    assert_eq!(user.age, 1);
    let user = users.with_state("a").with_state("b").make();
    assert!(user.name.ends_with("ab!"), "{user:?}");
    assert_eq!(user.age, 2);
}

/// Otherwise the copy makes the same email addresses again, which a unique column refuses.
#[test]
fn a_copy_continues_with_the_random_values() {
    let users = users().with_faker(Faker::new(1));
    let copy = users.with_state("unknown");
    let made = [users.make(), copy.make(), users.make(), copy.make()];
    let emails: HashSet<_> = made.iter().map(|user| &user.email).collect();
    assert_eq!(emails.len(), 4, "{made:?}");

    let fake = Faker::new(1);
    assert_ne!(fake.clone().uuid(), fake.uuid());
}

/// A state can make another value with the same faker, which has a lock inside.
#[test]
fn a_factory_can_be_used_inside_another_one() {
    let users = users();
    let friends = users.clone();
    let users = users.state("friend", move |fake, user| User {
        name: format!("{} and {}, {}", user.name, friends.make().name, fake.city()),
        ..user
    });
    assert!(users.with_state("friend").make().name.contains(" and "));
}

/// Every function once, as text.
fn everything(fake: &Faker) -> [String; 18] {
    let start = datetime!(2020-01-01 00:00 UTC);
    [
        fake.name(),
        fake.first_name(),
        fake.last_name(),
        fake.email(),
        fake.phone(),
        fake.address(),
        fake.city(),
        fake.country(),
        fake.uuid(),
        fake.paragraph(),
        fake.sentence(),
        fake.word(),
        fake.int_between(0, 1_000_000).to_string(),
        fake.float_between(0.0, 1.0).to_string(),
        fake.bool().to_string(),
        fake.date().unix_timestamp().to_string(),
        {
            let date = fake.date_between(start, start + Duration::days(9999));
            date.unix_timestamp().to_string()
        },
        fake.pick(&["a", "b", "c"]),
    ]
}

#[test]
fn a_seed_always_gives_the_same_values() {
    assert_eq!(everything(&Faker::new(42)), everything(&Faker::new(42)));
    assert_ne!(everything(&Faker::new(42)), everything(&Faker::new(43)));
    assert_ne!(everything(&Faker::random()), everything(&Faker::random()));
    // And in every version of this library, because applications can compare with them.
    let expected = [
        "Bob Rodriguez",
        "Alice",
        "Jones",
        "laura.anderson909078@example.com",
        "+1-695-468-0834",
        "4083 Pine Rd",
        "Lagos",
        "Germany",
        "8bc6e858-d050-4168-b67a-bb657f468b2e",
        "Sit sed sit ipsum amet tempor amet lorem. Elit dog sit the lorem. \
         Sed sit eiusmod dog lazy quick.",
        "Brown fox amet tempor adipiscing.",
        "the",
        "459270",
        "0.756551046029021",
        "true",
        "1154552594",
        "1736213234",
        "c",
    ];
    assert_eq!(everything(&Faker::new(42)), expected);
}

#[test]
fn values_have_the_right_form() {
    let digits =
        |text: &str, count| text.len() == count && text.bytes().all(|b| b.is_ascii_digit());
    let fake = Faker::new(42);
    let mut names = HashSet::new();
    for _ in 0..5000 {
        let name = fake.name();
        assert_eq!(name.split(' ').count(), 2, "{name}");
        names.insert(name);
        assert!(!fake.first_name().is_empty() && !fake.last_name().is_empty());
        assert!(!fake.city().is_empty() && !fake.country().is_empty() && !fake.word().is_empty());

        // alice.smith048213@example.com
        let email = fake.email();
        let (user, domain) = email.split_once('@').expect("an @");
        let (name, number) = user.split_at(user.len() - 6);
        assert!(digits(number, 6) && domain.contains('.'), "{email}");
        assert!(
            name.split('.')
                .all(|part| part.chars().all(|c| c.is_ascii_lowercase())),
            "{email}"
        );
        assert_eq!(name.split('.').count(), 2, "{email}");

        // +1-555-012-3456
        let phone = fake.phone();
        let parts: Vec<_> = phone.split('-').collect();
        assert!(
            parts.len() == 4
                && parts[0] == "+1"
                && digits(parts[1], 3)
                && digits(parts[2], 3)
                && digits(parts[3], 4),
            "{phone}"
        );

        let address = fake.address();
        let (number, street) = address.split_once(' ').expect("a space");
        assert!(
            (1..=9999).contains(&number.parse::<u32>().expect("a number")),
            "{address}"
        );
        assert!(street.contains(' '), "{address}");

        let uuid = fake.uuid();
        let parts: Vec<_> = uuid.split('-').collect();
        let lengths: Vec<_> = parts.iter().map(|part| part.len()).collect();
        assert_eq!(lengths, [8, 4, 4, 4, 12], "{uuid}");
        assert!(
            uuid.chars()
                .all(|c| matches!(c, '0'..='9' | 'a'..='f' | '-')),
            "{uuid}"
        );
        assert!(
            parts[2].starts_with('4') && parts[3].starts_with(['8', '9', 'a', 'b']),
            "{uuid}"
        );

        let sentence = fake.sentence();
        assert!((4..=9).contains(&sentence.split(' ').count()), "{sentence}");
        assert!(sentence.starts_with(|c: char| c.is_ascii_uppercase()) && sentence.ends_with('.'));
        let paragraph = fake.paragraph();
        assert!(
            (3..=5).contains(&paragraph.matches('.').count()),
            "{paragraph}"
        );
        assert!(paragraph.contains(". "), "{paragraph}");
    }
    assert_eq!(names.len(), 15 * 15, "every combination comes out");
}

#[test]
fn numbers_stay_in_their_range() {
    let fake = Faker::new(42);
    let mut seen = HashSet::new();
    for _ in 0..1000 {
        seen.insert(fake.int_between(-2, 2));
        assert!((1.0..2.0).contains(&fake.float_between(1.0, 2.0)));
    }
    assert_eq!(seen.len(), 5);
    assert!(
        seen.iter().all(|number| (-2..=2).contains(number)),
        "{seen:?}"
    );
    let ranges = [
        (0, i64::MAX),
        (i64::MIN, i64::MAX),
        (i64::MIN, 0),
        (i64::MAX - 1, i64::MAX),
    ];
    for (min, max) in ranges {
        let numbers: HashSet<_> = (0..100).map(|_| fake.int_between(min, max)).collect();
        assert!(
            numbers.iter().all(|number| (min..=max).contains(number)),
            "{numbers:?}"
        );
        assert!(numbers.len() > 1, "{min} to {max}");
    }

    assert_eq!((fake.int_between(5, 5), fake.int_between(10, 5)), (5, 10));
    let floats = [fake.float_between(5.0, 5.0), fake.float_between(10.0, 5.0)];
    assert_eq!(floats, [5.0, 10.0]);
    let trues = (0..1000).filter(|_| fake.bool()).count();
    assert!((400..600).contains(&trues), "{trues}");
}

#[test]
fn dates_stay_in_their_range() {
    let fake = Faker::new(1);
    let dates: Vec<_> = (0..1000).map(|_| fake.date()).collect();
    let range = datetime!(2000-01-01 00:00 UTC)..=datetime!(2030-12-31 23:59:59 UTC);
    assert!(dates.iter().all(|date| range.contains(date)));
    let years: HashSet<_> = dates.iter().map(|date| date.year()).collect();
    assert_eq!(years.len(), 31);

    let start = datetime!(2026-01-01 08:00:00.123456789 +7);
    let end = start + Duration::seconds(3);
    let seen: HashSet<_> = (0..100).map(|_| fake.date_between(start, end)).collect();
    let expected = [0, 1, 2].map(|seconds| start + Duration::seconds(seconds));
    assert_eq!(seen, HashSet::from(expected));
    assert!(seen.iter().all(|date| date.offset() == start.offset()));

    for end in [start, start - Duration::DAY, start + Duration::MILLISECOND] {
        assert_eq!(fake.date_between(start, end), start, "{end}");
    }

    // Go cuts such a range off at 292 years, if one is not careful.
    let (start, end) = (
        datetime!(1600-01-01 00:00 UTC),
        datetime!(2026-01-01 00:00 UTC),
    );
    let dates: Vec<OffsetDateTime> = (0..1000).map(|_| fake.date_between(start, end)).collect();
    assert!(dates.iter().all(|date| (start..end).contains(date)));
    assert!(dates.iter().any(|date| date.year() > 1950));
}

#[test]
fn picks_one_of_the_texts() {
    let fake = Faker::new(42);
    let items = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
    let picked: HashSet<_> = (0..100).map(|_| fake.pick(&items)).collect();
    assert_eq!(picked, items.into_iter().collect());
    assert_eq!(fake.pick(&[] as &[&str]), "");
}

#[test]
fn addresses_and_uuids_do_not_repeat() {
    let fake = Faker::new(1);
    let emails: HashSet<_> = (0..1000).map(|_| fake.email()).collect();
    assert_eq!(emails.len(), 1000);
    // Go: `TestNewFactory_UUIDsAreUnique`, with a new faker every time.
    let uuids: HashSet<_> = (0..1000)
        .map(|_| Factory::new(Faker::uuid).make())
        .collect();
    assert_eq!(uuids.len(), 1000);
}
