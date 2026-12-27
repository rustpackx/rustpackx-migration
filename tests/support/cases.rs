//! The tables of the golden files. tools/golden/main.go makes the same ones in Go, with the same
//! names; change them together.
//!
//! Two tests use this: src/schema/grammar/tests.rs compares the SQL with that of Go, and
//! tests/golden_on_databases.rs runs it.

use super::{Blueprint, ColumnDefinition, IndexDefinition};

pub struct Case {
    /// Starts with `create/` or `alter/`.
    pub name: String,
    pub table: &'static str,
    pub define: Box<dyn Fn(&mut Blueprint) + Send + Sync>,
}

/// The names that contain every quote character of the databases.
pub const ODD_TABLE: &str = "odd\"tab`le's";
pub const ODD_COLUMN: &str = "we\"ird col`'s";
pub const ODD_OTHER: &str = "an\"other`'s";

pub fn all() -> Vec<Case> {
    let mut cases = Cases(Vec::new());
    column_types(&mut cases);
    defaults(&mut cases);
    #[cfg(feature = "time")]
    default_times(&mut cases);
    tables(&mut cases);
    indexes(&mut cases);
    foreign_keys(&mut cases);
    alters(&mut cases);
    cases.0
}

struct Cases(Vec<Case>);

impl Cases {
    fn create(
        &mut self,
        name: impl AsRef<str>,
        table: &'static str,
        define: impl Fn(&mut Blueprint) + Send + Sync + 'static,
    ) {
        let name = format!("create/{}", name.as_ref());
        self.0.push(Case {
            name,
            table,
            define: Box::new(define),
        });
    }

    fn alter(
        &mut self,
        name: impl AsRef<str>,
        table: &'static str,
        define: impl Fn(&mut Blueprint) + Send + Sync + 'static,
    ) {
        let name = format!("alter/{}", name.as_ref());
        self.0.push(Case {
            name,
            table,
            define: Box::new(define),
        });
    }

    /// A case for a new table, and one for a table that exists.
    fn both(
        &mut self,
        name: impl AsRef<str>,
        create_table: &'static str,
        alter_table: &'static str,
        define: impl Fn(&mut Blueprint) + Clone + Send + Sync + 'static,
    ) {
        self.create(&name, create_table, define.clone());
        self.alter(&name, alter_table, define);
    }
}

