//! The files of `init`.

use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use super::generator::{FACTORIES, MIGRATIONS, SEEDERS, failed};
use super::say;
use crate::{Error, Result};

const FOLDERS: [&str; 4] = [
    "database/migrations",
    "database/seeders",
    "database/factories",
    "src/bin",
];

const PROGRAM: &str = r#"//! The command line tool for the database: `cargo run --bin migrator -- --help`.

#[path = "../../database/migrations/mod.rs"]
mod migrations;
#[path = "../../database/seeders/mod.rs"]
mod seeders;

#[tokio::main]
async fn main() -> std::process::ExitCode {
    rustpackx_migration::cli::run(migrations::all(), seeders::all()).await
}
"#;

const CONFIG: &str = r#"{
  "default": "default",
  "connections": {
    "default": {
      "driver": "mysql",
      "host": "${DB_HOST}",
      "port": 3306,
      "database": "${DB_DATABASE}",
      "username": "${DB_USERNAME}",
      "password": "${DB_PASSWORD}"
    }
  },
  "migration_dir": "database/migrations",
  "seeder_dir": "database/seeders",
  "factory_dir": "database/factories",
  "migration_table": "migrations",
  "log_level": "info"
}
"#;

/// The factories are a part of the seeders, because only those use them.
const FACTORIES_IN_SEEDERS: &str = "\
#[path = \"../factories/mod.rs\"]
mod factories;

";

/// Makes the folders and files of a new project in the current folder. A file that exists stays,
/// unless `force` is given.
pub(super) fn scaffold(force: bool) -> Result<()> {
    let dependencies = missing_dependencies()?;

    let folders = FOLDERS.map(native);
    for folder in &folders {
        fs::create_dir_all(folder).map_err(|error| failed("create", folder, &error))?;
    }

    let seeders = SEEDERS.replacen("rustpackx_migration", "{}rustpackx_migration", 1);
    let seeders = seeders.replacen("{}", FACTORIES_IN_SEEDERS, 1);
    // These lists have the work of the user, so nothing ever overwrites them.
    let lists = [
        ("database/migrations/mod.rs", MIGRATIONS),
        ("database/seeders/mod.rs", &seeders),
        ("database/factories/mod.rs", FACTORIES),
    ];
    let files = [("src/bin/migrator.rs", PROGRAM), ("migration.json", CONFIG)];
    let (mut created, mut skipped) = (Vec::new(), Vec::new());
    for (path, content) in lists {
        let path = native(path);
        if !path.exists() {
            write(&path, content)?;
            created.push(path);
        }
    }
    for (path, content) in files {
        let path = native(path);
        if path.exists() && !force {
            _ = writeln!(io::stderr(), "skipped: {} already exists", path.display());
            skipped.push(path);
        } else {
            write(&path, content)?;
            created.push(path);
        }
    }

    say!("Created directories:");
    for folder in &folders {
        say!("  {}{}", folder.display(), std::path::MAIN_SEPARATOR);
    }
    if !created.is_empty() {
        say!("\nCreated files:");
        for path in &created {
            say!("  {}", path.display());
        }
    }
    if !skipped.is_empty() {
        say!("\nSkipped files:");
        for path in &skipped {
            say!("  {} (already exists)", path.display());
        }
    }
    if !dependencies.is_empty() {
        say!("\nThe program needs these libraries:");
        for command in dependencies {
            say!("  {command}");
        }
    }
    Ok(())
}

/// With only one kind of separator on Windows.
fn native(path: &str) -> PathBuf {
    Path::new(path).components().collect()
}

fn write(path: &Path, content: &str) -> Result<()> {
    fs::write(path, content).map_err(|error| failed("write", path, &error))
}

/// Reads `Cargo.toml`, and returns the commands for what the program needs and is not in there.
fn missing_dependencies() -> Result<Vec<&'static str>> {
    let manifest = match fs::read_to_string("Cargo.toml") {
        Ok(manifest) => manifest,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(Error::other("no Cargo.toml found; run 'cargo init' first"));
        }
        Err(error) => return Err(failed("read", Path::new("Cargo.toml"), &error)),
    };
    if !manifest.lines().any(|line| line.trim() == "[package]") {
        return Err(Error::other(
            "Cargo.toml has no [package]; run init in the folder of a package, not in that of the \
             workspace",
        ));
    }
    let commands = [
        (
            "rustpackx-migration",
            "cargo add rustpackx-migration --features cli,mysql",
        ),
        (
            "sqlx",
            "cargo add sqlx --no-default-features --features mysql,runtime-tokio,tls-rustls-ring",
        ),
        ("tokio", "cargo add tokio --features macros,rt-multi-thread"),
    ];
    let missing = commands
        .into_iter()
        .filter(|(name, _)| !has_dependency(&manifest, name));
    Ok(missing.map(|(_, command)| command).collect())
}

/// Finds `name = "1"`, `name.workspace = true` and `[dependencies.name]`.
fn has_dependency(manifest: &str, name: &str) -> bool {
    manifest.lines().map(str::trim).any(|line| {
        let after = line.strip_prefix(name);
        after.is_some_and(|after| after.starts_with([' ', '=', '.']))
            || line.ends_with(&format!("dependencies.{name}]"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_dependency() {
        for line in [
            "tokio = \"1\"",
            "  tokio=\"1\"",
            "tokio.workspace = true",
            "[dependencies.tokio]",
            "[target.'cfg(unix)'.dependencies.tokio]",
        ] {
            let manifest = format!("[package]\nname = \"a\"\n\n[dependencies]\n{line}\n");
            assert!(has_dependency(&manifest, "tokio"), "{line}");
        }
        for line in [
            "",
            "tokio-util = \"1\"",
            "# tokio = \"1\"",
            "sqlx = { version = \"0.9\", features = [\"runtime-tokio\"] }",
            "[dependencies.tokio-util]",
        ] {
            assert!(!has_dependency(line, "tokio"), "{line}");
        }
    }
}
