//! The Go version and this one take turns on one database. It needs Go, so it only runs when
//! asked:
//!
//! ```sh
//! cargo test --all-features --test interop -- --ignored
//! ```

mod support;

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

use rustpackx_migration::{Error, Migrator};
use support::commands;
use support::migrations::{ADD_BIO, CREATE_POSTS, CREATE_USERS, register, rows};
use support::server::{self, Server};
use support::{Kind, mysql_url, postgres_url};

macro_rules! ignored_tests {
    ($($module:ident $kind:ident: $($test:ident),*;)*) => {
        $(mod $module {
            $(
                #[tokio::test]
                #[ignore = "needs Go"]
                async fn $test() {
                    let name = concat!("interop_", stringify!($test));
                    let mut server = super::Server::new(super::Kind::$kind, name).await;
                    super::$test(&mut server).await;
                    server.remove().await;
                }
            )*
        })*
    };
}

ignored_tests! {
    postgres Postgres: go_starts_and_rust_continues, rust_starts_and_go_continues, lock, cli;
    mysql MySql: go_starts_and_rust_continues, rust_starts_and_go_continues, lock, cli;
    sqlite Sqlite: go_starts_and_rust_continues, rust_starts_and_go_continues, cli;
}

const NAMES: [&str; 3] = [CREATE_USERS, CREATE_POSTS, ADD_BIO];

/// The program in `tools/interop`, which is compiled once.
fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| {
        let name = format!("interop{}", std::env::consts::EXE_SUFFIX);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let built = Command::new("go")
            .args(["build", "-o"])
            .arg(&path)
            .arg(".")
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/interop"))
            .status()
            .expect("Go is not installed");
        assert!(built.success(), "go build failed");
        path
    })
}

/// The Go version with the first `count` migrations.
fn go(t: &Server, count: usize, operation: &[&str]) -> Command {
    let (url, database) = match t.kind {
        Kind::Postgres => (postgres_url(), t.name.clone()),
        Kind::MySql => (mysql_url(), t.name.clone()),
        Kind::Sqlite => {
            let path = server::sqlite_path(&t.name);
            ("sqlite:".to_owned(), path.display().to_string())
        }
    };
    let mut command = Command::new(program());
    command.args([url, database, count.to_string()]);
    command.args(operation);
    command
}

#[track_caller]
fn run_go(t: &Server, count: usize, operation: &[&str]) -> String {
    let output = go(t, count, operation).output().expect("the Go program");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "Go {operation:?}: {errors}");
    String::from_utf8(output.stdout).expect("a text")
}

/// This version with the first `count` migrations.
fn rust(t: &Server, count: usize) -> Migrator {
    let mut migrator = t.migrator();
    register(&mut migrator, &NAMES[..count]);
    migrator
}

/// Both versions say the same about the database, including the times.
async fn compare_status(t: &mut Server, expected: &[(&str, i64)]) {
    assert_eq!(t.tracked().await, rows(expected));
    let status = rust(t, 3).status().await.expect("status");
    let lines = status.into_iter().map(|status| {
        let batch = status.batch.unwrap_or(0);
        let at = status.applied_at.unwrap_or_else(|| "-".to_owned());
        format!("{} {} {batch} {at}\n", status.name, status.applied)
    });
    let ours: String = lines.collect();
    assert_eq!(ours, run_go(t, 3, &["status"]));
    assert_eq!(ours.matches(" true ").count(), expected.len(), "{ours}");
}

async fn go_starts_and_rust_continues(t: &mut Server) {
    run_go(t, 2, &["up"]);
    let first_batch = [(CREATE_USERS, 1), (CREATE_POSTS, 1)];
    compare_status(t, &first_batch).await;

    // There is nothing to do for the same migrations.
    rust(t, 2).up().await.expect("up with nothing to do");
    compare_status(t, &first_batch).await;

    rust(t, 3).up().await.expect("up");
    compare_status(t, &[(CREATE_USERS, 1), (CREATE_POSTS, 1), (ADD_BIO, 2)]).await;

    // Go undoes the batch of Rust, and Rust that of Go.
    run_go(t, 3, &["rollback", "0"]);
    compare_status(t, &first_batch).await;
    assert_eq!(t.db.columns("users").await, ["email", "id", "name"]);
    rust(t, 3).rollback(0).await.expect("rollback");
    compare_status(t, &[]).await;
    assert!(!t.has_table("users").await && !t.has_table("posts").await);

    run_go(t, 3, &["up"]);
    rust(t, 3).refresh().await.expect("refresh");
    rust(t, 3).fresh().await.expect("fresh");
    compare_status(t, &NAMES.map(|name| (name, 1))).await;
}

