---
title: Named states
description: Variants of a factory, such as an admin or a user without an email address.
---

# Named states

```rust
use rustpackx_migration::seeder::factory::Factory;

struct User {
    name: String,
    role: &'static str,
    active: bool,
}

let users = Factory::new(|fake| User { name: fake.name(), role: "member", active: true })
    .state("admin", |_fake, user| User { role: "admin", ..user })
    .state("inactive", |_fake, user| User { active: false, ..user });

let member = users.make();
let admin = users.with_state("admin").make();
let old_admins = users.with_state("admin").with_state("inactive").make_many(3);

assert!(!member.name.is_empty());
assert_eq!((member.role, admin.role), ("member", "admin"));
assert!(old_admins.iter().all(|user| user.role == "admin" && !user.active));
```

- `state` adds a variant. Its function gets the value, and returns the changed one.
- `with_state` returns a copy that uses it. The factory itself does not change.
- Several states run in the order in which you add them.
- **A name that does not exist changes nothing**, and is not an error.
