//! A package like that of an application, which uses this library.

#![allow(dead_code, reason = "not every test file uses everything")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const REPOSITORY: &str = env!("CARGO_MANIFEST_DIR");

/// A folder without any files, which is not that of another test.
pub fn empty_folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).expect("remove the folder of the last run");
    }
    fs::create_dir_all(&folder).expect("a folder");
    folder
}

/// Writes a `Cargo.toml` where every warning is an error.
pub fn write_manifest(folder: &Path, name: &str, more: &str) {
    let manifest = format!(
        r#"[package]
name = "{name}"
version = "0.0.0"
edition = "2024"

[workspace]

[dependencies]
rustpackx-migration = {{ path = {REPOSITORY:?}, features = ["cli", "mysql", "postgres", "sqlite"] }}
sqlx = {{ version = "0.9", default-features = false, features = ["runtime-tokio", "tls-rustls-ring"] }}
tokio = {{ version = "1.55", features = ["macros", "rt-multi-thread"] }}

[lints.rust]
warnings = "deny"

[profile.dev.package."*"]
debug = false
{more}"#
    );
    fs::write(folder.join("Cargo.toml"), manifest).expect("Cargo.toml");
    // The same versions, which are already on this computer.
    let lock = Path::new(REPOSITORY).join("Cargo.lock");
    fs::copy(lock, folder.join("Cargo.lock")).expect("Cargo.lock");
}

/// Cargo itself, in the folder of a package.
pub fn cargo(folder: &Path) -> Command {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| env!("CARGO").into());
    let mut command = Command::new(cargo);
    command.current_dir(folder);
    // `cargo test` sets these for the test. The crate `ring` compiles again when they are not the
    // same as last time, and then everything that uses it does too.
    for (name, _) in env::vars_os() {
        let name = name.to_string_lossy();
        if name.starts_with("CARGO_PKG_") || name.starts_with("CARGO_MANIFEST_") {
            command.env_remove(&*name);
        }
    }
    command
}

/// Compiles the package, and returns the path of one of its programs.
pub fn build(folder: &Path, program: &str) -> PathBuf {
    // All packages share the libraries that are compiled.
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("build");
    let output = cargo(folder)
        .args(["build", "--offline", "--quiet", "--bin", program])
        .arg("--target-dir")
        .arg(&target)
        .output()
        .expect("cargo");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    let name = format!("{program}{}", env::consts::EXE_SUFFIX);
    target.join("debug").join(name)
}
