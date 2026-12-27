//! A list of commands for the command line tool, and what they print. `tests/interop.rs` writes
//! what the Go version prints to `tests/golden/cli`, and `tests/cli.rs` compares this version with
//! that, so that it does not need Go.

#![allow(dead_code, reason = "not every test file uses everything")]

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

use super::server::{Server, sqlite_path};
use super::{Kind, mysql_url, postgres_url, project};

/// What a command shows in the list.
enum Show {
    /// Everything.
    All,
    /// Not the errors, because the words of Go are not the same.
    Output,
    /// Only the exit code.
    Code,
}

use Show::{All, Code, Output as OnlyOutput};

/// The arguments, and the input.
const COMMANDS: &[(Show, &str, &str)] = &[
    // Before there is anything in the database.
    (OnlyOutput, "migrate --dry-run", ""),
    (All, "migrate:fresh --dry-run", ""),
    (All, "migrate:status", ""),
    (All, "migrate:status --check", ""),
    (All, "migrate:rollback", ""),
    (All, "migrate --dry-run", ""),
    (All, "migrate:install", ""),
    (All, "migrate:install", ""),
    (All, "migrate:reset --dry-run", ""),
    // One batch.
    (All, "migrate --config=migration.json", ""),
    (All, "migrate", ""),
    (All, "--config migration.json migrate --dry-run", ""),
    (All, "migrate:status", ""),
    (All, "migrate:status --check", ""),
    // Seeders.
    (All, "db:seed --class PostSeeder", ""),
    (All, "db:seed --tag none", ""),
    (All, "db:seed --class Nobody", ""),
    (All, "db:seed", ""),
    (All, "db:seed --class PostSeeder --tag base", ""),
    (All, "db:seed:rollback", ""),
    (All, "db:seed:rollback --class Nobody", ""),
    // This version logs that it starts, because it cannot know that yet.
    (Code, "db:seed:rollback --class PostSeeder", ""),
    (All, "db:seed:truncate --table posts", ""),
    (All, "db:seed:truncate --table=", ""),
    (All, "db:seed:rollback --class=UserSeeder", ""),
    (All, "db:seed --tag base", ""),
    // The user is already there. The words come from the driver of the database.
    (Code, "db:seed --tag base", ""),
    // Back and forth.
    (All, "migrate:rollback --dry-run", ""),
    (All, "migrate:rollback --step 1", ""),
    (All, "migrate:status --check", ""),
    (All, "migrate:refresh --dry-run", ""),
    (All, "migrate:refresh", ""),
    (All, "migrate:rollback --step=2", ""),
    (All, "migrate --no-lock --lock-timeout 1s", ""),
    (All, "migrate:status", ""),
    // The two commands that ask first.
    (All, "migrate:reset", ""),
    (All, "migrate:reset", "n\n"),
    (All, "migrate:reset --force=false", "maybe"),
    (All, "migrate:reset", " Yes \n"),
    (All, "migrate:reset --force", ""),
    (All, "migrate:fresh", ""),
    (All, "migrate:fresh", "\n"),
    (All, "migrate:fresh", "y"),
    (All, "migrate:fresh --dry-run", ""),
    (All, "migrate:fresh --force", ""),
    (All, "migrate:refresh --lock-timeout=0", ""),
    // Mistakes. The words come from the library that reads the arguments.
    (Code, "", ""),
    (Code, "help", ""),
    (Code, "--help", ""),
    (Code, "migrate --help", ""),
    (Code, "version", ""),
    (Code, "--version", ""),
    (Code, "unknown", ""),
    (OnlyOutput, "migrate 2", ""),
    (OnlyOutput, "migrate --unknown", ""),
    (OnlyOutput, "migrate --lock-timeout 5", ""),
    (OnlyOutput, "migrate:rollback --step x", ""),
    (OnlyOutput, "migrate:rollback --step=-1", ""),
    (OnlyOutput, "migrate:fresh --force false", ""),
    (OnlyOutput, "make:migration", ""),
    (All, "migrate --config none.json", ""),
    (All, "make:migration CreateUsers", ""),
    (All, "make:seeder a-b", ""),
    (All, "make:factory 1", ""),
    (All, "make:migration a --create a --table b", ""),
];

/// The same `migration.json` for both versions. The database is in a variable, because each
/// version has its own.
fn config(kind: Kind) -> String {
    let server = |driver: &str, url: String| {
        let url = url.split_once("://").expect("a URL").1.to_owned();
        let (user, address) = url.split_once('@').expect("a user");
        let (username, password) = user.split_once(':').expect("a password");
        let (address, _) = address.split_once('/').expect("a database");
        let (host, port) = address.split_once(':').expect("a port");
        format!(
            r#""driver": {driver:?}, "host": {host:?}, "port": {port},
      "username": {username:?}, "password": {password:?}, "max_open_conns": 5"#
        )
    };
    let connection = match kind {
        Kind::Postgres => server("postgres", postgres_url()),
        Kind::MySql => server("mysql", mysql_url()),
        Kind::Sqlite => r#""driver": "sqlite", "options": {
        "_pragma": "foreign_keys(1)&_pragma=busy_timeout(5000)"
      }"#
        .to_owned(),
    };
    format!(
        r#"{{
  "default": "main",
  "connections": {{
    "main": {{
      {connection},
      "database": "${{TEST_DATABASE}}"
    }},
    "other": {{ "driver": "sqlite", "database": "other.db" }}
  }}
}}
"#
    )
}