/// Every column type with every modifier.
fn column_types(cases: &mut Cases) {
    const UUID: &str = "6f1ed002-ab5d-42b1-8f5e-0a1b2c3d4e5f";
    const RAW_UUID: &str = "'6f1ed002-ab5d-42b1-8f5e-0a1b2c3d4e5f'";

    type Add = fn(&mut Blueprint) -> &mut ColumnDefinition;
    type SetDefault = fn(&mut ColumnDefinition);
    let columns: [(&str, Add, SetDefault, &str); 21] = [
        (
            "string",
            |bp| bp.string("c", 100),
            |c| {
                c.default("x");
            },
            "'raw'",
        ),
        (
            "string_without_length",
            |bp| bp.string("c", 0),
            |c| {
                c.default("x");
            },
            "'raw'",
        ),
        (
            "char",
            |bp| bp.char("c", 10),
            |c| {
                c.default("x");
            },
            "'raw'",
        ),
        (
            "char_without_length",
            |bp| bp.char("c", 0),
            |c| {
                c.default("x");
            },
            "'raw'",
        ),
        (
            "text",
            |bp| bp.text("c"),
            |c| {
                c.default("x");
            },
            "('raw')",
        ),
        (
            "medium_text",
            |bp| bp.medium_text("c"),
            |c| {
                c.default("x");
            },
            "('raw')",
        ),
        (
            "long_text",
            |bp| bp.long_text("c"),
            |c| {
                c.default("x");
            },
            "('raw')",
        ),
        (
            "tiny_int",
            |bp| bp.tiny_int("c"),
            |c| {
                c.default(1);
            },
            "(1 + 1)",
        ),
        (
            "small_int",
            |bp| bp.small_int("c"),
            |c| {
                c.default(1);
            },
            "(1 + 1)",
        ),
        (
            "integer",
            |bp| bp.integer("c"),
            |c| {
                c.default(1);
            },
            "(1 + 1)",
        ),
        (
            "big_integer",
            |bp| bp.big_integer("c"),
            |c| {
                c.default(1);
            },
            "(1 + 1)",
        ),
        (
            "decimal",
            |bp| bp.decimal("c", 8, 2),
            |c| {
                c.default(1.5);
            },
            "(1 + 1)",
        ),
        (
            "decimal_without_precision",
            |bp| bp.decimal("c", 0, 0),
            |c| {
                c.default(1.5);
            },
            "(1 + 1)",
        ),
        (
            "float",
            |bp| bp.float("c"),
            |c| {
                c.default(1.5);
            },
            "(1 + 1)",
        ),
        (
            "boolean",
            |bp| bp.boolean("c"),
            |c| {
                c.default(true);
            },
            "FALSE",
        ),
        (
            "date",
            |bp| bp.date("c"),
            |c| {
                c.default("2026-01-02");
            },
            "('2026-01-02')",
        ),
        (
            "timestamp",
            |bp| bp.timestamp("c"),
            |c| {
                c.default("2026-01-02 03:04:05");
            },
            "CURRENT_TIMESTAMP",
        ),
        (
            "uuid",
            |bp| bp.uuid("c"),
            |c| {
                c.default(UUID);
            },
            RAW_UUID,
        ),
        (
            "json",
            |bp| bp.json("c"),
            |c| {
                c.default(r#"{"a":1}"#);
            },
            "('{}')",
        ),
        (
            "binary",
            |bp| bp.binary("c"),
            |c| {
                c.default("x");
            },
            "('raw')",
        ),
        (
            "enum",
            |bp| bp.enum_("c", ["a", "it's"]),
            |c| {
                c.default("a");
            },
            "'a'",
        ),
    ];
    let combinations = [
        "plain",
        "nullable",
        "default",
        "default_raw",
        "primary",
        "unique",
        "unsigned",
        "auto_increment",
        "nullable+default",
        "nullable+unique",
        "nullable+default+unique",
        "auto_increment+primary",
        "unsigned+auto_increment+primary",
    ];
    for (column, add, set_default, raw) in columns {
        for combination in combinations {
            let name = format!("column/{column}/{combination}");
            cases.both(name, "items", "keyless", move |bp| {
                let column = add(bp);
                for modifier in combination.split('+') {
                    match modifier {
                        "plain" => {}
                        "nullable" => {
                            column.nullable();
                        }
                        "default" => set_default(column),
                        "default_raw" => {
                            column.default_raw(raw);
                        }
                        "primary" => {
                            column.primary();
                        }
                        "unique" => {
                            column.unique();
                        }
                        "unsigned" => {
                            column.unsigned();
                        }
                        "auto_increment" => {
                            column.auto_increment();
                        }
                        _ => unreachable!("{modifier}"),
                    }
                }
            });
        }
    }
}

/// The values that `default` accepts.
fn defaults(cases: &mut Cases) {
    for (name, text) in [
        ("empty", ""),
        ("quotes", "it's \"a\" `test`"),
        ("backslash", r"C:\temp\it's\"),
        ("backslash_end", r"\"),
        ("unicode", "héllo ✓"),
    ] {
        cases.create(format!("default/text/{name}"), "items", move |bp| {
            bp.string("c", 50).default(text);
        });
        cases.create(format!("default/long_text/{name}"), "items", move |bp| {
            bp.text("c").default(text.to_owned());
        });
    }

    type SetDefault = fn(&mut ColumnDefinition);
    let numbers: [(&str, SetDefault); 21] = [
        ("zero", |c| {
            c.default(0);
        }),
        ("negative", |c| {
            c.default(-42);
        }),
        ("int8", |c| {
            c.default(i8::MIN);
        }),
        ("uint8", |c| {
            c.default(u8::MAX);
        }),
        ("int16", |c| {
            c.default(i16::MIN);
        }),
        ("uint16", |c| {
            c.default(u16::MAX);
        }),
        ("int64_min", |c| {
            c.default(i64::MIN);
        }),
        ("uint32", |c| {
            c.default(u32::MAX);
        }),
        ("uint64_max", |c| {
            c.default(u64::MAX);
        }),
        ("float", |c| {
            c.default(0.1);
        }),
        ("float32", |c| {
            c.default(0.1_f32);
        }),
        ("float_whole", |c| {
            c.default(2.0);
        }),
        ("float_zero", |c| {
            c.default(0.0);
        }),
        ("float_negative", |c| {
            c.default(-1.25);
        }),
        ("float_100000", |c| {
            c.default(100_000.0);
        }),
        ("float_million", |c| {
            c.default(1_000_000.0);
        }),
        ("float_large", |c| {
            c.default(123_456_789.5);
        }),
        ("float32_large", |c| {
            c.default(16_777_216_f32);
        }),
        ("float_huge", |c| {
            c.default(1e100);
        }),
        ("float_small", |c| {
            c.default(0.0001);
        }),
        ("float_very_small", |c| {
            c.default(0.00001234);
        }),
    ];
    for (name, set_default) in numbers {
        cases.create(format!("default/number/{name}"), "items", move |bp| {
            set_default(bp.float("c"));
        });
    }

    cases.create("default/false", "items", |bp| {
        bp.boolean("c").default(false);
    });
    cases.create("default/null", "items", |bp| {
        bp.string("c", 50).nullable().default(None::<&str>);
    });
    cases.create("default/empty_raw", "items", |bp| {
        bp.string("c", 50).default_raw("");
    });
    cases.create("default/empty_raw_keeps_default", "items", |bp| {
        bp.string("c", 50).default("x").default_raw("");
    });
    cases.create("default/last_wins", "items", |bp| {
        bp.integer("c").default(1).default_raw("(1 + 1)").default(3);
    });
}

#[cfg(feature = "time")]
fn default_times(cases: &mut Cases) {
    use time::macros::datetime;

    for (name, value) in [
        ("utc", datetime!(2026-01-02 03:04:05 UTC)),
        ("fraction", datetime!(2026-01-02 03:04:05.6 +7)),
        (
            "microseconds",
            datetime!(2026-01-02 03:04:05.123_456_789 -5),
        ),
        (
            "nanoseconds",
            datetime!(2026-01-02 03:04:05.000_000_999 UTC),
        ),
    ] {
        cases.create(
            format!("default/time/timestamp/{name}"),
            "items",
            move |bp| {
                bp.timestamp("c").default(value);
            },
        );
        cases.create(format!("default/time/date/{name}"), "items", move |bp| {
            bp.date("c").default(value);
        });
    }
}

/// Whole tables.
fn tables(cases: &mut Cases) {
    cases.create("table/no_columns", "items", |_| {});
    cases.create("table/only_an_index", "items", |bp| {
        bp.index(["c"]);
    });
    cases.create("table/helpers", "items", |bp| {
        bp.id();
        bp.timestamps();
        bp.soft_deletes();
    });
    cases.create("table/users", "items", |bp| {
        bp.id();
        bp.string("name", 255);
        bp.string("email", 255).unique();
        bp.boolean("active").default(true);
        bp.timestamps();
    });
    cases.create("table/composite_primary", "items", |bp| {
        bp.big_integer("a").primary();
        bp.big_integer("b").primary();
        bp.string("name", 20);
    });
    cases.create("table/everything", "items", |bp| {
        bp.id();
        bp.big_integer("parent_id").unsigned().nullable();
        bp.string("title", 200);
        bp.string("slug", 200);
        bp.decimal("price", 10, 2).unsigned().default(0);
        bp.enum_("status", ["draft", "published"]).default("draft");
        bp.json("meta").nullable();
        bp.timestamps();
        bp.soft_deletes();
        bp.index(["status", "price"]);
        bp.unique_index(["slug"]);
        bp.foreign("parent_id")
            .references("id")
            .on("parents")
            .on_delete_action("SET NULL")
            .on_update_action("CASCADE");
    });
    cases.create("table/odd_names", ODD_TABLE, |bp| {
        bp.id();
        bp.string(ODD_COLUMN, 50).unique();
        bp.enum_(ODD_OTHER, [r"App\User", "it's", r"end\"])
            .default(r"end\");
        bp.index([ODD_COLUMN]);
        bp.unique_index([ODD_COLUMN, ODD_OTHER]);
    });
    cases.both("enum/without_values", "items", "keyless", |bp| {
        bp.enum_("c", [] as [&str; 0]);
    });
    cases.both("enum/one_value", "items", "keyless", |bp| {
        bp.enum_("c", ["a"]);
    });
}

/// Every kind of index, in a new table and in one that has the columns already.
fn indexes(cases: &mut Cases) {
    type Add = for<'a> fn(&'a mut Blueprint, &[&str]) -> &'a mut IndexDefinition;
    let kinds: [(&str, Add); 4] = [
        ("index", |bp, columns| bp.index(columns.iter().copied())),
        ("unique_index", |bp, columns| {
            bp.unique_index(columns.iter().copied())
        }),
        ("fulltext_index", |bp, columns| {
            bp.fulltext_index(columns.iter().copied())
        }),
        ("spatial_index", |bp, columns| {
            bp.spatial_index(columns.iter().copied())
        }),
    ];
    for (kind, add) in kinds {
        for name in ["one", "two", "named", "empty_name"] {
            let define = move |bp: &mut Blueprint| match name {
                "one" => {
                    add(bp, &["title"]);
                }
                "two" => {
                    add(bp, &["title", "subtitle"]);
                }
                "named" => {
                    add(bp, &["title"]).named("my_index");
                }
                _ => {
                    add(bp, &["title"]).named("");
                }
            };
            cases.create(format!("{kind}/{name}"), "items", move |bp| {
                bp.string("title", 100);
                bp.string("subtitle", 100).nullable();
                define(bp);
            });
            cases.alter(format!("{kind}/{name}"), "items", define);
        }
    }
    cases.alter("spatial_index/spatial_column", "places", |bp| {
        bp.spatial_index(["position"]);
    });
    cases.create("several_indexes", "items", |bp| {
        bp.id();
        bp.string("title", 100);
        bp.string("subtitle", 100);
        bp.index(["title"]);
        bp.unique_index(["subtitle"]);
        bp.index(["subtitle", "title"]);
    });
}

fn foreign_keys(cases: &mut Cases) {
    type Add = fn(&mut Blueprint);
    let keys: [(&str, Add); 6] = [
        ("plain", |bp| {
            bp.foreign("other_id").references("id").on("parents");
        }),
        ("on_delete", |bp| {
            bp.foreign("other_id")
                .references("id")
                .on("parents")
                .on_delete_action("CASCADE");
        }),
        ("on_update", |bp| {
            bp.foreign("other_id")
                .references("id")
                .on("parents")
                .on_update_action("CASCADE");
        }),
        ("both_actions", |bp| {
            bp.foreign("other_id")
                .references("id")
                .on("parents")
                .on_delete_action("SET NULL")
                .on_update_action("RESTRICT");
        }),
        ("without_on", |bp| {
            bp.foreign("other_id").references("id");
        }),
        ("without_references", |bp| {
            bp.foreign("other_id").on("parents");
        }),
    ];
    for (name, add) in keys {
        cases.both(format!("foreign/{name}"), "items", "keyless", move |bp| {
            bp.big_integer("other_id").unsigned().nullable();
            add(bp);
        });
    }
    cases.create("foreign/to_itself", "items", |bp| {
        bp.id();
        bp.big_integer("other_id").unsigned().nullable();
        bp.foreign("other_id").references("id").on("items");
    });
    cases.create("foreign/to_a_unique_index_of_itself", "items", |bp| {
        bp.id();
        bp.string("code", 20);
        bp.string("parent_code", 20).nullable();
        bp.big_integer("root_id").unsigned().nullable();
        bp.unique_index(["code"]);
        bp.foreign("parent_code").references("code").on("items");
        bp.foreign("root_id").references("id").on("items");
    });
    // These two reference nothing unique, so the databases refuse them.
    cases.create("foreign/to_part_of_a_unique_index", "items", |bp| {
        bp.string("title", 20);
        bp.string("code", 20);
        bp.string("parent_code", 20).nullable();
        bp.unique_index(["title", "code"]);
        bp.foreign("parent_code").references("code").on("items");
    });
    cases.create("foreign/to_an_index_of_itself", "items", |bp| {
        bp.string("code", 20);
        bp.string("parent_code", 20).nullable();
        bp.index(["code"]);
        bp.foreign("parent_code").references("code").on("items");
    });
    cases.alter("foreign/on_an_existing_column", "items", |bp| {
        bp.string("note", 20).nullable();
        bp.foreign("free_id").references("id").on("parents");
    });
    cases.alter("foreign/two_on_one_column", "keyless", |bp| {
        bp.big_integer("other_id").unsigned().nullable();
        bp.foreign("other_id").references("id").on("parents");
        bp.foreign("other_id")
            .references("id")
            .on("others")
            .on_delete_action("CASCADE");
    });
}

/// The commands of `alter`. They use the columns, the index and the foreign key of the table
/// `items` that tests/golden_on_databases.rs makes first.
fn alters(cases: &mut Cases) {
    cases.alter("nothing", "items", |_| {});
    cases.alter("drop_column", "items", |bp| bp.drop_column("body"));
    cases.alter("rename_column", "items", |bp| {
        bp.rename_column("body", "content")
    });
    cases.alter("drop_index", "items", |bp| bp.drop_index("idx_items_code"));
    cases.alter("drop_foreign", "items", |bp| {
        bp.drop_foreign("fk_items_parent_id")
    });
    cases.alter("drop_foreign_and_its_column", "items", |bp| {
        bp.drop_foreign("fk_items_parent_id");
        bp.drop_column("parent_id");
    });
    cases.alter("everything", "items", |bp| {
        bp.string("phone", 20).nullable();
        bp.rename_column("body", "content");
        bp.drop_index("idx_items_code");
        bp.drop_column("code");
        bp.integer("score").default(0);
        bp.index(["phone", "score"]);
        bp.unique_index(["title"]);
        bp.big_integer("other_id").unsigned().nullable();
        bp.foreign("other_id").references("id").on("parents");
    });
    cases.alter("reuse_a_dropped_name", "items", |bp| {
        bp.drop_column("body");
        bp.integer("body").nullable();
        bp.text("extra").nullable();
    });
    cases.alter("reuse_a_renamed_name", "items", |bp| {
        bp.rename_column("body", "old_body");
        bp.text("body").nullable();
    });
    cases.alter("add_then_rename", "items", |bp| {
        bp.text("extra").nullable();
        bp.rename_column("extra", "more");
    });
    cases.alter("index_with_the_name_of_a_column", "items", |bp| {
        bp.drop_index("idx_items_code");
        bp.text("idx_items_code").nullable();
    });
    cases.alter("id", "keyless", |bp| {
        bp.id();
    });
    cases.alter("id_and_a_column", "keyless", |bp| {
        bp.string("extra", 10).nullable();
        bp.id();
    });
    cases.alter("replace_the_primary_key", "swap", |bp| {
        bp.string("extra", 10).nullable();
        bp.drop_column("old_id");
        bp.id();
    });
    cases.alter("replace_by_a_composite_primary_key", "swap", |bp| {
        bp.drop_column("old_id");
        bp.big_integer("a").primary();
        bp.big_integer("b").primary();
    });
    cases.alter("unique_column_and_its_index", "items", |bp| {
        bp.string("slug", 100).nullable().unique();
        bp.unique_index(["slug"]);
    });
    cases.alter("unique_column_and_another_index", "items", |bp| {
        bp.string("slug", 100).nullable().unique();
        bp.index(["title"]);
    });
    cases.alter("odd_names", ODD_TABLE, |bp| {
        bp.string(ODD_OTHER, 50).nullable().unique();
        bp.rename_column(ODD_COLUMN, format!("{ODD_COLUMN}2"));
        bp.index([ODD_OTHER]);
    });
}
