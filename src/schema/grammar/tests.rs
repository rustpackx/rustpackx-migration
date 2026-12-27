//! Compares all SQL with that of go-migration, which is in tests/golden/go. What is different on
//! purpose is in tests/golden/rust, and PARITY.md says why.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use super::{Grammar, MySqlGrammar, PostgresGrammar, SqliteGrammar};
use crate::Result;
use crate::schema::{Blueprint, ColumnDefinition, IndexDefinition};
use cases::ODD_TABLE;

#[path = "../../../tests/support/cases.rs"]
mod cases;

const GRAMMARS: [(&str, &dyn Grammar); 3] = [
    ("mysql", &MySqlGrammar),
    ("postgres", &PostgresGrammar),
    ("sqlite", &SqliteGrammar),
];

type Results = BTreeMap<String, Value>;

fn read(file: &str) -> Results {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

fn result(compiled: Result<Vec<String>>) -> Value {
    match compiled {
        Ok(sql) => serde_json::json!({ "sql": sql }),
        Err(error) => serde_json::json!({ "sql": [], "error": error.to_string() }),
    }
}

fn for_each_grammar(compile: impl Fn(&dyn Grammar) -> Result<Vec<String>>) -> Value {
    GRAMMARS
        .iter()
        .map(|(name, grammar)| ((*name).to_owned(), result(compile(*grammar))))
        .collect()
}

fn assert_same(ours: &Results, golden: &Results) {
    let names = |results: &Results| results.keys().cloned().collect::<BTreeSet<_>>();
    let (ours_only, golden_only) = (names(ours), names(golden));
    let difference: Vec<_> = ours_only.symmetric_difference(&golden_only).collect();
    assert!(
        difference.is_empty(),
        "only Go or only Rust has these cases: {difference:?}"
    );

    let mut report = String::new();
    for (name, ours) in ours {
        for (database, _) in GRAMMARS {
            let (ours, golden) = (&ours[database], &golden[name][database]);
            if ours != golden {
                report += &format!("\n{name} on {database}\n  Rust {ours}\n  Go   {golden}\n");
            }
        }
    }
    assert!(report.is_empty(), "{report}");
}

#[test]
fn tables_are_the_same_as_in_go() {
    let mut golden = read("go/schema.json");
    for (name, different) in read("rust/schema.json") {
        let before = golden.insert(name.clone(), different.clone());
        assert!(
            before.is_some(),
            "{name} is in tests/golden/rust, but not in tests/golden/go"
        );
        assert_ne!(
            before,
            Some(different),
            "{name} does not have to be in tests/golden/rust"
        );
    }

    let cases = cases::all();
    let ours: Results = cases
        .iter()
        .map(|case| {
            let results = for_each_grammar(|grammar| {
                let mut blueprint = Blueprint::new(case.table);
                (case.define)(&mut blueprint);
                if case.name.starts_with("create/") {
                    grammar.compile_create(&blueprint)
                } else {
                    grammar.compile_alter(&blueprint)
                }
            });
            (case.name.clone(), results)
        })
        .collect();
    assert_eq!(ours.len(), cases.len(), "two cases have the same name");
    assert_same(&ours, &golden);
}

#[test]
fn queries_are_the_same_as_in_go() {
    let mut ours = Results::new();
    let mut add = |name: String, compile: &dyn Fn(&dyn Grammar) -> Vec<String>| {
        ours.insert(name, for_each_grammar(|grammar| Ok(compile(grammar))));
    };
    let some = |sql: Option<&str>| sql.map(str::to_owned).into_iter().collect();

    for (label, name) in [
        ("plain", "users"),
        ("dot", "app.users"),
        ("odd", ODD_TABLE),
        ("backslash", r"a\'b"),
    ] {
        add(format!("quote_identifier/{label}"), &|g| {
            vec![g.quote(name)]
        });
        add(format!("drop/{label}"), &|g| vec![g.compile_drop(name)]);
        add(format!("drop_if_exists/{label}"), &|g| {
            vec![g.compile_drop_if_exists(name)]
        });
        add(format!("rename/{label}"), &|g| {
            vec![g.compile_rename(name, &format!("{name}2"))]
        });
        add(format!("has_table/{label}"), &|g| {
            vec![g.compile_has_table(name)]
        });
        add(format!("has_table_in/{label}"), &|g| {
            vec![g.compile_has_table_in(name, "migrations")]
        });
        add(format!("has_column/{label}"), &|g| {
            vec![g.compile_has_column(name, name)]
        });
        add(format!("tracking_table/{label}"), &|g| {
            vec![g.compile_tracking_table(name)]
        });
        add(format!("drop_view/{label}"), &|g| {
            g.compile_drop_view(name).into_iter().collect()
        });
    }
    for (label, name) in [
        ("three_parts", "db.app.migrations"),
        ("empty_parts", ".app..migrations."),
        ("only_dots", ".."),
    ] {
        add(format!("tracking_table/{label}"), &|g| {
            vec![g.compile_tracking_table(name)]
        });
    }
    add("list_tables".into(), &|g| {
        vec![g.compile_list_tables().to_owned()]
    });
    add("list_views".into(), &|g| some(g.compile_list_views()));
    add("drop_all_tables/two".into(), &|g| {
        g.compile_drop_all_tables(&["users".to_owned(), ODD_TABLE.to_owned()])
    });
    add("drop_all_tables/none".into(), &|g| {
        g.compile_drop_all_tables(&[])
    });
    add("placeholder/1".into(), &|g| vec![g.placeholder(1)]);
    add("placeholder/12".into(), &|g| vec![g.placeholder(12)]);
    add("try_lock".into(), &|g| some(g.compile_try_lock()));
    add("unlock".into(), &|g| some(g.compile_unlock()));

    assert_same(&ours, &read("go/queries.json"));
}
