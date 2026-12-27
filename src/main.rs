//! The command line tool without any migrations, for `init` in a new project. The program that
//! `init` writes has the migrations of that project.

use std::process::ExitCode;

use rustpackx_migration::Migrations;
use rustpackx_migration::seeder::Seeders;

#[tokio::main]
async fn main() -> ExitCode {
    rustpackx_migration::cli::run(Migrations::new(), Seeders::new()).await
}