/// The command line tool of this version, with the migrations and seeders of the tests.
pub fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| {
        let folder = project::empty_folder(&format!("program_{}", env!("CARGO_CRATE_NAME")));
        let main = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/program.rs");
        let name = concat!("program_", env!("CARGO_CRATE_NAME"));
        let bin = format!("\n[[bin]]\nname = {name:?}\npath = {main:?}\n");
        project::write_manifest(&folder, name, &bin);
        project::build(&folder, name)
    })
}

/// A new folder with only a `migration.json` for the database of a test.
pub fn folder(server: &Server) -> PathBuf {
    let folder = format!("commands_{:?}_{}", server.kind, server.name);
    let folder = project::empty_folder(&folder);
    std::fs::write(folder.join("migration.json"), config(server.kind)).expect("migration.json");
    folder
}

/// Sets the variable in that file.
pub fn set_database(command: &mut Command, kind: Kind, name: &str) {
    let database = match kind {
        Kind::Sqlite => sqlite_path(name).display().to_string(),
        _ => name.to_owned(),
    };
    command.env("TEST_DATABASE", database);
}

/// Runs all commands with a program, and returns everything that it shows.
pub fn run(server: &Server, program: &dyn Fn() -> Command) -> String {
    let folder = folder(server);
    let mut transcript = String::new();
    for (show, arguments, input) in COMMANDS {
        let mut command = program();
        command.args(arguments.split_whitespace());
        command.current_dir(&folder);
        set_database(&mut command, server.kind, &server.name);
        let output = output(&mut command, input);

        _ = write!(transcript, "$ migrator {arguments}");
        if !input.is_empty() {
            _ = write!(transcript, " < {input:?}");
        }
        transcript.push('\n');
        if !matches!(show, Code) {
            transcript.push_str(&without_times(&output.stdout));
        }
        if matches!(show, All) {
            for line in without_times(&output.stderr).lines() {
                _ = writeln!(transcript, "stderr: {line}");
            }
        }
        _ = writeln!(transcript, "exit: {}\n", output.status.code().unwrap_or(-1));
    }
    transcript
}

/// Runs a command to its end.
pub fn output(command: &mut Command, input: &str) -> Output {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program");
    let mut stdin = child.stdin.take().expect("its input");
    // A program that does not read its input can already have stopped.
    _ = stdin.write_all(input.as_bytes());
    drop(stdin);
    child.wait_with_output().expect("its output")
}

/// Times and durations are different every time, but not their notation.
fn without_times(bytes: &[u8]) -> String {
    let text = String::from_utf8(bytes.to_vec()).expect("a text");
    let mut result = String::new();
    for line in text.split_inclusive('\n') {
        let (line, end) = match line.strip_suffix('\n') {
            Some(line) => (line, "\n"),
            None => (line, "(no newline)\n"),
        };
        let words: Vec<_> = line.split(' ').map(without_time).collect();
        result.push_str(&words.join(" "));
        result.push_str(end);
    }
    result
}

fn without_time(word: &str) -> String {
    // The shape of a word: every digit is a 0.
    let shape: String = word
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect();
    // Such as (12ms) and (1.234s), but not (12.345ms).
    let duration = word
        .strip_prefix('(')
        .and_then(|word| word.strip_suffix("s)"));
    let is_duration = duration.is_some_and(|duration| {
        let (whole, fraction) = duration.split_once('.').unwrap_or((duration, ""));
        whole.starts_with(|c: char| c.is_ascii_digit())
            && fraction.len() <= 3
            && !fraction.contains('m')
            && !duration.contains(['n', 'u', '\u{b5}'])
    });
    let is_log_time =
        shape.starts_with("0000-00-00T00:00:00") && (shape.len() == 25 || shape.ends_with('Z'));
    match shape.as_str() {
        "0000-00-00" => "DATE".to_owned(),
        "00:00:00" => "TIME".to_owned(),
        _ if is_duration => "(DURATION)".to_owned(),
        _ if is_log_time => "DATETIME".to_owned(),
        _ => word.to_owned(),
    }
}

/// The file with what Go shows.
pub fn golden(kind: Kind) -> PathBuf {
    let name = match kind {
        Kind::Postgres => "postgres.txt",
        Kind::MySql => "mysql.txt",
        Kind::Sqlite => "sqlite.txt",
    };
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/cli")).join(name)
}

/// Compares two lists, and shows only the commands that are not the same.
#[track_caller]
pub fn assert_same(ours: &str, go: &str) {
    let mut differences = String::new();
    let (mut ours, mut go) = (ours.split("$ migrator "), go.split("$ migrator "));
    loop {
        match (ours.next(), go.next()) {
            (None, None) => break,
            (ours, go) if ours == go => {}
            (ours, go) => {
                let (ours, go) = (ours.unwrap_or("nothing"), go.unwrap_or("nothing"));
                _ = writeln!(differences, "--- Rust: {ours}--- Go: {go}");
            }
        }
    }
    assert!(differences.is_empty(), "\n{differences}");
}
