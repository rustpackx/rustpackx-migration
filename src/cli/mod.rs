//! The command line tool, as a part of your own program: it has to contain your migrations and
//! seeders. `init` writes that program to `src/bin/migrator.rs`:
//!
//! ```ignore
//! #[path = "../../database/migrations/mod.rs"]
//! mod migrations;
//! #[path = "../../database/seeders/mod.rs"]
//! mod seeders;
//!
//! #[tokio::main]
//! async fn main() -> std::process::ExitCode {
//!     rustpackx_migration::cli::run(migrations::all(), seeders::all()).await
//! }
//! ```
//!
//! Then `cargo run --bin migrator -- --help` lists the commands. They read
//! [`migration.json`](crate::config).

mod args;
mod generator;
mod init;
mod log;

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use args::{Args, Command, DryRun, Lock};
use generator::Change;

use crate::config::Config;
use crate::database::Manager;
use crate::seeder::{Registry, Runner, Seeders};
use crate::{Db, Direction, Error, MigrationStatus, Migrations, Migrator, Result, duration};

/// Prints a line. An output that is closed, such as with `| head`, is not a reason to stop halfway.
macro_rules! say {
    ($($text:tt)*) => {
        _ = writeln!(io::stdout(), $($text)*)
    };
}
use say;

/// Does what the arguments of the program say. The result is the exit code: 0, or 1 for every
/// error.
pub async fn run(migrations: Migrations, seeders: Seeders) -> ExitCode {
    let args = match Args::read(std::env::args_os()) {
        Ok(args) => args,
        Err(error) => {
            _ = error.print();
            // It is not an error when it is the text of `--help` or `--version`.
            return ExitCode::from(u8::from(error.use_stderr()));
        }
    };
    let Some(command) = args.command else {
        Args::print_help();
        return ExitCode::SUCCESS;
    };
    match execute(command, &args.config, migrations, seeders).await {
        Ok(code) => code,
        Err(error) => {
            _ = writeln!(io::stderr(), "Error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn execute(
    command: Command,
    config: &Path,
    migrations: Migrations,
    seeders: Seeders,
) -> Result<ExitCode> {
    let load = || App::load(config, migrations, seeders);
    match command {
        Command::Init { force } => init::scaffold(force)?,
        Command::Version => say!("rustpackx-migration {}", env!("CARGO_PKG_VERSION")),
        Command::MakeMigration {
            name,
            create,
            table,
        } => {
            let change = match (given(create), given(table)) {
                (Some(_), Some(_)) => {
                    let problem = "--create and --table cannot be used together";
                    return Err(Error::other(problem));
                }
                (Some(table), None) => Change::Create(table),
                (None, Some(table)) => Change::Alter(table),
                (None, None) => Change::Other,
            };
            let folder = settings(config)?.migration_dir;
            let path = generator::migration(&folder, &name, &change)?;
            say!("Created migration: {}", path.display());
        }
        Command::MakeSeeder { name } => {
            let path = generator::seeder(&settings(config)?.seeder_dir, &name)?;
            say!("Created seeder: {}", path.display());
        }
        Command::MakeFactory { name } => {
            let path = generator::factory(&settings(config)?.factory_dir, &name)?;
            say!("Created factory: {}", path.display());
        }
        Command::Migrate { dry_run, lock } => {
            let run = async |migrator: &Migrator| migrator.up().await;
            load()?.migrate(&lock, &dry_run, None, UP, run).await?;
        }
        Command::MigrateRollback {
            step,
            dry_run,
            lock,
        } => {
            let run = async |migrator: &Migrator| migrator.rollback(step).await;
            load()?.migrate(&lock, &dry_run, None, DOWN, run).await?;
        }
        Command::MigrateReset {
            force,
            dry_run,
            lock,
        } => {
            let question = "Are you sure you want to rollback all migrations?";
            let question = (!force.force).then_some(question);
            let run = async |migrator: &Migrator| migrator.reset().await;
            load()?
                .migrate(&lock, &dry_run, question, DOWN, run)
                .await?;
        }
        Command::MigrateRefresh { dry_run, lock } => {
            let run = async |migrator: &Migrator| migrator.refresh().await;
            load()?.migrate(&lock, &dry_run, None, UP, run).await?;
        }
        Command::MigrateFresh {
            force,
            dry_run,
            lock,
        } => {
            let question = "Are you sure you want to drop all tables and re-run all migrations?";
            let question = (!force.force).then_some(question);
            let run = async |migrator: &Migrator| migrator.fresh().await;
            load()?.migrate(&lock, &dry_run, question, UP, run).await?;
        }
        Command::MigrateStatus { check } => {
            let app = load()?.connect(None).await?;
            let status = app.migrator.status().await;
            app.manager.close().await;
            let status = status?;
            print_status(&status);
            let pending = status.iter().filter(|migration| !migration.applied).count();
            if check && pending > 0 {
                _ = writeln!(io::stderr(), "{pending} migration(s) pending");
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::MigrateInstall { lock } => {
            let app = load()?.connect(Some(&lock)).await?;
            let installed = app.migrator.install().await;
            app.manager.close().await;
            installed?;
        }
        Command::Seed { class, tag, lock } => {
            let (class, tag) = (given(class), given(tag));
            if class.is_some() && tag.is_some() {
                return Err(Error::other("--class and --tag cannot be used together"));
            }
            let run = async |runner: &Runner| match (&class, &tag) {
                (Some(class), _) => runner.run(class).await,
                (None, Some(tag)) => runner.run_by_tag(tag).await,
                (None, None) => runner.run_all().await,
            };
            load()?.seed(&lock, run).await?;
        }
        Command::SeedRollback { class, lock } => {
            let class = given(class).ok_or_else(|| Error::other("--class flag is required"))?;
            let run = async |runner: &Runner| runner.rollback(&class).await;
            load()?.seed(&lock, run).await?;
        }
        Command::SeedTruncate { table, lock } => {
            let table = given(table).ok_or_else(|| Error::other("--table flag is required"))?;
            let run = async |runner: &Runner| runner.truncate(&table).await;
            load()?.seed(&lock, run).await?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `--class=` is the same as no `--class`.
fn given(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.is_empty())
}

/// What to say when there was nothing to do.
const UP: &str = "Nothing to migrate.";
const DOWN: &str = "Nothing to roll back.";

struct App {
    config: Config,
    manager: Manager,
    migrations: Migrations,
    seeders: Seeders,
}

struct Connected {
    manager: Manager,
    db: Db,
    migrator: Migrator,
    seeders: Seeders,
}

impl App {
    fn load(path: &Path, migrations: Migrations, seeders: Seeders) -> Result<Self> {
        let config = match Config::load(path) {
            Err(error) if is_missing(&error) => {
                let config = Config::from_env().map_err(cannot_load)?;
                if config.connections.is_empty() {
                    return Err(Error::other(format!(
                        "config file {:?} not found, and no GOMIGRATE_DB_* environment variables \
                         are set",
                        path.display().to_string()
                    )));
                }
                config
            }
            config => config.map_err(cannot_load)?,
        };
        let manager = config.manager()?;
        log::start(&config);
        Ok(Self {
            config,
            manager,
            migrations,
            seeders,
        })
    }

    async fn connect(self, lock: Option<&Lock>) -> Result<Connected> {
        let db = self.manager.default_connection().await?;
        let mut migrator = Migrator::new(db.clone()).with_table_name(self.config.migration_table);
        if let Some(lock) = lock {
            migrator = migrator.with_lock_timeout(lock.lock_timeout);
            if lock.no_lock {
                migrator = migrator.without_lock();
            }
        }
        migrator.register_all(self.migrations)?;
        Ok(Connected {
            manager: self.manager,
            db,
            migrator,
            seeders: self.seeders,
        })
    }

    /// Runs migrations, and prints a line for each one, or `nothing`. When there is a question,
    /// it first needs a yes, unless it is a dry-run.
    async fn migrate(
        self,
        lock: &Lock,
        dry_run: &DryRun,
        question: Option<&str>,
        nothing: &str,
        operation: impl AsyncFnOnce(&Migrator) -> Result<()>,
    ) -> Result<()> {
        let dry_run = dry_run.dry_run;
        let app = self.connect(Some(lock)).await?;
        let count = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&count);
        let mut migrator = app.migrator.with_progress(move |event| {
            counter.fetch_add(1, Ordering::Relaxed);
            if !dry_run {
                let label = match event.direction {
                    Direction::Up => "Migrated:   ",
                    Direction::Down => "Rolled back:",
                };
                let millis = event.duration.as_secs_f64() * 1000.0;
                let time = duration::show(Duration::from_millis(millis.round() as u64));
                say!("{label} {} ({time})", event.name);
            }
        });
        if dry_run {
            migrator = migrator.with_dry_run(io::stdout());
        }
        let result = match question {
            Some(question) if !dry_run => confirm(question),
            _ => Ok(true),
        };
        let result = match result {
            Ok(true) => operation(&migrator).await,
            other => other.map(|_| ()),
        };
        app.manager.close().await;
        result?;
        if count.load(Ordering::Relaxed) == 0 {
            say!("{}{nothing}", if dry_run { "-- " } else { "" });
        }
        Ok(())
    }

    /// Runs seeders with the lock of the migrations.
    async fn seed(
        self,
        lock: &Lock,
        operation: impl AsyncFnOnce(&Runner) -> Result<()>,
    ) -> Result<()> {
        let app = self.connect(Some(lock)).await?;
        let mut registry = Registry::new();
        registry.register_all(app.seeders)?;
        let lock = app.migrator.lock().await?;
        let result = operation(&Runner::new(registry, app.db)).await;
        if let Err(error) = lock.release().await {
            tracing::error!("{error}");
        }
        app.manager.close().await;
        result
    }
}

/// The configuration for a command that needs no database. It works before the variables for the
/// database are there.
fn settings(path: &Path) -> Result<Config> {
    match Config::load_settings(path) {
        Err(error) if is_missing(&error) => Config::from_env().map_err(cannot_load),
        config => config.map_err(cannot_load),
    }
}

/// Only a file that does not exist is replaced by variables. Any other problem has to be seen.
fn is_missing(error: &Error) -> bool {
    matches!(error, Error::ReadConfig { source, .. } if source.kind() == io::ErrorKind::NotFound)
}

#[expect(clippy::needless_pass_by_value, reason = "for `map_err`")]
fn cannot_load(error: Error) -> Error {
    Error::other(format!("load config: {error}"))
}

/// Asks for a yes. Without a terminal there is no answer, which is an error.
fn confirm(question: &str) -> Result<bool> {
    let mut output = io::stdout();
    _ = write!(output, "{question} [y/N]: ").and_then(|()| output.flush());
    let mut answer = String::new();
    let length = io::stdin()
        .lock()
        .read_line(&mut answer)
        .map_err(Error::other)?;
    if length == 0 {
        return Err(Error::other(
            "no answer: the input is not interactive; use --force to run without confirmation",
        ));
    }
    let yes = matches!(answer.trim().to_lowercase().as_str(), "y" | "yes");
    if !yes {
        say!("Operation cancelled.");
    }
    Ok(yes)
}

/// Prints a table with the same spaces as in Go.
fn print_status(status: &[MigrationStatus]) {
    let rows = status.iter().map(|migration| {
        let state = if migration.applied {
            "Applied"
        } else {
            "Pending"
        };
        let batch = migration.batch.map(|batch| batch.to_string());
        let time = migration.applied_at.clone();
        [
            migration.name.clone(),
            state.to_owned(),
            batch.unwrap_or_default(),
            time.unwrap_or_default(),
        ]
    });
    let header = ["Migration", "Status", "Batch", "Applied At"].map(str::to_owned);
    let rows: Vec<_> = std::iter::once(header).chain(rows).collect();
    let width = |column: usize| rows.iter().map(|row| row[column].len()).max().unwrap_or(0) + 3;
    let (first, second, third) = (width(0), width(1), width(2));
    for [name, state, batch, time] in &rows {
        say!("{name:first$}{state:second$}{batch:third$}{time}");
    }
}
