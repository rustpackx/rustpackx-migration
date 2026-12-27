//! What can be on the command line.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::builder::BoolishValueParser;
use clap::{ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand};

use crate::duration;

/// Database migrations and seeders for PostgreSQL, MySQL and SQLite
#[derive(Debug, Parser)]
#[command(name = "rustpackx-migration", version, args_override_self = true)]
pub(super) struct Args {
    /// The configuration file
    #[arg(
        long,
        global = true,
        value_name = "FILE",
        default_value = "migration.json"
    )]
    pub(super) config: PathBuf,

    #[command(subcommand)]
    pub(super) command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub(super) enum Command {
    /// Scaffold a new project
    Init {
        /// Overwrite existing files, but never a list of migrations, seeders or factories
        #[arg(long)]
        force: bool,
    },
    /// Run all pending migrations
    Migrate {
        #[command(flatten)]
        dry_run: DryRun,
        #[command(flatten)]
        lock: Lock,
    },
    /// Rollback the last batch of migrations
    #[command(name = "migrate:rollback")]
    MigrateRollback {
        /// Number of migrations to roll back (0 = last batch)
        #[arg(long, value_name = "NUMBER", default_value_t = 0)]
        step: usize,
        #[command(flatten)]
        dry_run: DryRun,
        #[command(flatten)]
        lock: Lock,
    },
    /// Rollback all migrations
    #[command(name = "migrate:reset")]
    MigrateReset {
        #[command(flatten)]
        force: Force,
        #[command(flatten)]
        dry_run: DryRun,
        #[command(flatten)]
        lock: Lock,
    },
    /// Reset and re-run all migrations
    #[command(name = "migrate:refresh")]
    MigrateRefresh {
        #[command(flatten)]
        dry_run: DryRun,
        #[command(flatten)]
        lock: Lock,
    },
    /// Drop all tables and re-run all migrations
    #[command(name = "migrate:fresh")]
    MigrateFresh {
        #[command(flatten)]
        force: Force,
        #[command(flatten)]
        dry_run: DryRun,
        #[command(flatten)]
        lock: Lock,
    },
    /// Show the status of each migration
    #[command(name = "migrate:status")]
    MigrateStatus {
        /// Exit with status 1 if any migration is pending
        #[arg(long)]
        check: bool,
    },
    /// Create the migration tracking table
    #[command(name = "migrate:install")]
    MigrateInstall {
        #[command(flatten)]
        lock: Lock,
    },
    /// Generate a new migration file
    #[command(name = "make:migration")]
    MakeMigration {
        /// What it does, such as create_users_table
        name: String,
        /// The table to create
        #[arg(long, value_name = "TABLE")]
        create: Option<String>,
        /// The table to alter
        #[arg(long, value_name = "TABLE")]
        table: Option<String>,
    },
    /// Generate a new seeder file
    #[command(name = "make:seeder")]
    MakeSeeder {
        /// What it adds, such as users
        name: String,
    },
    /// Generate a new factory file
    #[command(name = "make:factory")]
    MakeFactory {
        /// What it makes, such as user
        name: String,
    },
    /// Run database seeders
    #[command(name = "db:seed")]
    Seed {
        /// Only this seeder, after those that it depends on
        #[arg(long, value_name = "SEEDER")]
        class: Option<String>,
        /// Only the seeders with this tag, after those that they depend on
        #[arg(long)]
        tag: Option<String>,
        #[command(flatten)]
        lock: Lock,
    },
    /// Rollback a specific database seeder
    #[command(name = "db:seed:rollback")]
    SeedRollback {
        /// The seeder to roll back (required)
        #[arg(long, value_name = "SEEDER")]
        class: Option<String>,
        #[command(flatten)]
        lock: Lock,
    },
    /// Truncate a specific seeder table
    #[command(name = "db:seed:truncate")]
    SeedTruncate {
        /// The table to truncate (required)
        #[arg(long)]
        table: Option<String>,
        #[command(flatten)]
        lock: Lock,
    },
    /// Show the version
    Version,
}

#[derive(Debug, clap::Args)]
pub(super) struct Force {
    /// Force the operation to run without confirmation
    #[arg(long)]
    pub(super) force: bool,
}

#[derive(Debug, clap::Args)]
pub(super) struct DryRun {
    /// Show SQL without executing
    #[arg(long)]
    pub(super) dry_run: bool,
}

#[derive(Debug, clap::Args)]
pub(super) struct Lock {
    /// How long to wait for the migration lock held by another process (e.g. 30s, 2m)
    #[arg(long, value_name = "DURATION", default_value = "30s", value_parser = parse_duration)]
    pub(super) lock_timeout: Duration,
    /// Do not take the cross-process migration lock
    #[arg(long)]
    pub(super) no_lock: bool,
}

fn parse_duration(text: &str) -> Result<Duration, &'static str> {
    duration::parse(text).ok_or("it has to look like 30s or 2m")
}

impl Args {
    pub(super) fn read(args: impl IntoIterator<Item = OsString>) -> clap::error::Result<Self> {
        Self::from_arg_matches(&Self::parser().try_get_matches_from(args)?)
    }

    pub(super) fn print_help() {
        // An output that is closed is not a reason to fail.
        _ = Self::parser().print_help();
    }

