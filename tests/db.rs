//! `Db` with a pool of each database.

mod support;

use rustpackx_migration::{Db, Error};
use sqlx::mysql::MySqlPoolOptions;
use sqlx::postgres::PgPoolOptions;
use sqlx::sqlite::SqlitePoolOptions;

/// The table is temporary, so the pool may have only one connection.
async fn check_execute(db: &Db) {
    db.execute("CREATE TEMPORARY TABLE numbers (n INTEGER)")
        .await
        .expect("create");
    let inserted = db
        .execute("INSERT INTO numbers (n) VALUES (1), (2), (3)")
        .await;
    assert_eq!(inserted.expect("insert"), 3);
    let deleted = db.clone().execute("DELETE FROM numbers WHERE n > 1").await;
    assert_eq!(deleted.expect("delete"), 2);

    let error = db
        .execute("DELETE FROM missing")
        .await
        .expect_err("there is no such table");
    assert!(matches!(error, Error::Database(_)), "{error:?}");
}

#[tokio::test]
async fn postgres() {
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&support::postgres_url())
        .await;
    let db = Db::from(pool.expect("a connection to PostgreSQL"));
    assert!(db.postgres().is_some() && db.mysql().is_none() && db.sqlite().is_none());
    check_execute(&db).await;
}

#[tokio::test]
async fn mysql() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&support::mysql_url())
        .await;
    let db = Db::from(pool.expect("a connection to MySQL"));
    assert!(db.mysql().is_some() && db.postgres().is_none() && db.sqlite().is_none());
    check_execute(&db).await;
}

#[tokio::test]
async fn sqlite() {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await;
    let db = Db::from(pool.expect("SQLite in memory"));
    assert!(db.sqlite().is_some() && db.postgres().is_none() && db.mysql().is_none());
    check_execute(&db).await;
}
