//! The command line tool, as a program.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use support::server::Server;
use support::{commands, project};

on_own_database!(postgres Postgres, mysql MySql, sqlite Sqlite: { same_as_go });

mod servers {
    use super::*;

    on_own_database!(postgres Postgres, mysql MySql: { cli_lock });
}

/// `tests/interop.rs` checks that Go really shows this.
async fn same_as_go(t: &mut Server) {
    let ours = commands::run(t, &|| Command::new(commands::program()));
    let go = fs::read_to_string(commands::golden(t.kind)).expect("tests/golden/cli");
    commands::assert_same(&ours, &go);
}

/// Go: `TestSeedCommands_HoldLockAroundWork`, `TestSeedCommand_LockErrorSkipsWork` and
/// `TestMigrateInstallCommand_HoldsLockAroundEnsureTable`.
async fn cli_lock(t: &mut Server) {
    let folder = commands::folder(t);
    let (kind, name) = (t.kind, t.name.clone());
    let run = |arguments: &str| {
        let mut command = Command::new(commands::program());
        commands::set_database(&mut command, kind, &name);
        command.args(arguments.split_whitespace());
        show(command.current_dir(&folder), "")
    };
    let lock = t.migrator().lock().await.expect("the lock");
    for command in [
        "migrate",
        "migrate --dry-run",
        "migrate:install",
        "migrate:rollback",
        "migrate:reset --force",
        "migrate:refresh",
        "migrate:fresh --force",
        "db:seed",
        "db:seed:rollback --class UserSeeder",
        "db:seed:truncate --table users",
    ] {
        let error = run(&format!("{command} --lock-timeout 300ms")).failed();
        let expected = "Error: could not acquire migration lock within 300ms (lock ";
        assert!(error.starts_with(expected), "{command}: {error}");
    }
    assert!(!t.has_table("migrations").await);

    // These do not need it.
    run("migrate:status").worked();
    run("migrate --no-lock").worked();
    run("db:seed --tag base --no-lock").worked();
    lock.release().await.expect("release");
    assert_eq!(t.db.number("SELECT COUNT(*) FROM users").await, 1);
}

/// What a command showed.
struct Shown {
    code: Option<i32>,
    output: String,
    errors: String,
}

fn show(command: &mut Command, input: &str) -> Shown {
    let output = commands::output(command, input);
    let text = |bytes| String::from_utf8(bytes).expect("a text");
    Shown {
        code: output.status.code(),
        output: text(output.stdout),
        errors: text(output.stderr),
    }
}

impl Shown {
    #[track_caller]
    fn worked(self) -> String {
        assert_eq!((self.code, self.errors.as_str()), (Some(0), ""));
        self.output
    }

    #[track_caller]
    fn failed(self) -> String {
        assert_eq!((self.code, self.output.as_str()), (Some(1), ""));
        self.errors
    }
}

/// Runs the program of the package, which has no migrations.
fn tool(folder: &Path, arguments: &str) -> Shown {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rustpackx-migration"));
    command.args(arguments.split_whitespace());
    show(command.current_dir(folder), "")
}

/// A folder with a `migration.json`, and nothing else.
fn folder_with(name: &str, config: &str) -> PathBuf {
    let folder = project::empty_folder(name);
    fs::write(folder.join("migration.json"), config).expect("migration.json");
    folder
}

fn read(folder: &Path, path: &str) -> String {
    fs::read_to_string(folder.join(path)).expect(path)
}

