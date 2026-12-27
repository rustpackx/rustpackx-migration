# Changelog

## 0.1.0 - 2026-12-27

- Schema builder for PostgreSQL, MySQL and SQLite: `Schema`, `Blueprint` and `Db`.
- Migrator: `Migrator` with `up`, `rollback`, `reset`, `refresh`, `fresh`, `status`, `install` and
  `lock`, the trait `Migration`, and the macro `migrations!`. It has a lock between processes,
  hooks, progress and a dry-run, and can go on with a database of go-migration.
- An example with Axum.
