# rustpackx-migration

The Rust version of go-migration v1.5.0. It has to do the same: the same names in the style of
Rust, the same SQL, defaults, messages and exit codes. `PARITY.md` lists every public part of the
Go version and what became of it.

`PLAN.md` (in Indonesian, not in Git) has all decisions, and the stages M1 to M5. Its decisions are
final. `CLAUDE.local.md` (not in Git) has what is special about the computer you work on.

## How to work

1. Read `PLAN.md` to the end, then do the first stage that is not finished.
2. Do one stage, then stop and report.
3. Read the Go code of the part you are going to write, not only its documentation. When they
   differ, the code is right. Never change the Go code.
4. A new feature of the Go version goes into `PARITY.md` first, and then into the code.

## Git and publishing

- Commit only when asked, and **without** a `Co-Authored-By` line or a note that AI made it.
- Never push, create a repository on GitHub, or run `cargo publish` without approval. A version on
  crates.io cannot be deleted.
- `PLAN.md` is never pushed. `README.md` has to be complete without it.

## Commands

```sh
docker compose up --detach --wait   # PostgreSQL on port 5434, MySQL on 3308
cargo test --all-features
cargo test --all-features --test interop -- --ignored   # Go and Rust on one database; needs Go
cargo clippy --all-features --all-targets -- -D warnings
cargo fmt
docker compose down
```

Always use `--all-features`: without a database the library does not compile.

## Tests

- `tests/golden/go` is written by `tools/golden`, and never by hand:
  `cd tools/golden && go run . ../../tests/golden/go`.
- A result that is different on purpose goes into `tests/golden/rust` by hand, and its reason into
  `PARITY.md`.
- A new case goes into `tools/golden/main.go` and `tests/support/cases.rs` with the same name, or
  into `tools/golden/dry_run.go` and `tests/dry_run.rs`.
- `tests/golden/cli` has what the command line tool of Go shows. `tests/interop.rs` writes it, with
  `UPDATE_GOLDEN=1`. A new command goes into the list in `tests/support/commands.rs`.
- `tests/factory.rs` has the values of the seed 42. They never change, also not in a new version.
- `tools/interop` has the same migrations as `tests/support/migrations.rs`, and the same seeders as
  `tests/support/program.rs`.
- The name of a test is also the name of its database, so keep it short: MySQL allows 64
  characters, and 64 for the name of a lock.
- Every difference in section 6 of the plan, and every lesson in section 5, has its own test.
- Check that a new test fails without the code that it tests.
- Use `127.0.0.1` and not `localhost`, which can add 2 seconds to every connection on Windows.