    /// Go also accepts `--force=true` and `--force=false`, so every switch gets a value that can
    /// be left out.
    fn parser() -> clap::Command {
        // The name of the program, without the `.exe` of Windows.
        let program = std::env::args_os().next().map(PathBuf::from);
        let program = program.as_deref().and_then(Path::file_stem);
        let program = program.unwrap_or("migrator".as_ref()).to_string_lossy();
        let command = Self::command().bin_name(program.into_owned());
        command.mut_subcommands(|command| {
            command.mut_args(|arg| match arg.get_action() {
                ArgAction::SetTrue => arg
                    .action(ArgAction::Set)
                    .num_args(0..=1)
                    .require_equals(true)
                    .default_value("false")
                    .default_missing_value("true")
                    .value_parser(BoolishValueParser::new())
                    .value_name("BOOL")
                    .hide_default_value(true),
                _ => arg,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> clap::error::Result<Args> {
        let words = ["migrator"].into_iter().chain(line.split_whitespace());
        Args::read(words.map(OsString::from))
    }

    #[test]
    fn the_definition_is_valid() {
        Args::parser().debug_assert();
    }

    /// Go: `TestProperty1_ValidCommandRouting`. The names are those of the Go version.
    #[test]
    fn has_all_commands() {
        let parser = Args::parser();
        let names: Vec<_> = parser.get_subcommands().map(|c| c.get_name()).collect();
        let expected = [
            "init",
            "migrate",
            "migrate:rollback",
            "migrate:reset",
            "migrate:refresh",
            "migrate:fresh",
            "migrate:status",
            "migrate:install",
            "make:migration",
            "make:seeder",
            "make:factory",
            "db:seed",
            "db:seed:rollback",
            "db:seed:truncate",
            "version",
        ];
        assert_eq!(names, expected);
        for command in parser.get_subcommands() {
            assert!(command.get_about().is_some(), "{}", command.get_name());
        }
    }

    fn rollback(line: &str) -> (usize, bool, Duration, bool) {
        match read(line).expect(line).command {
            Some(Command::MigrateRollback {
                step,
                dry_run,
                lock,
            }) => (step, dry_run.dry_run, lock.lock_timeout, lock.no_lock),
            other => panic!("{line}: {other:?}"),
        }
    }

    /// Go: `TestProperty3_FlagParsingCorrectness` and `TestLockSettingsFromFlags`.
    #[test]
    fn reads_flags() {
        let half_a_minute = Duration::from_secs(30);
        let expected = (0, false, half_a_minute, false);
        assert_eq!(rollback("migrate:rollback"), expected);
        for line in [
            "migrate:rollback --step 2 --dry-run --lock-timeout 1m30s --no-lock",
            "migrate:rollback --no-lock=true --lock-timeout=90s --dry-run=1 --step=2",
            // The last one counts.
            "migrate:rollback --step 5 --step 2 --dry-run=false --dry-run --lock-timeout 1s \
             --lock-timeout 90s --no-lock",
        ] {
            let expected = (2, true, Duration::from_secs(90), true);
            assert_eq!(rollback(line), expected, "{line}");
        }
        let off = rollback("migrate:rollback --dry-run=false --no-lock=F --lock-timeout=-5s");
        assert_eq!(off, (0, false, Duration::ZERO, false));
    }

    /// Go: `TestRouter_FlagsAroundPositionalArguments`.
    #[test]
    fn flags_can_be_anywhere() {
        for line in [
            "make:migration add_a --table users --config x.json",
            "make:migration --table=users add_a --config=x.json",
            "--config x.json make:migration --table users -- add_a",
            "--config other.json make:migration add_a --config x.json --table users",
        ] {
            let args = read(line).expect(line);
            assert_eq!(args.config, PathBuf::from("x.json"), "{line}");
            let Some(Command::MakeMigration {
                name,
                create,
                table,
            }) = args.command
            else {
                panic!("{line}");
            };
            let found = (name.as_str(), create, table.as_deref());
            assert_eq!(found, ("add_a", None, Some("users")), "{line}");
        }
        let args = read("migrate").expect("valid");
        assert_eq!(args.config, PathBuf::from("migration.json"));
    }

    /// Go: `TestCommands_RejectArgumentsTheyWouldIgnore`,
    /// `TestRouter_UnknownFlagAfterPositionalArgument` and `TestLockFlags_OnWritingCommandsOnly`.
    /// `migrate:rollback 2` would undo the whole last batch, and `migrate:fresh --force false`
    /// would drop every table.
    #[test]
    fn refuses_what_it_would_ignore() {
        for line in [
            "migrate 2",
            "migrate:rollback 2",
            "migrate:rollback --step",
            "migrate:rollback --step abc",
            "migrate:rollback --step=-1",
            "migrate:rollback -step 2",
            "migrate:reset now",
            "migrate:refresh now",
            "migrate:refresh --force",
            "migrate:fresh --force false",
            "migrate:fresh --force=maybe",
            "migrate:status now",
            "migrate:status --no-lock",
            "migrate:status --lock-timeout 1s",
            "migrate:install now",
            "migrate:install --dry-run",
            "migrate --lock-timeout 5",
            "db:seed UserSeeder",
            "db:seed:rollback UserSeeder",
            "db:seed:truncate users",
            "init now",
            "init --no-lock",
            "version now",
            "make:migration",
            "make:migration a b",
            "make:migration a --unknown",
            "make:seeder",
            "make:seeder a --no-lock",
            "make:factory a b",
            "migrate --config",
            "unknown",
        ] {
            let error = read(line).expect_err(line);
            assert!(error.use_stderr(), "{line}: {error}");
        }
    }
}
