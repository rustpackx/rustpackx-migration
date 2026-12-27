//! Seeders and `create_many`: the unit tests of Go in `pkg/seeder`, its `seeder_test.go` in
//! `tests/integration`, `TestCreateManyWideTable`, and the part about seeders of
//! `TestQuotedIdentifiers`.

mod support;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use rustpackx_migration::schema::Blueprint;
use rustpackx_migration::seeder::factory::{Factory, Faker};
use rustpackx_migration::seeder::{Record, Registry, Runner, Seeder};
use rustpackx_migration::{Db, Error, Migrator, Result, record};
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::{Row, query};
use support::Kind;
use support::log::Log;
use support::migrations::{CREATE_POSTS, CREATE_USERS, register};
use support::server::Server;
use time::macros::{date, datetime};

on_own_database!(postgres Postgres, mysql MySql, sqlite Sqlite: {
    runs_all_in_order,
    runs_one_with_dependencies,
    truncates_a_table,
    rolls_back_a_seeder,
    fills_a_wide_table,
    quotes_names,
    writes_every_type,
    fails_in_the_middle,
    says_what_is_missing,
    takes_a_type_of_your_own,
});

mod only {
    use super::*;

    on_own_database!(postgres Postgres: {
        takes_a_table_named_like_a_type,
        takes_other_json,
        refuses_a_text_that_is_too_long,
    });
}

/// The names of the seeders that ran.
#[derive(Clone, Default)]
struct Order(Arc<Mutex<Vec<String>>>);

impl Order {
    fn add(&self, name: &str) {
        self.0.lock().expect("no panic").push(name.to_owned());
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().expect("no panic"))
    }
}

/// Only remembers that it ran.
#[derive(Clone, Default)]
struct Note {
    name: String,
    depends_on: Vec<&'static str>,
    tags: Vec<&'static str>,
    fails: bool,
    order: Order,
}

impl Seeder for Note {
    async fn run(&self, _: &Db) -> Result<()> {
        if self.fails {
            return Err(Error::other("seeder failed"));
        }
        self.order.add(&self.name);
        Ok(())
    }

    fn depends_on(&self) -> &[&str] {
        &self.depends_on
    }

    fn tags(&self) -> &[&str] {
        &self.tags
    }
}

/// Makes a runner without a database, of names, dependencies and tags.
fn notes(seeders: &[(&str, &[&'static str], &[&'static str])]) -> (Runner, Order) {
    let order = Order::default();
    let mut registry = Registry::new();
    for (name, depends_on, tags) in seeders {
        let note = Note {
            name: (*name).to_owned(),
            depends_on: depends_on.to_vec(),
            tags: tags.to_vec(),
            fails: name.contains("failing"),
            order: order.clone(),
        };
        registry.register(*name, note).expect("a valid name");
    }
    (Runner::new(registry, no_database()), order)
}

async fn create(t: &mut Server, table: &str, define: impl FnOnce(&mut Blueprint)) {
    let created = t.db.schema().create(table, define).await;
    created.unwrap_or_else(|error| panic!("{table}: {error}"));
}

/// How many rows a table has. The name is already quoted, if it has to be.
async fn count(t: &mut Server, table: &str) -> i64 {
    t.db.number(&format!("SELECT COUNT(*) FROM {table}")).await
}

/// Fails when something uses it, because the file does not exist.
fn no_database() -> Db {
    let pool = SqlitePoolOptions::new();
    let pool = pool.connect_lazy("sqlite://target/no/such/file.db");
    pool.expect("a valid address").into()
}

