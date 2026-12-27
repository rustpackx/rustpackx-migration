//! What the tables do in the real databases. Most of these tests come from tests/integration of
//! go-migration; PARITY.md says which.

mod support;

use rustpackx_migration::schema::Dialect;
use rustpackx_migration::{Error, Result, Schema};
use support::{Kind, TestDb};
use time::macros::datetime;

on_every_database!(
    a_failed_statement_stops_the_rest,
    alter_adds_a_primary_key,
    alter_adds_foreign_keys_and_unique_columns,
    alter_reuses_a_column_name,
    an_invalid_definition_changes_nothing,
    default_values,
    dialect,
    has_table_and_has_column,
    names_with_quotes,
    raw_exec_runs_several_statements,
    rename_and_drop,
    rollback,
    texts_with_backslashes,
    unique_index,
);

fn invalid_schema(result: Result<()>) -> String {
    match result {
        Err(Error::InvalidSchema(message)) => message,
        other => panic!("expected an invalid schema, got {other:?}"),
    }
}

async fn dialect(db: &mut TestDb) {
    let expected = match db.kind() {
        Kind::Postgres => Dialect::Postgres,
        Kind::MySql => Dialect::MySql,
        Kind::Sqlite => Dialect::Sqlite,
    };
    assert_eq!(db.schema().dialect(), expected);
}

async fn has_table_and_has_column(db: &mut TestDb) {
    let mut schema = db.schema();
    assert!(!schema.has_table("users").await.expect("no table yet"));
    assert!(
        !schema
            .has_column("users", "email")
            .await
            .expect("no column yet")
    );
    schema
        .create("users", |bp| _ = bp.string("email", 255))
        .await
        .expect("create");
    assert!(schema.has_table("users").await.expect("a table"));
    assert!(!schema.has_table("user").await.expect("another name"));
    assert!(schema.has_column("users", "email").await.expect("a column"));
    assert!(
        !schema
            .has_column("users", "name")
            .await
            .expect("another column")
    );
}

async fn rename_and_drop(db: &mut TestDb) {
    let mut schema = db.schema();
    schema
        .create("old", |bp| _ = bp.id())
        .await
        .expect("create");
    schema.rename("old", "new").await.expect("rename");
    assert!(!schema.has_table("old").await.expect("the old name"));
    assert!(schema.has_table("new").await.expect("the new name"));

    schema.drop("new").await.expect("drop");
    assert!(!schema.has_table("new").await.expect("after the drop"));
    let error = schema.drop("new").await.expect_err("it is gone already");
    assert!(matches!(error, Error::Database(_)), "{error:?}");
    schema
        .drop_if_exists("new")
        .await
        .expect("drop_if_exists without a table");

    schema
        .create("new", |bp| _ = bp.id())
        .await
        .expect("create again");
    schema.drop_if_exists("new").await.expect("drop_if_exists");
    assert!(!schema.has_table("new").await.expect("after drop_if_exists"));
}