/// Writes a path with the separators of this computer.
fn native(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

const SQLITE: &str = r#"{"connections": {"main": {"driver": "sqlite", "database": "app.db"}}}"#;

/// Everything that `init` and `make:*` write compiles without a warning, and runs.
#[test]
fn a_new_project_compiles() {
    let folder = project::empty_folder("new_project");
    project::write_manifest(&folder, "new_project", "");
    let shown = tool(&folder, "init").worked();
    let expected = native(
        "\
Created directories:
  database/migrations/
  database/seeders/
  database/factories/
  src/bin/

Created files:
  database/migrations/mod.rs
  database/seeders/mod.rs
  database/factories/mod.rs
  src/bin/migrator.rs
  migration.json
",
    );
    assert_eq!(shown, expected);
    // The variables for the database do not exist yet, and `make:*` does not need them.
    for (command, start, end) in [
        (
            "make:migration create_users_table --create users",
            "Created migration: database/migrations/m",
            "_create_users_table.rs",
        ),
        (
            "make:migration add_a --table=users",
            "Created migration: database/migrations/m",
            "_add_a.rs",
        ),
        (
            "make:migration something_else",
            "Created migration: database/migrations/m",
            "_something_else.rs",
        ),
        (
            "make:seeder users",
            "Created seeder: database/seeders/users",
            "_seeder.rs",
        ),
        (
            "make:factory user",
            "Created factory: database/factories/user",
            "_factory.rs",
        ),
    ] {
        let shown = tool(&folder, command).worked();
        let shown = shown.trim_end();
        assert!(shown.starts_with(&native(start)), "{command}: {shown}");
        assert!(shown.ends_with(end), "{command}: {shown}");
    }
    // Cargo does not find modules inside a macro, so it needs the names of all files.
    let mut fmt = project::cargo(&folder);
    fmt.args(["fmt", "--", "--check"]);
    for folder in
        ["migrations", "seeders", "factories"].map(|name| folder.join("database").join(name))
    {
        for file in fs::read_dir(folder).expect("the folder") {
            fmt.arg(file.expect("a file").path());
        }
    }
    let formatted = fmt.output();
    let formatted = formatted.expect("cargo fmt");
    let differences = String::from_utf8_lossy(&formatted.stdout);
    assert!(formatted.status.success(), "{differences}");
    let migrator = project::build(&folder, "migrator");
    let run = |arguments: &str| {
        let mut command = Command::new(&migrator);
        command.args(arguments.split_whitespace());
        show(command.current_dir(&folder), "")
    };

    let missing = "Error: load config: failed to interpolate env variables in config: \
                   unresolved environment variables: DB_HOST, DB_DATABASE, DB_USERNAME, \
                   DB_PASSWORD\n";
    assert_eq!(run("migrate").failed(), missing);
    fs::write(folder.join("migration.json"), SQLITE).expect("migration.json");
    let shown = run("migrate").worked();
    let names: Vec<_> = shown
        .lines()
        .map(|line| line.split_whitespace().nth(1).expect("a name"))
        .collect();
    // They can have the same second, and then a random number decides.
    assert_eq!(names.len(), 3, "{shown}");
    for name in ["_create_users_table", "_add_a", "_something_else"] {
        let found = names.iter().find(|found| found.ends_with(name));
        // 2026_12_27_132048_0042
        let time = found.expect(name).trim_end_matches(name);
        assert_eq!(time.len(), 22, "{time}");
    }
    let shown = run("db:seed").worked();
    assert!(shown.ends_with(" [INFO] Seeder Users completed\n"));
    run("migrate:rollback").worked();
    assert_eq!(run("migrate:status --check").code, Some(1));
}

/// Go: the tests `TestScaffold_*`.
#[test]
fn init_keeps_existing_files() {
    let folder = project::empty_folder("init");
    let error = tool(&folder, "init").failed();
    assert_eq!(
        error,
        "Error: no Cargo.toml found; run 'cargo init' first\n"
    );
    fs::write(folder.join("Cargo.toml"), "[workspace]\n").expect("Cargo.toml");
    let error = tool(&folder, "init").failed();
    assert!(
        error.starts_with("Error: Cargo.toml has no [package]"),
        "{error}"
    );

    let manifest = "[package]\nname = \"a\"\n\n[dependencies]\ntokio = \"1\"\n";
    fs::write(folder.join("Cargo.toml"), manifest).expect("Cargo.toml");
    let shown = tool(&folder, "init").worked();
    let hint = "
The program needs these libraries:
  cargo add rustpackx-migration --features cli,mysql
  cargo add sqlx --no-default-features --features mysql,runtime-tokio,tls-rustls-ring
";
    assert!(shown.ends_with(hint), "{shown}");

    let files = [
        "database/migrations/mod.rs",
        "database/seeders/mod.rs",
        "database/factories/mod.rs",
        "src/bin/migrator.rs",
        "migration.json",
    ];
    let new = files.map(|path| read(&folder, path));
    for path in files {
        fs::write(folder.join(path), "mine").expect(path);
    }
    let shown = tool(&folder, "init");
    assert_eq!(shown.code, Some(0));
    let skipped = "\nSkipped files:\n  src/bin/migrator.rs (already exists)\n  \
                   migration.json (already exists)\n";
    assert!(shown.output.contains(&native(skipped)), "{}", shown.output);
    assert!(!shown.output.contains("Created files"), "{}", shown.output);
    let warnings = "skipped: src/bin/migrator.rs already exists\n\
                    skipped: migration.json already exists\n";
    assert_eq!(shown.errors, native(warnings));
    assert_eq!(files.map(|path| read(&folder, path)), ["mine"; 5]);

    // The lists have the work of the user, so `--force` does not touch them either.
    let shown = tool(&folder, "init --force").worked();
    let created = "\nCreated files:\n  src/bin/migrator.rs\n  migration.json\n";
    assert!(shown.contains(&native(created)), "{shown}");
    let after = files.map(|path| read(&folder, path));
    let expected = ["mine", "mine", "mine", new[3].as_str(), new[4].as_str()];
    assert_eq!(after, expected);
}

/// Go: `TestGenerator_NeverOverwrites`, `TestMigration_TableNameIsQuoted` and
/// `TestMigration_RejectsNamesLeftOutOfTheBuild`, which Rust does not need to refuse.
#[test]
fn make_writes_files() {
    let config = r#"{"migration_dir": "db/m", "seeder_dir": "db/s", "factory_dir": "db/f"}"#;
    let folder = folder_with("make", config);

    // Without `init`, the lists do not exist yet.
    tool(&folder, "make:migration add_linux_test --create a\"b\\c").worked();
    let list = read(&folder, "db/m/mod.rs");
    let entry = list.lines().find(|line| line.starts_with("    m"));
    let entry = entry.expect("a line in the list").trim();
    let (module, name) = entry.split_once("::").expect("a module and a type");
    assert_eq!(name, "AddLinuxTest,");
    let file = read(&folder, &format!("db/m/{module}.rs"));
    assert!(file.contains(r#"s.create("a\"b\\c", |bp| {"#), "{file}");
    assert!(file.contains(r#"s.drop("a\"b\\c").await"#), "{file}");
    // An empty flag is the same as no flag.
    for (arguments, expected) in [
        ("add_a --table posts", Some(r#"s.alter("posts", |_bp| {"#)),
        ("nothing --create= --table=", None),
    ] {
        let shown = tool(&folder, &format!("make:migration {arguments}")).worked();
        let path = shown.trim_end().trim_start_matches("Created migration: ");
        let file = read(&folder, path);
        match expected {
            Some(expected) => assert_eq!(file.matches(expected).count(), 2, "{file}"),
            None => assert!(!file.contains("s."), "{file}"),
        }
    }

    for (command, path, start) in [
        ("make:seeder users", "db/s/users_seeder.rs", "seeder"),
        ("make:factory users", "db/f/users_factory.rs", "factory"),
    ] {
        tool(&folder, command).worked();
        let list_path = Path::new(path).with_file_name("mod.rs");
        let list = read(&folder, list_path.to_str().expect("a path"));
        fs::write(folder.join(path), "mine").expect(path);
        let error = tool(&folder, command).failed();
        let expected = format!(
            "Error: {} was not overwritten; choose another name or delete it first\n",
            native(path)
        );
        assert_eq!(error, expected, "{start}");
        assert_eq!(read(&folder, path), "mine");
        let after = read(&folder, list_path.to_str().expect("a path"));
        assert_eq!(after, list, "the list has the name only once");
    }

    // A file that is not in the list would do nothing.
    fs::write(folder.join("db/s/mod.rs"), "pub mod other;\n").expect("mod.rs");
    let error = tool(&folder, "make:seeder posts").failed();
    let expected = native("Error: db/s/mod.rs has no list to add the new file to; ");
    assert!(error.starts_with(&expected), "{error}");
    assert!(!folder.join("db/s/posts_seeder.rs").exists());
}

/// Go: `TestLoadConfig_ReportsTheRealError` and `TestLoadConfig_MissingFile`.
#[test]
fn says_what_is_wrong_with_the_configuration() {
    let two = r#"{"connections": {
        "a": {"driver": "sqlite", "database": "a.db"},
        "b": {"driver": "sqlite", "database": "b.db"}
    }}"#;
    for (config, expected) in [
        (
            "{",
            "load config: failed to parse JSON config: EOF while parsing an object at line 1 \
             column 1",
        ),
        (
            "{}",
            "configuration validation failed: at least one connection must be defined",
        ),
        (
            two,
            "configuration validation failed: \"default\" must name the connection to use, one \
             of: a, b",
        ),
        (
            r#"{"default": "x", "connections": {"a": {"driver": "sqlite", "database": "a.db"}}}"#,
            "connection \"x\": connection not found",
        ),
    ] {
        let folder = folder_with("wrong_config", config);
        for command in ["migrate:status", "migrate", "db:seed", "migrate:fresh"] {
            let error = tool(&folder, command).failed();
            assert_eq!(error, format!("Error: {expected}\n"), "{command}");
        }
        assert!(!folder.join("a.db").exists());
    }
    // A broken file is not the same as no file.
    let folder = folder_with("wrong_config", "{");
    let error = tool(&folder, "make:seeder a").failed();
    assert!(error.starts_with("Error: load config: "), "{error}");
}

/// Go: `TestLoadFromEnv`, with the real environment.
#[test]
fn works_without_a_file() {
    let folder = project::empty_folder("no_config");
    let run = |arguments: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rustpackx-migration"));
        command
            .args(arguments.split_whitespace())
            .env("GOMIGRATE_DB_DRIVER", "sqlite")
            .env("GOMIGRATE_DB_DATABASE", "env.db")
            .env("GOMIGRATE_MIGRATION_TABLE", "done")
            .env("GOMIGRATE_SEEDER_DIR", "from_env");
        show(command.current_dir(&folder), "")
    };
    assert_eq!(run("migrate").worked(), "Nothing to migrate.\n");
    assert!(folder.join("env.db").exists());
    run("make:seeder a").worked();
    assert!(folder.join("from_env/a_seeder.rs").exists());

    let shown = run("migrate:fresh --dry-run").worked();
    assert!(shown.contains(r#"DROP TABLE IF EXISTS "done";"#), "{shown}");
}

/// Go: `TestSetupLogger_Output`, `TestFileLoggerLevelFiltering` and
/// `TestFormatEntryContainsAllParts`.
#[test]
fn logs_to_the_console_or_a_file() {
    let run = |settings: &str| {
        let config = SQLITE.replacen('{', &format!("{{{settings}, "), 1);
        let folder = folder_with("logging", &config);
        let first = tool(&folder, "db:seed");
        tool(&folder, "db:seed");
        let file = fs::read_to_string(folder.join("migration.log"));
        (first, file.unwrap_or_default())
    };
    let is_line = |line: &str| {
        let (time, message) = line.split_at(line.find(' ').expect("a time"));
        looks_like_a_time(time) && message == " [INFO] No seeders to run"
    };

    let (shown, file) = run(r#""log_output": "console""#);
    assert!(is_line(shown.worked().trim_end()) && file.is_empty());
    let (shown, file) = run(r#""log_output": "file""#);
    assert_eq!(shown.worked(), "");
    assert!(file.lines().count() == 2 && file.lines().all(is_line));
    let (shown, file) = run(r#""log_output": "both""#);
    assert!(is_line(shown.worked().trim_end()));
    assert!(file.lines().count() == 2 && file.lines().all(is_line));

    for level in ["warn", "error"] {
        let settings = format!(r#""log_output": "both", "log_level": "{level}""#);
        let (shown, file) = run(&settings);
        assert_eq!((shown.worked(), file), Default::default(), "{level}");
    }
    // Nothing of SQLx, which logs every statement.
    let (shown, _) = run(r#""log_level": "debug""#);
    assert_eq!(shown.worked().lines().count(), 1);

    let (shown, _) = run(r#""log_output": "file", "log_file": "no/such/folder.log""#);
    assert_eq!(shown.code, Some(0));
    assert!(is_line(shown.output.trim_end()), "{}", shown.output);
    let warning = "WARNING: open log file \"no/such/folder.log\": ";
    assert!(shown.errors.starts_with(warning), "{}", shown.errors);
    let end = "; logging to the console instead\n";
    assert!(shown.errors.ends_with(end), "{}", shown.errors);
}

/// Whether a text looks like 2026-12-27T13:20:48+07:00.
fn looks_like_a_time(time: &str) -> bool {
    let digits = |text: &str| text.replace(|c: char| c.is_ascii_digit(), "0");
    let shape = digits(time).replace('-', "+");
    shape == "0000+00+00T00:00:00+00:00" || shape == "0000+00+00T00:00:00Z"
}

/// Go: `TestApp_RunHelp`, `TestApp_RunNoArgs`, `TestVersionCommand` and
/// `TestVersionFlag_WithoutCommand`.
#[test]
fn shows_help_and_the_version() {
    let folder = project::empty_folder("help");
    let help = tool(&folder, "--help").worked();
    // The name of the program, also on Windows without `.exe`.
    let usage = "\nUsage: rustpackx-migration [OPTIONS] [COMMAND]\n";
    assert!(help.contains(usage), "{help}");
    assert!(help.contains("  migrate:rollback  Rollback the last batch of migrations\n"));
    assert_eq!(tool(&folder, "").worked(), help);
    assert_eq!(tool(&folder, "help").worked(), help);

    let version = concat!("rustpackx-migration ", env!("CARGO_PKG_VERSION"), "\n");
    for arguments in ["version", "--version", "--config none.json version"] {
        assert_eq!(tool(&folder, arguments).worked(), version);
    }
    let error = tool(&folder, "migrate:up").failed();
    assert!(error.contains("'migrate:up'"), "{error}");
}

#[test]
fn a_server_that_is_not_there_fails_at_once() {
    let config = r#"{"connections": {"main": {
        "driver": "postgres", "host": "127.0.0.1", "port": 1, "database": "x"
    }}}"#;
    let folder = folder_with("no_server", config);
    let start = Instant::now();
    // Before the question whether that is really what you want.
    let error = tool(&folder, "migrate:fresh").failed();
    let expected = "Error: connection \"main\": database connection failed: ";
    assert!(error.starts_with(expected), "{error}");
    assert!(start.elapsed() < Duration::from_secs(10));
}
