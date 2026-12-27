//! Runs the SQL of all golden cases, so that it is not only the same as that of Go but also
//! accepted by the databases.

use rustpackx_migration::schema::{Blueprint, ColumnDefinition, IndexDefinition};
use rustpackx_migration::{Error, Result};

#[path = "support/cases.rs"]
mod cases;
mod support;

use cases::{Case, ODD_COLUMN, ODD_TABLE};
use support::{Kind, TestDb};

/// Makes the tables that a case uses, and nothing else.
async fn prepare(db: &mut TestDb, case: &Case) {
    let kind = db.kind();
    let mut schema = db.schema();
    if case.name.contains("foreign") || case.name.ends_with("everything") {
        for table in ["parents", "others"] {
            schema.create(table, |bp| _ = bp.id()).await.expect(table);
        }
    }
    if case.name.starts_with("create/") {
        return;
    }
    let made = match case.table {
        "keyless" => {
            schema
                .create("keyless", |bp| _ = bp.string("name", 20).nullable())
                .await
        }
        "swap" => {
            let define = |bp: &mut Blueprint| {
                bp.integer("old_id").primary();
                bp.string("name", 20).nullable();
            };
            schema.create("swap", define).await
        }
        "places" => {
            let position = if kind == Kind::MySql {
                "POINT NOT NULL SRID 0"
            } else {
                "POINT"
            };
            schema
                .raw_exec(&format!("CREATE TABLE places (position {position})"))
                .await
        }
        ODD_TABLE => {
            schema
                .create(ODD_TABLE, |bp| _ = bp.string(ODD_COLUMN, 50))
                .await
        }
        "items" => {
            schema
                .drop_if_exists("parents")
                .await
                .expect("drop parents");
            schema
                .create("parents", |bp| _ = bp.id())
                .await
                .expect("parents");
            let define = |bp: &mut Blueprint| {
                bp.id();
                bp.string("title", 100);
                bp.string("subtitle", 100).nullable();
                bp.text("body").nullable();
                bp.string("code", 20).nullable();
                bp.big_integer("parent_id").unsigned().nullable();
                bp.big_integer("free_id").unsigned().nullable();
                bp.index(["code"]);
                bp.foreign("parent_id").references("id").on("parents");
            };
            schema.create("items", define).await
        }
        other => panic!("no table {other}"),
    };
    made.unwrap_or_else(|error| panic!("{}: {error}", case.name));
}

async fn run(db: &mut TestDb, case: &Case) -> Result<()> {
    let mut schema = db.schema();
    if case.name.starts_with("create/") {
        schema.create(case.table, |bp| (case.define)(bp)).await
    } else {
        schema.alter(case.table, |bp| (case.define)(bp)).await
    }
}

/// The message when the database refuses a case, because it asks for something that the database
/// does not have. Go makes the same SQL for these cases.
fn refusal(kind: Kind, name: &str) -> Option<&'static str> {
    if kind == Kind::Sqlite {
        return None; // What SQLite does not have is an error before anything runs.
    }
    let is_mysql = kind == Kind::MySql;
    let parts: Vec<_> = name.split('/').collect();
    match parts[1..] {
        // There is no column type for a spatial index. The case "spatial_column" has one.
        ["spatial_index", "spatial_column"] => None,
        ["spatial_index", "two"] if is_mysql => Some("Too many key parts specified"),
        ["spatial_index", _] if is_mysql => Some("may only contain a geometrical type column"),
        ["spatial_index", _] => Some("has no default operator class"),

        ["foreign", "two_on_one_column"] if is_mysql => Some("Duplicate foreign key constraint"),
        ["foreign", "two_on_one_column"] => Some("already exists"),
        [
            "foreign",
            "to_part_of_a_unique_index" | "to_an_index_of_itself",
        ] if is_mysql => Some("Missing unique key"),
        [
            "foreign",
            "to_part_of_a_unique_index" | "to_an_index_of_itself",
        ] => Some("no unique constraint matching"),

        ["column", column, modifiers] if is_mysql => {
            let is_key = modifiers.contains("primary") || modifiers.contains("unique");
            match column {
                "text" | "medium_text" | "long_text" | "binary" if is_key => {
                    Some("without a key length")
                }
                "json" if is_key => Some("supports indexing only via generated columns"),
                "tiny_int" | "small_int" | "integer" | "big_integer"
                    if modifiers == "auto_increment" =>
                {
                    Some("it must be defined as a key")
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Runs one of `parts` equal parts of the cases, and returns what was not as expected.
async fn check(kind: Kind, part: usize, parts: usize) -> String {
    let mut db = TestDb::new(kind, &format!("golden_{part}")).await;
    let mut report = String::new();
    for case in cases::all().iter().skip(part).step_by(parts) {
        if kind == Kind::MySql {
            // MySQL cannot undo a change of a table, so start again.
            let tables = [
                "items", "keyless", "swap", "places", "others", "parents", ODD_TABLE,
            ]
            .map(|table| db.name(table))
            .join(", ");
            db.execute(&format!("DROP TABLE IF EXISTS {tables}")).await;
        } else {
            db.execute("BEGIN").await;
        }
        prepare(&mut db, case).await;
        let result = run(&mut db, case).await;
        match (result, refusal(kind, &case.name)) {
            // Compared with Go in src/schema/grammar/tests.rs.
            (Ok(()) | Err(Error::InvalidSchema(_)), None) => {}
            (Err(error), Some(expected)) if error.to_string().contains(expected) => {}
            (result, expected) => {
                report += &format!("{}: {result:?}, expected {expected:?}\n", case.name);
            }
        }
        if kind != Kind::MySql {
            db.execute("ROLLBACK").await;
        }
    }
    report
}

/// Runs all cases on several connections, because the servers need most of the time to answer.
async fn check_all(kind: Kind) {
    const PARTS: usize = 6;
    let parts: Vec<_> = (0..PARTS)
        .map(|part| tokio::spawn(check(kind, part, PARTS)))
        .collect();
    let mut report = String::new();
    for part in parts {
        report += &part.await.expect("a part of the cases");
    }
    assert!(report.is_empty(), "\n{report}");
}

#[tokio::test(flavor = "multi_thread")]
async fn postgres() {
    check_all(Kind::Postgres).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn mysql() {
    check_all(Kind::MySql).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sqlite() {
    check_all(Kind::Sqlite).await;
}
