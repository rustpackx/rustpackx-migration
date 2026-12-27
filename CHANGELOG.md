# Changelog

## 0.1.0 - 2026-12-28

- Schema builder for PostgreSQL, MySQL and SQLite: `Schema`, `Blueprint` and `Db`.
- Migrator: `Migrator` with `up`, `rollback`, `reset`, `refresh`, `fresh`, `status`, `install` and
  `lock`, the trait `Migration`, and the macro `migrations!`. It has a lock between processes,
  hooks, progress and a dry-run, and can go on with a database of go-migration.
- Seeders: the trait `Seeder`, `Runner` with `run_all`, `run`, `run_by_tag`, `rollback` and
  `truncate`, and the macro `seeders!`.
- `Db::create_many` with the macro `record!`, for many rows with few statements.
- Factories with states, and a faker that makes the same data for the same seed.
- Command line tool, with the feature `cli`: `cli::run` in a program with your migrations. It has the
  15 commands of go-migration, with the same flags, output and exit codes. `init` and `make:*` write
  Rust files that compile.
- Configuration in `migration.json`, the same file as that of go-migration, or in `GOMIGRATE_*`
  variables: `config::Config`.
- Several databases with names: `database::Manager`.
- `Schema::dialect`, for a migration with other SQL on every database.
- [Documentation](docs/index.md) with the same pages as that of go-migration.
- Examples with Axum, with Actix Web, and without a framework.
