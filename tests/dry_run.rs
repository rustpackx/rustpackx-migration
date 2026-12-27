//! Compares what a dry-run writes with what that of Go writes, letter by letter.
//! `tools/golden/dry_run.go` has the same migrations.

mod support;

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use rustpackx_migration::{Error, Migrator};
use support::Kind;
use support::server::Server;

on_own_database!(postgres Postgres, mysql MySql, sqlite Sqlite: { writes_the_same_as_go });

const CREATE_USERS: &str = "20260101000000_create_users";
const CREATE_POSTS: &str = "2026_01_02_000000_0001_create_posts";
const ADD_PHONE: &str = "20260103000000_add_phone";

migration!(
    CreateUsers,
    |s| s
        .create("users", |bp| {
            bp.id();
            bp.string("name", 100);
            bp.string("email", 191).unique();
            bp.index(["name"]);
        })
        .await,
    |s| s.drop("users").await
);

migration!(
    CreatePosts,
    |s| s
        .create("posts", |bp| {
            bp.id();
            bp.big_integer("user_id").unsigned();
            bp.foreign("user_id")
                .references("id")
                .on("users")
                .on_delete_action("CASCADE");
        })
        .await,
    |s| s.drop_if_exists("posts").await
);

// It asks the database something, which a dry-run answers with no.
migration!(
    AddPhone,
    |s| {
        if s.has_column("users", "phone").await? {
            return Ok(());
        }
        if s.has_table("users").await? {
            return Err(Error::other("a dry-run looked at the database"));
        }
        s.alter("users", |bp| _ = bp.string("phone", 20).nullable())
            .await?;
        s.raw_exec("UPDATE users SET phone = '-'").await
    },
    |s| s.alter("users", |bp| bp.drop_column("phone")).await
);

#[derive(Clone, Default)]
struct Output(Arc<Mutex<Vec<u8>>>);

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("no panic").write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn register(m: &mut Migrator) {
    m.register(CREATE_USERS, CreateUsers).expect(CREATE_USERS);
    m.register(CREATE_POSTS, CreatePosts).expect(CREATE_POSTS);
    m.register(ADD_PHONE, AddPhone).expect(ADD_PHONE);
}

async fn writes_the_same_as_go(t: &mut Server) {
    // The state that `fakeDatabase` in Go pretends to have. SQLite lists the tables in the order
    // in which they were made.
    t.migrator().install().await.expect("install");
    for sql in [
        "CREATE TABLE posts (id INTEGER)",
        "CREATE TABLE users (id INTEGER, name TEXT)",
        "CREATE VIEW active_users AS SELECT id FROM users",
    ] {
        t.db.execute(sql).await;
    }
    for (name, batch) in [(CREATE_USERS, 1), (CREATE_POSTS, 2)] {
        t.db.execute(&format!(
            "INSERT INTO migrations (migration, batch) VALUES ('{name}', {batch})"
        ))
        .await;
    }

    let golden = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/go/dry_run.json");
    let golden = std::fs::read_to_string(golden).expect(golden);
    let golden: BTreeMap<String, BTreeMap<String, String>> =
        serde_json::from_str(&golden).expect("the golden file");
    let database = match t.kind {
        Kind::Postgres => "postgres",
        Kind::MySql => "mysql",
        Kind::Sqlite => "sqlite",
    };
    let cases = [
        "up",
        "rollback/0",
        "rollback/2",
        "reset",
        "refresh",
        "fresh",
        "fresh/qualified",
    ];
    assert!(golden.keys().all(|case| cases.contains(&case.as_str())));
    for case in cases {
        let output = Output::default();
        let mut m = t.migrator().with_dry_run(output.clone());
        if case == "fresh/qualified" {
            // There the tracking table is not among the tables of the database. It is the last
            // case, because the others need the rows in that table.
            t.db.execute("DROP TABLE migrations").await;
            m = m.with_table_name("app.migrations");
        }
        register(&mut m);
        let result = match case {
            "up" => m.up().await,
            "rollback/0" => m.rollback(0).await,
            "rollback/2" => m.rollback(2).await,
            "reset" => m.reset().await,
            "refresh" => m.refresh().await,
            _ => m.fresh().await,
        };
        result.expect(case);
        let ours = String::from_utf8(output.0.lock().expect("no panic").clone());
        assert_eq!(ours.expect("a text"), golden[case][database], "{case}");
    }
}

/// A dry-run that cannot write is an error. Go ignores it.
#[tokio::test]
async fn output_that_fails() {
    struct Full;
    impl Write for Full {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::StorageFull.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let t = Server::new(Kind::Sqlite, "output_that_fails").await;
    let m = t.migrator().with_dry_run(Full);
    let error = m.install().await.expect_err("the disk is full");
    assert!(matches!(error, Error::DryRun(_)), "{error:?}");
}

/// A mistake in a table is found without a database. Nothing went wrong in SQL, so there is none
/// in the error.
#[tokio::test]
async fn mistake_in_a_table() {
    migration!(
        NoColumns,
        |s| {
            s.raw_exec("SELECT 1").await?;
            s.create("empty", |_| {}).await
        },
        |_s| Ok(())
    );
    let t = Server::new(Kind::Sqlite, "mistake_in_a_table").await;
    for dry_run in [true, false] {
        let mut m = t.migrator();
        if dry_run {
            m.install().await.expect("install");
            m = m.with_dry_run(io::sink());
        }
        m.register("20260101000000_empty", NoColumns).expect("name");
        match m.up().await {
            Err(Error::Migration(error)) => {
                assert!(matches!(error.cause, Error::InvalidSchema(_)), "{error:?}");
                assert_eq!(error.sql, None);
            }
            other => panic!("{other:?}"),
        }
    }
}