async fn an_invalid_definition_changes_nothing(db: &mut TestDb) {
    let mut schema = db.schema();
    let message = invalid_schema(schema.create("users", |_| {}).await);
    assert_eq!(message, r#"table "users": no columns defined"#);
    assert!(!schema.has_table("users").await.expect("no table"));

    schema
        .create("users", |bp| _ = bp.id())
        .await
        .expect("create");
    let message = invalid_schema(
        schema
            .alter("users", |bp| {
                bp.string("name", 20).nullable();
                bp.enum_("status", [] as [&str; 0]);
            })
            .await,
    );
    assert!(
        message.contains("enum column requires at least one allowed value"),
        "{message}"
    );
    assert_eq!(db.columns("users").await, ["id"]);
}

async fn a_failed_statement_stops_the_rest(db: &mut TestDb) {
    let mut schema = db.schema();
    schema
        .create("users", |bp| _ = bp.string("name", 20))
        .await
        .expect("create");
    let result = schema
        .alter("users", |bp| {
            bp.string("phone", 20).nullable();
            bp.drop_column("missing");
            bp.index(["name"]);
        })
        .await;
    assert!(matches!(result, Err(Error::Database(_))), "{result:?}");
    assert_eq!(
        db.columns("users").await,
        ["name", "phone"],
        "the statement before it has run"
    );
    assert!(
        !db.has_index("users", "idx_users_name").await,
        "the statement after it has run"
    );
}

/// PostgreSQL and SQLite undo a change of a table, and MySQL saves it at once.
async fn rollback(db: &mut TestDb) {
    db.execute("BEGIN").await;
    db.schema()
        .create("users", |bp| _ = bp.id())
        .await
        .expect("create");
    db.execute("ROLLBACK").await;
    let is_left = db.schema().has_table("users").await.expect("has_table");
    assert_eq!(is_left, db.kind() == Kind::MySql);
}

async fn raw_exec_runs_several_statements(db: &mut TestDb) {
    let mut schema = db.schema();
    schema
        .raw_exec(
            "CREATE TABLE raw (n INTEGER); INSERT INTO raw VALUES (1); INSERT INTO raw VALUES (2)",
        )
        .await
        .expect("three statements");
    assert!(matches!(
        schema.raw_exec("NOT SQL").await,
        Err(Error::Database(_))
    ));
    assert_eq!(db.number("SELECT COUNT(*) FROM raw").await, 2);
}

/// Go: TestQuotedIdentifiers.
async fn names_with_quotes(db: &mut TestDb) {
    const TABLE: &str = "odd\"tab`le's";
    const COLUMN: &str = "we\"ird col`'s";
    const OTHER: &str = "an\"other`'s";

    let mut schema = db.schema();
    assert!(!schema.has_table(TABLE).await.expect("before create"));
    schema
        .create(TABLE, |bp| {
            bp.id();
            bp.string(COLUMN, 50);
            bp.index([COLUMN]);
        })
        .await
        .expect("create");
    assert!(schema.has_table(TABLE).await.expect("after create"));
    assert!(
        schema
            .has_column(TABLE, COLUMN)
            .await
            .expect("after create")
    );
    assert!(!schema.has_column(TABLE, OTHER).await.expect("before alter"));
    schema
        .alter(TABLE, |bp| _ = bp.string(OTHER, 20).nullable())
        .await
        .expect("alter");
    assert!(schema.has_column(TABLE, OTHER).await.expect("after alter"));

    assert_eq!(db.columns(TABLE).await, [OTHER, "id", COLUMN]);
    assert!(db.has_index(TABLE, &format!("idx_{TABLE}_{COLUMN}")).await);

    db.schema()
        .alter(TABLE, |bp| bp.drop_column(OTHER))
        .await
        .expect("drop the column");
    assert_eq!(db.columns(TABLE).await, ["id", COLUMN]);
    db.schema().drop(TABLE).await.expect("drop");
    assert!(db.columns(TABLE).await.is_empty());
}

/// Go: TestBackslashLiterals.
async fn texts_with_backslashes(db: &mut TestDb) {
    const TEXTS: [&str; 6] = [
        r"App\User",
        r"C:\temp\new",
        r"ends with \",
        r"a\'b",
        r"100\%",
        "it's",
    ];

    let mut schema = db.schema();
    let create = schema.create("literals", |bp| {
        bp.integer("id");
        for (i, text) in TEXTS.iter().enumerate() {
            bp.string(format!("d{i}"), 50).default(*text);
        }
        bp.enum_("kind", TEXTS).default(TEXTS[0]);
    });
    create.await.expect("create");

    db.execute("INSERT INTO literals (id) VALUES (100)").await;
    for (i, text) in TEXTS.iter().enumerate() {
        let default = db
            .texts(&format!("SELECT d{i} FROM literals WHERE id = 100"))
            .await;
        assert_eq!(default, [*text], "the default");
        let literal = db.text_literal(text);
        db.execute(&format!(
            "INSERT INTO literals (id, kind) VALUES ({i}, {literal})"
        ))
        .await;
        let kind = db
            .texts(&format!("SELECT kind FROM literals WHERE id = {i}"))
            .await;
        assert_eq!(kind, [*text], "the value of the enum");
    }
    if db.kind() == Kind::MySql {
        db.execute("SET sql_mode = 'STRICT_ALL_TABLES'").await;
    }
    db.refuses("INSERT INTO literals (id, kind) VALUES (7, 'other')")
        .await;
}

/// Go: TestUniqueIndexCreateAndDrop.
async fn unique_index(db: &mut TestDb) {
    if db.kind() == Kind::Sqlite {
        db.execute("PRAGMA foreign_keys = ON").await;
    }
    let mut schema = db.schema();
    schema
        .create("nodes", |bp| {
            bp.string("code", 20);
            bp.string("parent_code", 20).nullable();
            bp.unique_index(["code"]);
            bp.foreign("parent_code").references("code").on("nodes");
        })
        .await
        .expect("a foreign key to a unique index of the same table");
    schema
        .create("codes", |bp| {
            bp.string("code", 20);
            bp.unique_index(["code"]);
        })
        .await
        .expect("create");

    db.execute("INSERT INTO nodes (code) VALUES ('a')").await;
    db.execute("INSERT INTO nodes (code, parent_code) VALUES ('b', 'a')")
        .await;
    db.refuses("INSERT INTO nodes (code, parent_code) VALUES ('c', 'nope')")
        .await;

    db.execute("INSERT INTO codes (code) VALUES ('a')").await;
    db.refuses("INSERT INTO codes (code) VALUES ('a')").await;
    db.schema()
        .alter("codes", |bp| bp.drop_index("uniq_codes_code"))
        .await
        .expect("drop_index");
    db.execute("INSERT INTO codes (code) VALUES ('a')").await;
}

/// Go: TestAlterAddPrimaryKey.
async fn alter_adds_a_primary_key(db: &mut TestDb) {
    let mut schema = db.schema();
    schema
        .create("swap", |bp| {
            bp.integer("old_id").primary();
            bp.string("name", 20).nullable();
        })
        .await
        .expect("create swap");
    schema
        .create("keyless", |bp| _ = bp.string("name", 20))
        .await
        .expect("create keyless");
    db.execute("INSERT INTO keyless (name) VALUES ('x')").await;
    db.execute("INSERT INTO keyless (name) VALUES ('y')").await;

    let result = db
        .schema()
        .alter("keyless", |bp| {
            bp.string("extra", 10).nullable();
            bp.id();
        })
        .await;
    if db.kind() == Kind::Sqlite {
        assert!(invalid_schema(result).contains("cannot add a primary key"));
        assert_eq!(db.columns("keyless").await, ["name"]);
        return;
    }
    result.expect("add an id");

    // The rows that were there have a number, and a new one gets the next.
    db.execute("INSERT INTO keyless (name) VALUES ('z')").await;
    assert_eq!(db.number("SELECT COUNT(DISTINCT id) FROM keyless").await, 3);
    db.refuses("INSERT INTO keyless (id, name) SELECT MIN(id), 'again' FROM keyless")
        .await;

    db.schema()
        .alter("swap", |bp| {
            bp.drop_column("old_id");
            bp.integer("a").primary();
            bp.integer("b").primary();
        })
        .await
        .expect("replace the primary key");
    assert_eq!(db.columns("swap").await, ["a", "b", "name"]);
    db.execute("INSERT INTO swap (a, b) VALUES (1, 1)").await;
    db.execute("INSERT INTO swap (a, b) VALUES (1, 2)").await;
    db.refuses("INSERT INTO swap (a, b) VALUES (1, 2)").await;
}

/// Go: TestAlterForeignKeyAndUnique.
async fn alter_adds_foreign_keys_and_unique_columns(db: &mut TestDb) {
    if db.kind() == Kind::Sqlite {
        db.execute("PRAGMA foreign_keys = ON").await;
    }
    let mut schema = db.schema();
    schema
        .create("depts", |bp| _ = bp.id())
        .await
        .expect("create depts");
    schema
        .create("staff", |bp| {
            bp.id();
            bp.big_integer("boss_id").unsigned().nullable();
        })
        .await
        .expect("create staff");
    db.execute("INSERT INTO staff (boss_id) VALUES (NULL)")
        .await;

    db.schema()
        .alter("staff", |bp| {
            bp.string("badge", 20).nullable().unique();
            bp.big_integer("dept_id").unsigned().nullable();
            bp.foreign("dept_id")
                .references("id")
                .on("depts")
                .on_delete_action("CASCADE");
        })
        .await
        .expect("alter");
    db.execute("INSERT INTO depts (id) VALUES (7)").await;
    db.execute("INSERT INTO staff (dept_id, badge) VALUES (7, 'b1')")
        .await;
    db.refuses("INSERT INTO staff (badge) VALUES ('b1')").await;
    db.refuses("INSERT INTO staff (dept_id) VALUES (8)").await;
    db.execute("DELETE FROM depts WHERE id = 7").await;
    assert_eq!(
        db.number("SELECT COUNT(*) FROM staff").await,
        1,
        "ON DELETE CASCADE"
    );

    let result = db
        .schema()
        .alter("staff", |bp| {
            bp.string("note", 20).nullable();
            bp.foreign("boss_id").references("id").on("staff");
        })
        .await;
    if db.kind() != Kind::Sqlite {
        result.expect("a foreign key on an existing column");
        return;
    }
    assert!(invalid_schema(result).contains(r#"existing column "boss_id""#));
    assert_eq!(
        db.columns("staff").await,
        ["badge", "boss_id", "dept_id", "id"],
        "no note"
    );
    let result = db
        .schema()
        .alter("staff", |bp| bp.drop_foreign("fk_staff_dept_id"))
        .await;
    assert!(invalid_schema(result).contains("cannot drop a foreign key"));

    // A column can be dropped together with its foreign key, and a unique one after its index.
    db.schema()
        .alter("staff", |bp| {
            bp.drop_column("dept_id");
            bp.drop_index("uniq_staff_badge");
            bp.drop_column("badge");
        })
        .await
        .expect("drop the columns again");
    assert_eq!(db.columns("staff").await, ["boss_id", "id"]);
}

/// Go: TestAlterReusesColumnName.
async fn alter_reuses_a_column_name(db: &mut TestDb) {
    let mut schema = db.schema();
    schema
        .create("items", |bp| {
            bp.id();
            bp.string("status", 20).nullable();
            bp.string("name", 20).nullable();
        })
        .await
        .expect("create");
    schema
        .alter("items", |bp| {
            bp.drop_column("status");
            bp.integer("status").nullable();
            bp.rename_column("name", "old_name");
            bp.text("name").nullable();
        })
        .await
        .expect("alter");
    assert_eq!(
        db.columns("items").await,
        ["id", "name", "old_name", "status"]
    );

    if db.kind() == Kind::Sqlite {
        return; // SQLite cannot change a primary key.
    }
    let mut schema = db.schema();
    schema
        .create("tokens", |bp| {
            bp.uuid("uid").primary();
            bp.string("name", 20).nullable();
        })
        .await
        .expect("create tokens");
    schema
        .alter("tokens", |bp| {
            bp.drop_column("uid");
            bp.id();
        })
        .await
        .expect("replace the primary key");
    db.execute("INSERT INTO tokens (name) VALUES ('a')").await;
}

/// Go: TestDefaultValues.
async fn default_values(db: &mut TestDb) {
    let mut schema = db.schema();
    let create = schema.create("defaults", |bp| {
        bp.small_int("id").auto_increment().primary();
        bp.string("status", 20).default("active");
        bp.text("body").default(r"it's a \ test");
        bp.json("meta").default("{}");
        bp.date("day").default(datetime!(2026-01-02 23:00 UTC));
        bp.date("birthday")
            .default(time::macros::date!(2000 - 02 - 29));
        bp.timestamp("moment")
            .default(datetime!(2026-01-02 10:04:05 +7));
        bp.boolean("active").default(true);
        bp.string("note", 20).nullable().default(None::<&str>);
        bp.timestamp("deleted_at").nullable();
        bp.integer("n").nullable();
    });
    create.await.expect("create");
    db.execute("INSERT INTO defaults (n) VALUES (1)").await;
    db.execute("INSERT INTO defaults (n) VALUES (2)").await;

    let text = |column: &str| match db.kind() {
        Kind::Postgres if column == "moment" => {
            "to_char(moment AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS')".to_owned()
        }
        Kind::MySql => format!("CAST({column} AS CHAR)"),
        Kind::Postgres | Kind::Sqlite => format!("CAST({column} AS TEXT)"),
    };
    let expected = [
        ("id", "2"),
        ("status", "active"),
        ("body", r"it's a \ test"),
        ("meta", "{}"),
        ("day", "2026-01-02"),
        ("birthday", "2000-02-29"),
        ("moment", "2026-01-02 03:04:05"),
    ];
    for (column, expected) in expected.map(|(column, value)| ((column, text(column)), value)) {
        let sql = format!("SELECT {} FROM defaults WHERE n = 2", column.1);
        assert_eq!(db.texts(&sql).await, [expected], "{}", column.0);
    }
    let sql = "SELECT COUNT(*) FROM defaults WHERE active AND note IS NULL AND deleted_at IS NULL";
    assert_eq!(db.number(sql).await, 2);
}

/// Go: TestFulltextIndexSeveralColumns. SQLite has no such index.
async fn check_fulltext_index(kind: Kind) {
    let mut db = TestDb::new(kind, "fulltext_index").await;
    let mut schema = db.schema();
    schema
        .create("articles", |bp| {
            bp.id();
            bp.string("title", 200);
            bp.text("body").nullable();
            bp.fulltext_index(["title", "body"]);
        })
        .await
        .expect("create");
    schema
        .alter("articles", |bp| {
            _ = bp.fulltext_index(["body", "title"]).named("ft_reversed")
        })
        .await
        .expect("alter");
    assert!(db.has_index("articles", "ft_articles_title_body").await);
    assert!(db.has_index("articles", "ft_reversed").await);

    db.schema()
        .alter("articles", |bp| bp.drop_index("ft_articles_title_body"))
        .await
        .expect("drop_index");
    assert!(!db.has_index("articles", "ft_articles_title_body").await);
    assert!(db.has_index("articles", "ft_reversed").await);
}

#[tokio::test]
async fn postgres_fulltext_index() {
    check_fulltext_index(Kind::Postgres).await;
}

#[tokio::test]
async fn mysql_fulltext_index() {
    check_fulltext_index(Kind::MySql).await;
}

/// Go: TestPostgresSearchPath, the part about tables.
#[tokio::test]
async fn postgres_uses_the_current_schema_only() {
    let mut db = TestDb::new(Kind::Postgres, "current_schema").await;
    db.execute("DROP SCHEMA IF EXISTS \"test tenant\" CASCADE; CREATE SCHEMA \"test tenant\"")
        .await;
    db.schema()
        .create("here", |bp| _ = bp.id())
        .await
        .expect("create");

    db.execute("SET search_path = \"test tenant\", test_current_schema")
        .await;
    let mut schema = db.schema();
    assert!(!schema.has_table("here").await.expect("has_table"));
    assert!(!schema.has_column("here", "id").await.expect("has_column"));
    schema
        .create("there", |bp| _ = bp.id())
        .await
        .expect("create in the other schema");
    assert!(schema.has_table("there").await.expect("has_table"));
    let sql = "SELECT table_schema::text FROM information_schema.tables WHERE table_name = 'there'";
    assert_eq!(db.texts(sql).await, ["test tenant"]);
    db.execute("DROP SCHEMA \"test tenant\" CASCADE").await;
}

/// Go: TestBuilder_HasTable_Error and TestBuilder_HasColumn_Error.
#[tokio::test]
async fn postgres_has_table_reports_an_error() {
    let mut db = TestDb::new(Kind::Postgres, "has_table_error").await;
    db.execute("BEGIN").await;
    db.refuses("NOT SQL").await;
    // Everything fails now, until the end of the transaction.
    assert!(matches!(
        db.schema().has_table("a").await,
        Err(Error::Database(_))
    ));
    assert!(matches!(
        db.schema().has_column("a", "b").await,
        Err(Error::Database(_))
    ));
}

/// MySQL cannot prepare this statement, so it would fail with `sqlx::query`.
#[tokio::test]
async fn mysql_creates_a_trigger() {
    let mut db = TestDb::new(Kind::MySql, "trigger").await;
    let mut schema = db.schema();
    schema
        .create("users", |bp| _ = bp.string("name", 20))
        .await
        .expect("create");
    schema
        .raw_exec(
            "CREATE TRIGGER upper_name BEFORE INSERT ON users \
             FOR EACH ROW SET NEW.name = UPPER(NEW.name)",
        )
        .await
        .expect("create the trigger");
    db.execute("INSERT INTO users (name) VALUES ('ann')").await;
    assert_eq!(db.texts("SELECT name FROM users").await, ["ANN"]);
}

/// Go: TestMySQLImplicitTimestampDefaults. With the setting of old versions, a TIMESTAMP is
/// NOT NULL unless it says otherwise.
#[tokio::test]
async fn mysql_nullable_timestamps_with_old_settings() {
    let mut db = TestDb::new(Kind::MySql, "timestamps").await;
    db.execute("SET SESSION explicit_defaults_for_timestamp = OFF")
        .await;
    let mut schema = db.schema();
    let create = schema.create("posts", |bp| {
        bp.integer("n");
        bp.timestamps();
        bp.soft_deletes();
    });
    create.await.expect("create");
    db.execute("INSERT INTO posts (n, created_at) VALUES (1, NULL)")
        .await;
    let sql = "SELECT COUNT(*) FROM posts \
               WHERE created_at IS NULL AND updated_at IS NULL AND deleted_at IS NULL";
    assert_eq!(db.number(sql).await, 1);
}

/// A web server runs its work on several threads, which only accept a future that is `Send`.
#[tokio::test]
async fn futures_can_move_to_another_thread() {
    async fn up(mut schema: Schema<'_>) -> Result<()> {
        schema.create("users", |bp| _ = bp.id()).await?;
        schema
            .alter("users", |bp| _ = bp.text("name").nullable())
            .await?;
        if schema.has_table("users").await? && schema.has_column("users", "name").await? {
            schema.rename("users", "people").await?;
        }
        schema.raw_exec("DELETE FROM people").await?;
        schema.drop("people").await?;
        schema.drop_if_exists("people").await
    }
    let work = tokio::spawn(async {
        let mut db = TestDb::new(Kind::Sqlite, "send").await;
        up(db.schema()).await
    });
    work.await.expect("no panic").expect("up");
}