#[test]
fn checks_the_names() {
    let mut registry = Registry::new();
    assert_eq!(registry.names().count(), 0);
    registry.register("users", Note::default()).expect("users");
    registry.register("posts", Note::default()).expect("posts");
    assert_eq!(registry.names().collect::<Vec<_>>(), ["posts", "users"]);

    let error = registry.register("users", Note::default());
    let error = error.expect_err("a duplicate");
    assert!(matches!(&error, Error::DuplicateSeeder(name) if name == "users"));
    let text = r#"seeder name "users": duplicate seeder name"#;
    assert_eq!(error.to_string(), text);
    for name in ["", " ", "  ", "\t"] {
        let error = registry.register(name, Note::default());
        let error = error.expect_err("an empty name");
        assert!(matches!(&error, Error::InvalidSeederName(bad) if bad == name));
        let text = format!("seeder name {name:?}: invalid seeder name");
        assert_eq!(error.to_string(), text);
    }
    assert_eq!(format!("{registry:?}"), r#"["posts", "users"]"#);
}

#[tokio::test]
async fn runs_dependencies_first() {
    // A diamond, and the names are in the opposite order.
    let (runner, order) = notes(&[
        ("a", &["c", "b"], &[]),
        ("b", &["d"], &[]),
        ("c", &["d"], &[]),
        ("d", &[], &[]),
        ("e", &[], &[]),
    ]);
    runner.run_all().await.expect("run all");
    assert_eq!(order.take(), ["d", "b", "c", "a", "e"]);
    runner.run("c").await.expect("run one");
    assert_eq!(order.take(), ["d", "c"]);
    runner.run("e").await.expect("run one without dependencies");
    assert_eq!(order.take(), ["e"]);
}

/// Go: `TestProperty25_DependencyOrderIsRespected`.
#[tokio::test]
async fn runs_any_dependencies_first() {
    const NAMES: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let fake = Faker::new(1);
    for _ in 0..200 {
        // A seeder depends only on those before it in a random order, so there is no circle.
        let mut names = NAMES.to_vec();
        for last in (1..names.len()).rev() {
            names.swap(last, fake.int_between(0, last as i64) as usize);
        }
        let mut dependencies = BTreeMap::new();
        for (index, name) in names.iter().enumerate() {
            let own: Vec<_> = names[..index]
                .iter()
                .copied()
                .filter(|_| fake.bool())
                .collect();
            dependencies.insert(*name, own);
        }
        let seeders: Vec<_> = dependencies
            .iter()
            .map(|(name, own)| (*name, &own[..], &[][..]))
            .collect();
        let (runner, order) = notes(&seeders);
        runner.run_all().await.expect("run all");
        let order = order.take();
        assert_eq!(order.len(), NAMES.len(), "each one once: {order:?}");
        let position = |name| order.iter().position(|ran| ran == name);
        for (name, own) in &dependencies {
            for dependency in own {
                assert!(position(dependency) < position(name), "{name} in {order:?}");
            }
        }
    }
}

#[tokio::test]
async fn finds_a_circle() {
    // `z` could run, but nothing runs.
    let (runner, order) = notes(&[
        ("a", &["c", "z"], &["tag"]),
        ("b", &["a"], &[]),
        ("c", &["b"], &[]),
        ("self", &["self"], &[]),
        ("to_b", &["b"], &[]),
        ("z", &[], &[]),
    ]);
    let circle = "a -> c -> b -> a: circular seeder dependency";
    let error = runner.run_all().await.expect_err("a circle");
    assert_eq!(error.to_string(), circle);
    assert!(matches!(error, Error::CircularDependency(names) if names == ["a", "c", "b", "a"]));
    let error = runner.run("a").await.expect_err("a circle");
    assert_eq!(error.to_string(), circle);
    let error = runner.run_by_tag("tag").await.expect_err("a circle");
    assert_eq!(error.to_string(), circle);
    // Without the one that only leads to the circle.
    let error = runner.run("to_b").await.expect_err("a circle");
    assert_eq!(
        error.to_string(),
        "b -> a -> c -> b: circular seeder dependency"
    );
    let error = runner.run("self").await.expect_err("a circle");
    assert_eq!(
        error.to_string(),
        "self -> self: circular seeder dependency"
    );
    assert!(order.take().is_empty());
}

#[tokio::test]
async fn finds_what_does_not_exist() {
    let (runner, order) = notes(&[("a", &[], &[]), ("posts", &["users"], &["demo"])]);
    for error in [
        runner.run("missing").await,
        runner.rollback("missing").await,
    ] {
        let error = error.expect_err("no such seeder");
        assert!(matches!(error, Error::SeederNotFound(_)));
        let text = r#"seeder name "missing": seeder not found"#;
        assert_eq!(error.to_string(), text);
    }
    for error in [
        runner.run_all().await,
        runner.run("posts").await,
        runner.run_by_tag("demo").await,
    ] {
        let error = error.expect_err("no such dependency");
        assert!(matches!(&error, Error::DependencyNotFound(name) if name == "users"));
        assert_eq!(error.to_string(), r#"dependency "users": seeder not found"#);
    }
    assert!(order.take().is_empty());
}

#[tokio::test]
async fn runs_a_tag_with_dependencies() {
    let (runner, order) = notes(&[
        ("users", &["roles"], &[]),
        ("roles", &[], &[]),
        ("other", &[], &["demos"]),
        ("posts", &["users"], &["demo"]),
        ("tags", &["users"], &["x", "demo"]),
    ]);
    runner.run_by_tag("demo").await.expect("run by tag");
    assert_eq!(order.take(), ["roles", "users", "posts", "tags"]);
    runner.run_by_tag("nothing").await.expect("no error");
    assert!(order.take().is_empty());
}

#[tokio::test]
async fn stops_when_a_seeder_fails() {
    let (runner, order) = notes(&[
        ("a_first", &[], &[]),
        ("b_failing", &[], &[]),
        ("c_last", &[], &[]),
        ("needs", &["b_failing"], &[]),
    ]);
    let error = runner.run_all().await.expect_err("it fails");
    assert_eq!(error.to_string(), r#"seeder "b_failing": seeder failed"#);
    assert!(matches!(error, Error::Seeder { seeder, .. } if seeder == "b_failing"));
    assert_eq!(order.take(), ["a_first"]);
    runner.run("needs").await.expect_err("the dependency fails");
    assert!(order.take().is_empty());
}

/// It can be rolled back, but that fails when its name says so.
struct Undo(Order, bool);

impl Seeder for Undo {
    async fn run(&self, _: &Db) -> Result<()> {
        self.0.add("run");
        Ok(())
    }

    fn depends_on(&self) -> &[&str] {
        &["note"]
    }

    async fn rollback(&self, _: &Db) -> Result<()> {
        self.0.add("rollback");
        if self.1 {
            return Err(Error::other("boom"));
        }
        Ok(())
    }
}

#[tokio::test]
async fn logs_what_it_does() {
    let (log, _guard) = Log::start(tracing::Level::INFO);
    let order = Order::default();
    let mut registry = Registry::new();
    registry.register("note", Note::default()).expect("note");
    registry
        .register("undo", Undo(order.clone(), false))
        .expect("undo");
    registry
        .register("undo_failing", Undo(order.clone(), true))
        .expect("undo_failing");
    let failing = Note {
        fails: true,
        ..Note::default()
    };
    registry.register("x_failing", failing).expect("x_failing");
    let runner = Runner::new(registry, no_database());

    runner.run_by_tag("typo").await.expect("nothing to run");
    runner.run("undo").await.expect("run");
    runner.run("x_failing").await.expect_err("it fails");
    assert_eq!(order.take(), ["run"]);
    // Only this seeder, and not its dependency, which has no rollback.
    runner.rollback("undo").await.expect("rollback");
    assert_eq!(order.take(), ["rollback"]);
    let error = runner.rollback("undo_failing").await.expect_err("boom");
    assert_eq!(error.to_string(), r#"seeder "undo_failing" rollback: boom"#);
    assert!(matches!(error, Error::SeederRollback { .. }));
    let error = runner.rollback("note").await.expect_err("no rollback");
    let text = r#"seeder "note" does not support rollback"#;
    assert_eq!(error.to_string(), text);
    assert!(matches!(error, Error::RollbackNotSupported(name) if name == "note"));

    let expected = [
        "INFO No seeders to run",
        "INFO Running seeder: note",
        "INFO Seeder note completed",
        "INFO Running seeder: undo",
        "INFO Seeder undo completed",
        "INFO Running seeder: x_failing",
        "ERROR Seeder x_failing failed: seeder failed",
        "INFO Rolling back seeder: undo",
        "INFO Seeder undo rolled back",
        "INFO Rolling back seeder: undo_failing",
        "ERROR Seeder undo_failing rollback failed: boom",
        "INFO Rolling back seeder: note",
    ];
    let target = "rustpackx_migration::seeder::runner: ";
    let lines: Vec<_> = log.lines().iter().map(|l| l.replace(target, "")).collect();
    assert_eq!(lines, expected);
}

/// Before it asks for a connection.
#[tokio::test]
async fn checks_the_records() {
    let error = async |records: Vec<Record>| {
        let result = no_database().create_many("users", records).await;
        let error = result.expect_err("the records are wrong");
        assert!(matches!(error, Error::InvalidRecords(_)), "{error}");
        error.to_string()
    };
    assert_eq!(error(vec![]).await, "no records to insert");
    let empty = vec![Record::new(), record! { "a" => 1 }];
    assert_eq!(error(empty).await, "record 0 has no columns");
    let good = record! { "a" => 1, "b" => 2, "c" => 3 };
    let missing = vec![good.clone(), record! { "b" => 1 }];
    let text = "record 1 has mismatched keys; missing: [a, c]";
    assert_eq!(error(missing).await, text);
    let extra = good.clone().with("e", 1).with("d", 1);
    let text = "record 2 has mismatched keys; extra: [d, e]";
    assert_eq!(error(vec![good.clone(), good.clone(), extra]).await, text);
    let both = vec![good.clone(), record! { "a" => 1, "b" => 2, "d" => 3 }];
    let text = "record 1 has mismatched keys; missing: [c]; extra: [d]";
    assert_eq!(error(both).await, text);

    // With good records it does use the connection.
    let result = no_database().create_many("users", [good]).await;
    assert!(matches!(result, Err(Error::Database(_))), "{result:?}");
}

/// Runs in a task of its own, for which a future has to be `Send`.
#[tokio::test]
async fn runs_in_another_task() {
    let (runner, order) = notes(&[("a", &[], &[])]);
    let task = tokio::spawn(async move {
        runner.run_all().await?;
        let users = vec![record! { "a" => 1 }];
        let result = no_database().create_many("users", users).await;
        result.expect_err("no database");
        Ok::<_, Error>(())
    });
    task.await.expect("no panic").expect("run");
    assert_eq!(order.take(), ["a"]);
}

// The seeders of the integration tests of Go. In alphabetical order, they are the other way
// around.
const SUMMARY: &str = "a_summary";
const POSTS: &str = "b_posts";
const USERS: &str = "c_users";

struct Summary(Order);
struct Posts(Order);
struct Users(Order);

/// The email addresses of the users, by id.
async fn emails(db: &Db) -> Result<Vec<(i64, String)>> {
    let sql = "SELECT CAST(id AS CHAR(20)), email FROM users ORDER BY id";
    macro_rules! read {
        ($pool:expr) => {
            query(sql)
                .fetch_all($pool)
                .await?
                .iter()
                .map(|row| (row.get::<String, _>(0), row.get(1)))
                .collect::<Vec<_>>()
        };
    }
    let rows = match (db.postgres(), db.mysql(), db.sqlite()) {
        (Some(pool), ..) => read!(pool),
        (_, Some(pool), _) => read!(pool),
        (.., Some(pool)) => read!(pool),
        _ => unreachable!("it is one of the three"),
    };
    let id = |id: String| id.trim().parse().expect("an id");
    Ok(rows.into_iter().map(|(i, email)| (id(i), email)).collect())
}

impl Seeder for Summary {
    async fn run(&self, db: &Db) -> Result<()> {
        self.0.add(SUMMARY);
        // As many changes as there are rows. SQLx switches `||` on for MySQL.
        let posts = db.execute("UPDATE posts SET title = title || '!'").await?;
        let users = emails(db).await?.len();
        if (users, posts) != (5, 5) {
            let text = format!("ran before its dependencies: {users} users and {posts} posts");
            return Err(Error::other(text));
        }
        Ok(())
    }

    fn depends_on(&self) -> &[&str] {
        &[POSTS, USERS]
    }
}

impl Seeder for Posts {
    async fn run(&self, db: &Db) -> Result<()> {
        self.0.add(POSTS);
        let posts = emails(db)
            .await?
            .into_iter()
            .map(|(id, email)| record! { "user_id" => id, "title" => format!("by {email}") });
        db.create_many("posts", posts).await
    }

    fn depends_on(&self) -> &[&str] {
        &[USERS]
    }
}

impl Seeder for Users {
    async fn run(&self, db: &Db) -> Result<()> {
        self.0.add(USERS);
        let users = (1..=5).map(|number| {
            record! {
                "name" => format!("User {number}"),
                "email" => format!("user{number}@example.com"),
            }
        });
        // Three statements, with 2, 2 and 1 rows.
        db.create_many_in_chunks("users", users, 2).await
    }

    async fn rollback(&self, db: &Db) -> Result<()> {
        db.execute("DELETE FROM users WHERE name LIKE 'User %'")
            .await?;
        Ok(())
    }
}

/// Makes the tables, and a runner with the three seeders.
async fn blog(t: &Server) -> (Runner, Order) {
    let mut m: Migrator = t.migrator();
    register(&mut m, &[CREATE_USERS, CREATE_POSTS]);
    m.up().await.expect("up");

    let order = Order::default();
    let mut registry = Registry::new();
    let registered = [
        registry.register(SUMMARY, Summary(order.clone())),
        registry.register(POSTS, Posts(order.clone())),
        registry.register(USERS, Users(order.clone())),
    ];
    for result in registered {
        result.expect("register");
    }
    (Runner::new(registry, t.pool.clone()), order)
}

async fn runs_all_in_order(t: &mut Server) {
    let (runner, order) = blog(t).await;
    runner.run_all().await.expect("run all");
    assert_eq!(order.take(), [USERS, POSTS, SUMMARY]);

    let names = t.db.texts("SELECT name FROM users ORDER BY id").await;
    // The rows are inserted in their order.
    assert_eq!(names, ["User 1", "User 2", "User 3", "User 4", "User 5"]);
    let sql = "SELECT p.title FROM posts p JOIN users u ON u.id = p.user_id ORDER BY u.email";
    let titles = (1..=5).map(|number| format!("by user{number}@example.com!"));
    assert_eq!(t.db.texts(sql).await, titles.collect::<Vec<_>>());
}

async fn runs_one_with_dependencies(t: &mut Server) {
    let (runner, order) = blog(t).await;
    runner.run(POSTS).await.expect("run");
    assert_eq!(order.take(), [USERS, POSTS]);
    assert_eq!(count(t, "posts").await, 5);

    // Nothing remembers that they ran, and the addresses are unique.
    let error = runner.run(POSTS).await.expect_err("the second time");
    let text = error.to_string();
    let start = r#"seeder "c_users": batch [0:2] failed: "#;
    assert!(text.starts_with(start), "{text}");
}

async fn truncates_a_table(t: &mut Server) {
    let (runner, _) = blog(t).await;
    runner.run_all().await.expect("run all");
    let (log, _guard) = Log::start(tracing::Level::INFO);
    runner.truncate("posts").await.expect("posts");
    assert_eq!(count(t, "posts").await, 0);
    assert_eq!(count(t, "users").await, 5);
    runner.truncate("users").await.expect("users");
    assert_eq!(count(t, "users").await, 0);
    let lines = log.lines();
    assert!(lines[0].ends_with("Table posts truncated"), "{lines:?}");
    assert_eq!(lines.len(), 2, "{lines:?}");

    // The numbers go on.
    runner.run(USERS).await.expect("run again");
    assert_eq!(count(t, "users WHERE id < 6").await, 0);
    assert_eq!(count(t, "users").await, 5);

    let error = runner.truncate("no_such_table").await.expect_err("missing");
    let text = error.to_string();
    let start = r#"truncate table "no_such_table": "#;
    assert!(text.starts_with(start), "{text}");
    assert!(matches!(error, Error::Truncate { table, .. } if table == "no_such_table"));
    assert_eq!(
        log.lines().len(),
        4,
        "the failure is not logged as a success"
    );
}

async fn rolls_back_a_seeder(t: &mut Server) {
    let (runner, order) = blog(t).await;
    runner.run(USERS).await.expect("run");
    let own = record! { "name" => "Ann", "email" => "ann@example.com" };
    t.pool.create_many("users", [own]).await.expect("Ann");
    order.take();
    runner.rollback(USERS).await.expect("rollback");
    assert_eq!(t.db.texts("SELECT name FROM users").await, ["Ann"]);
    assert!(order.take().is_empty(), "it does not run again");
}

/// Go: `TestCreateManyWideTable`. As one statement it has 70,000 values, and as two statements of
/// 500 rows still too many for SQLite.
async fn fills_a_wide_table(t: &mut Server) {
    let columns: Vec<_> = (0..70).map(|number| format!("c{number}")).collect();
    create(t, "wide", |bp| {
        for column in &columns {
            bp.integer(column);
        }
    })
    .await;
    let row = |number: i64| {
        let columns = columns.iter();
        columns.fold(Record::new(), |record, column| record.with(column, number))
    };
    for (size, total) in [(1000, 1000), (0, 2000)] {
        let result = t
            .pool
            .create_many_in_chunks("wide", (0..1000).map(row), size);
        result
            .await
            .unwrap_or_else(|error| panic!("{size}: {error}"));
        assert_eq!(count(t, "wide").await, total);
    }
    let sum = "SELECT CAST(SUM(c69) AS CHAR(20)) FROM wide";
    assert_eq!(t.db.texts(sum).await[0].trim(), "999000");
}

async fn quotes_names(t: &mut Server) {
    const TABLE: &str = "odd\"tab`le's. {}\\";
    let (first, second) = ("col\"umn", "a.b`c'\\ #>> '{}'");
    create(t, TABLE, |bp| {
        bp.id();
        bp.string(first, 50);
        bp.json(second).nullable();
    })
    .await;

    let nothing: Option<&str> = None;
    let odd = "b'c\"d`e\\n\\\nü\u{1F980}";
    let records = [
        record! { first => "a", second => r#"{"x": "'\"\\"}"# },
        record! { first => odd, second => nothing },
    ];
    t.pool.create_many(TABLE, records).await.expect("insert");
    let (table, first, second) = (t.db.name(TABLE), t.db.name(first), t.db.name(second));
    let sql = format!("SELECT {first} FROM {table} WHERE {second} IS NULL");
    assert_eq!(t.db.texts(&sql).await, [odd]);
    let text = if t.kind == Kind::MySql {
        "CHAR"
    } else {
        "TEXT"
    };
    let sql = format!("SELECT CAST({second} AS {text}) FROM {table} WHERE {second} IS NOT NULL");
    assert_eq!(t.db.texts(&sql).await, [r#"{"x": "'\"\\"}"#]);

    let runner = Runner::new(Registry::new(), t.pool.clone());
    runner.truncate(TABLE).await.expect("truncate");
    assert_eq!(count(t, &table).await, 0);
}

/// A normal parameter has a type, and PostgreSQL refuses a text for most of these columns.
async fn writes_every_type(t: &mut Server) {
    create(t, "things", |bp| {
        bp.id();
        bp.uuid("uuid").nullable();
        bp.json("data").nullable();
        bp.decimal("price", 8, 2).nullable();
        bp.date("day").nullable();
        bp.timestamp("time").nullable();
        bp.binary("bytes").nullable();
        bp.boolean("active").nullable();
        bp.float("ratio").nullable();
        bp.big_integer("number").nullable();
        bp.small_int("small").nullable();
        bp.text("note").nullable();
        bp.enum_("status", ["draft", "published"]).nullable();
    })
    .await;

    let uuid = Faker::new(1).uuid();
    let as_text = record! {
        "uuid" => uuid.clone(), "data" => r#"{"a": [1, "b"]}"#, "price" => "19.90",
        "day" => "2026-01-02", "time" => "2026-01-02 03:04:05", "bytes" => "hi",
        "active" => 1, "ratio" => "0.25", "number" => "-5", "small" => "7", "note" => 12,
        "status" => "draft",
    };
    let nothing: Option<i32> = None;
    let mut as_values = record! {
        "uuid" => uuid.as_str(), "data" => "[true]", "price" => 19.99_f32,
        "day" => date!(2026-01-02), "time" => datetime!(2026-01-02 10:04:05 +7),
        "bytes" => vec![0_u8, 0xff, b'"'], "active" => true, "ratio" => 1e-7,
        "number" => i64::MIN, "small" => Some(-7_i8), "note" => "", "status" => "published",
    };
    let empty = [
        "uuid", "data", "price", "day", "time", "bytes", "active", "ratio", "number", "small",
        "note", "status",
    ];
    let empty = empty.iter().fold(Record::new(), |r, c| r.with(*c, nothing));
    if t.kind == Kind::Postgres {
        // It has a decimal and a number for this.
        as_values = as_values.with("ratio", f64::NEG_INFINITY);
    }
    let records = [as_text, as_values, empty];
    t.pool.create_many("things", records).await.expect("insert");

    let ratio = match t.kind {
        Kind::Postgres => "-Infinity",
        Kind::MySql => "0.0000001",
        Kind::Sqlite => "1.0e-07",
    };
    let (price, bytes, time) = match t.kind {
        Kind::Postgres => (
            ["19.90", "19.99"],
            "encode(bytes, 'hex')",
            "time AT TIME ZONE 'UTC'",
        ),
        Kind::MySql => (["19.90", "19.99"], "LOWER(HEX(bytes))", "time"),
        // It keeps a number, and an `f32` is not exact.
        Kind::Sqlite => (
            ["19.9", "19.99"],
            "CASE WHEN bytes IS NOT NULL THEN lower(hex(bytes)) END",
            "time",
        ),
    };
    let price_column = if t.kind == Kind::Sqlite {
        "round(price, 2)"
    } else {
        "price"
    };
    let expected: [(&str, [&str; 2]); 12] = [
        ("uuid", [&uuid, &uuid]),
        ("data", [r#"{"a": [1, "b"]}"#, "[true]"]),
        (price_column, price),
        ("day", ["2026-01-02", "2026-01-02"]),
        (time, ["2026-01-02 03:04:05", "2026-01-02 03:04:05"]),
        (bytes, ["6869", "00ff22"]),
        (
            "active",
            if t.kind == Kind::Postgres {
                ["true", "true"]
            } else {
                ["1", "1"]
            },
        ),
        ("ratio", ["0.25", ratio]),
        ("number", ["-5", "-9223372036854775808"]),
        ("small", ["7", "-7"]),
        ("note", ["12", ""]),
        ("status", ["draft", "published"]),
    ];
    let text = if t.kind == Kind::MySql {
        "CHAR"
    } else {
        "TEXT"
    };
    for (column, values) in expected {
        let sql =
            format!("SELECT COALESCE(CAST({column} AS {text}), 'NULL') FROM things ORDER BY id");
        let found = t.db.texts(&sql).await;
        assert_eq!(found, [values[0], values[1], "NULL"], "{column}");
    }

    // More than an `i64` holds.
    create(t, "large", |bp| _ = bp.big_integer("number").unsigned()).await;
    let result = t
        .pool
        .create_many("large", [record! { "number" => u64::MAX }]);
    let result = result.await;
    if t.kind == Kind::MySql {
        result.expect("insert");
        let numbers = t.db.texts("SELECT CAST(number AS CHAR) FROM large").await;
        assert_eq!(numbers, ["18446744073709551615"]);
    } else {
        assert!(
            matches!(result, Err(Error::CreateMany { .. })),
            "{result:?}"
        );
        let small = record! { "number" => 5_u64 };
        t.pool.create_many("large", [small]).await.expect("insert");
    }
}

async fn fails_in_the_middle(t: &mut Server) {
    let (_, _) = blog(t).await;
    let user = |name: &str| record! { "name" => name, "email" => name };
    // The names of the third statement are too many.
    let names = ["a", "b", "c", "d", "e", "a", "g"];
    let result = t.pool.create_many_in_chunks("users", names.map(user), 2);
    let error = result.await.expect_err("a duplicate");
    let text = error.to_string();
    assert!(text.starts_with("batch [4:6] failed: "), "{text}");
    assert!(matches!(
        error,
        Error::CreateMany {
            start: 4,
            end: 6,
            ..
        }
    ));
    let names = t.db.texts("SELECT name FROM users ORDER BY id").await;
    assert_eq!(names, ["a", "b", "c", "d"], "what came before stays");
}

async fn says_what_is_missing(t: &mut Server) {
    let (_, _) = blog(t).await;
    let result = t.pool.create_many("nothing", [record! { "a" => 1 }]).await;
    let text = result.expect_err("no table").to_string();
    assert!(text.starts_with("batch [0:1] failed: "), "{text}");
    assert!(text.contains("nothing"), "{text}");
    let wrong = record! { "name" => "a", "email" => "a", "colour" => 1 };
    let text = t.pool.create_many("users", [wrong]).await;
    let text = text.expect_err("no column").to_string();
    assert!(text.contains("colour"), "{text}");
    if t.kind == Kind::Postgres {
        // Without the line in the source code of PostgreSQL, which SQLx adds.
        let expected = r#"batch [0:1] failed: column "colour" of relation "users" does not exist"#;
        assert_eq!(text, expected);
    }
    assert_eq!(count(t, "users").await, 0);
}

struct User {
    name: String,
    email: String,
}

impl From<User> for Record {
    fn from(user: User) -> Self {
        record! { "name" => user.name, "email" => user.email }
    }
}

/// More rows than fit in one statement, from a factory.
async fn takes_a_type_of_your_own(t: &mut Server) {
    let (_, _) = blog(t).await;
    let users = Factory::new(|fake| User {
        name: fake.name(),
        email: format!("{}@example.com", fake.uuid()),
    });
    let result = t.pool.create_many("users", users.make_many(1234)).await;
    result.expect("insert");
    assert_eq!(count(t, "users").await, 1234);
}

/// `path` is a type of PostgreSQL too. A table without its schema is the one that is found first.
async fn takes_a_table_named_like_a_type(t: &mut Server) {
    t.db.execute("CREATE SCHEMA other").await;
    t.db.execute("CREATE TABLE other.path (wrong int)").await;
    for table in ["path", "date"] {
        create(t, table, |bp| _ = bp.integer("number")).await;
        let result = t.pool.create_many(table, [record! { "number" => 1 }]);
        result
            .await
            .unwrap_or_else(|error| panic!("{table}: {error}"));
        assert_eq!(count(t, table).await, 1);
    }
}

/// The library makes `JSONB`, but a table can have `JSON`, and values that are not text.
async fn takes_other_json(t: &mut Server) {
    t.db.execute("CREATE TABLE things (a json, b jsonb)").await;
    let nothing: Option<bool> = None;
    let records = [
        record! { "a" => r#"{"z":1, "a":2}"#, "b" => r#""text""# },
        record! { "a" => 1.5, "b" => true },
        record! { "a" => "null", "b" => nothing },
    ];
    t.pool.create_many("things", records).await.expect("insert");
    let sql = "SELECT concat_ws(' ', a::text, b::text, json_typeof(a), jsonb_typeof(b)) \
               FROM things ORDER BY ctid";
    let expected = [
        r#"{"z":1, "a":2} "text" object string"#,
        "1.5 true number boolean",
        "null null",
    ];
    assert_eq!(t.db.texts(sql).await, expected);

    let bad = record! { "a" => "1}, {", "b" => "1" };
    let text = t.pool.create_many("things", [bad]).await;
    let text = text.expect_err("no JSON").to_string();
    assert!(
        text.contains("invalid input syntax for type json"),
        "{text}"
    );
}

/// A cast to `varchar(3)` would cut it off.
async fn refuses_a_text_that_is_too_long(t: &mut Server) {
    create(t, "codes", |bp| _ = bp.string("code", 3)).await;
    let result = t.pool.create_many("codes", [record! { "code" => "abcd" }]);
    let text = result.await.expect_err("too long").to_string();
    assert!(text.contains("value too long"), "{text}");
}