async fn rust_starts_and_go_continues(t: &mut Server) {
    rust(t, 2).up().await.expect("up");
    let first_batch = [(CREATE_USERS, 1), (CREATE_POSTS, 1)];
    compare_status(t, &first_batch).await;
    run_go(t, 2, &["up"]);
    compare_status(t, &first_batch).await;

    run_go(t, 3, &["up"]);
    compare_status(t, &[(CREATE_USERS, 1), (CREATE_POSTS, 1), (ADD_BIO, 2)]).await;

    rust(t, 3).rollback(2).await.expect("rollback");
    compare_status(t, &[(CREATE_USERS, 1)]).await;
    run_go(t, 3, &["up"]);
    compare_status(t, &[(CREATE_USERS, 1), (CREATE_POSTS, 2), (ADD_BIO, 2)]).await;
    run_go(t, 3, &["reset"]);
    compare_status(t, &[]).await;
    assert!(!t.has_table("users").await && !t.has_table("posts").await);

    rust(t, 3).up().await.expect("up again");
    run_go(t, 3, &["refresh"]);
    run_go(t, 3, &["fresh"]);
    compare_status(t, &NAMES.map(|name| (name, 1))).await;
}

/// Each version waits while the other one has the lock.
async fn lock(t: &mut Server) {
    let lock = rust(t, 1).lock().await.expect("the lock");
    assert_eq!(run_go(t, 1, &["try-up"]), "locked\n");
    assert!(!t.has_table("migrations").await);
    lock.release().await.expect("release");
    assert_eq!(run_go(t, 1, &["try-up"]), "");
    compare_status(t, &[(CREATE_USERS, 1)]).await;

    let mut command = go(t, 1, &["lock"]);
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = command.spawn().expect("the Go program");
    let mut line = String::new();
    let output = child.stdout.take().expect("its output");
    BufReader::new(output).read_line(&mut line).expect("a line");
    assert_eq!(line, "locked\n");
    let one_try = rust(t, 2).with_lock_timeout(Duration::ZERO);
    let error = one_try.up().await;

    // Go stops when its input ends.
    drop(child.stdin.take());
    assert!(child.wait().expect("the Go program").success());
    assert!(matches!(error, Err(Error::LockTimeout { .. })), "{error:?}");
    one_try.up().await.expect("up after the release");
    compare_status(t, &[(CREATE_USERS, 1), (CREATE_POSTS, 2)]).await;
}

/// The same `migration.json` and commands show the same, end with the same exit code, and leave
/// the same in the database. With `UPDATE_GOLDEN=1`, this writes what Go shows to
/// `tests/golden/cli`.
async fn cli(t: &mut Server) {
    let go = commands::run(t, &|| {
        let mut command = Command::new(program());
        command.arg("cli");
        command
    });
    let golden = commands::golden(t.kind);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &go).expect("tests/golden/cli");
    }

    let mut other = Server::new(t.kind, "interop_cli_rust").await;
    let ours = commands::run(&other, &|| Command::new(commands::program()));
    commands::assert_same(&ours, &go);
    assert_eq!(other.tracked().await, t.tracked().await);
    for table in ["users", "posts"] {
        assert_eq!(other.db.columns(table).await, t.db.columns(table).await);
    }
    other.remove().await;

    let golden = std::fs::read_to_string(golden).expect("run this with UPDATE_GOLDEN=1");
    assert_eq!(go, golden, "Go shows something else than tests/golden/cli");
}
