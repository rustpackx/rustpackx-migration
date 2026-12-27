# Compared with go-migration v1.5.0

What every public part of [go-migration](https://github.com/gopackx/go-migration) v1.5.0
(`9032441`) became in Rust: **same**, **replaced** (by what), or **not needed** (why).

"Same" means the same name in the style of Rust (`RenameColumn` is `rename_column`), and the same
SQL. `tools/golden` writes the SQL of the Go version to `tests/golden/go`, and the tests compare
with it, letter by letter. Those files are never changed by hand.

## `pkg/schema`

### `Blueprint`

| Go | Rust | |
|---|---|---|
| `ID`, `String`, `Char`, `Text`, `MediumText`, `LongText`, `TinyInt`, `SmallInt`, `Integer`, `BigInteger`, `Decimal`, `Float`, `Boolean`, `Date`, `Timestamp`, `UUID`, `JSON`, `Binary` | same | |
| `Enum` | same | It is called `enum_`, because `enum` is a word of Rust |
| `Timestamps`, `SoftDeletes` | same | |
| `Index`, `UniqueIndex`, `FulltextIndex`, `SpatialIndex` | same | The columns are a list: `index(["a", "b"])` |
| `Foreign` | same | |
| `DropColumn`, `RenameColumn`, `DropIndex`, `DropForeign` | same | |
| `NewBlueprint`, `Table`, `Columns`, `AlterColumns`, `Indexes`, `ForeignKeys`, `Commands` | not needed | Only the grammars use them, and those are not public |

### Columns, indexes and foreign keys

| Go | Rust | |
|---|---|---|
| `ColumnDefinition`: `Nullable`, `Default`, `DefaultRaw`, `Primary`, `Unique`, `Unsigned`, `AutoIncrement` | same | |
| `IndexDefinition`: `Named` | same | |
| `ForeignKeyDefinition`: `References`, `On`, `OnDeleteAction`, `OnUpdateAction` | same | |
| The fields of these three | not needed | Only the grammars use them |
| `ColumnType`, `IndexType`, `Command`, `CommandType` | not needed | Only the grammars use them |
| `RawExpression`, `Raw` | replaced | `default_raw` |

`Default` accepts any value in Go. In Rust it accepts everything that is `Into<DefaultValue>`:

| Go | Rust |
|---|---|
| Strings, booleans, integers, floats | same, with the same way to write a float (`1e+06`) |
| A nil pointer | `None` |
| `time.Time` | `time::OffsetDateTime`, with the feature `time` |
| A type of your own, such as `type Status string` | `impl From<Status> for DefaultValue` |
| `driver.Valuer`, `[]byte` | not needed: pass the text, such as `uuid.to_string()` |

### `Builder`

| Go | Rust | |
|---|---|---|
| `Create`, `Alter`, `Drop`, `DropIfExists`, `Rename`, `HasTable`, `HasColumn` | same | On `Schema` |
| `RawExec` | same | One text for each call. It may contain several statements |
| `NewBuilder`, `Executor` | replaced | `Schema::from(&mut *connection)`, also for a transaction |
| `DryRunExecutor` | replaced | `Migrator::with_dry_run` |
| `RecordingExecutor` | not needed | The error of a migration has the statement that failed |
| `Grammar`, `QuoteQualified`, `SplitQualified` | not needed | The database is known from the connection |

## `pkg/schema/grammars`

| Go | Rust | |
|---|---|---|
| `PostgresGrammar`, `MySQLGrammar`, `SQLiteGrammar`, and their `New...` | not needed | The database is known from the connection |
| `ErrUnsupportedType` | not needed | A column cannot have an unknown type in Rust |

## `pkg/migrator`

### `Migrator`

| Go | Rust | |
|---|---|---|
| `New` | same | `Migrator::new(pool)` |
| `Register` | same | |
| `Up`, `Rollback`, `Reset`, `Refresh`, `Fresh`, `Status`, `Lock` | same | |
| `BeforeMigrate`, `AfterMigrate`, `HookFunc`, `AfterHookFunc` | same | Hooks are `async` |
| `WithTableName`, `WithLockTimeout`, `WithoutLock`, `WithProgress`, `WithDryRun`, `Option` | same | Methods of `Migrator` |
| `WithGrammar`, `ResolveGrammar` | not needed | The database is known from the pool |
| `WithLogger`, `Logger` | replaced | The crate `tracing`, with the level error |
| `AutoRegister`, `AutoDiscover`, `WithAutoDiscover`, `GetAutoRegistered`, `ResetAutoRegistry` | replaced | The macro `migrations!` and `register_all`. Rust runs nothing before `main` |
| `DefaultLockTimeout` | same | `Migrator::DEFAULT_LOCK_TIMEOUT` |
| `Tracker.EnsureTable`, for `migrate:install` | replaced | `Migrator::install` |

### Other types

| Go | Rust | |
|---|---|---|
| `Migration` | same | A trait with `async fn` |
| `TransactionOption` | replaced | The method `Migration::disable_transaction` |
| `MigrationStatus` | same | `batch` is an `Option`, and `applied_at` a text such as `2026-12-27 13:20:48` |
| `ProgressEvent`, `ProgressFunc` | same | `direction` is the enum `Direction` |
| `MigrationError` | same | It also has the `direction` |
| `Registry`, `Tracker`, `BatchManager`, `Runner`, `HookManager`, `MigrationRecord`, `AfterMigrateFunc` | not needed | Only the migrator uses them |

### Errors

| Go | Rust |
|---|---|
| `ErrMigrationNotFound`, `ErrDuplicateMigration`, `ErrInvalidMigrationName`, `ErrTrackingTable`, `ErrLockTimeout`, `ErrTransactionFailed` | same, as variants of `Error` |
| Errors without a name: a hook, a pool that is too small, the lock, a missing tracking table in a dry-run, dropping all tables | `BeforeHook`, `PoolTooSmall`, `Lock`, `TrackingTableMissing`, `DropAllTables` |
| `ErrConnectionFailed`, `ErrConnectionNotFound` | later, together with the connections |
| `ErrDuplicateSeeder`, `ErrInvalidSeederName`, `ErrCircularDependency`, `ErrSeederNotFound` | later, together with the seeders |
| `ErrUnsupportedType` | not needed |

## Other packages

`pkg/seeder`, `pkg/database`, `pkg/config` and `pkg/cli` are not there yet.

## Different on purpose

The SQL that differs is in `tests/golden/rust`, written by hand.

| Go | Rust | Why |
|---|---|---|
| The error of a foreign key without a table shows `Foreign("a").References("id").On("users")` | `foreign("a").references("id").on("users")` | It shows what to write |

A negative length or scale is an error of the compiler in Rust. Go uses the default value. The same
goes for a negative number of steps in `rollback`, which is an error when it runs in Go.

The migrator:

| Go | Rust | Why |
|---|---|---|
| `migration "x" up: migration "x" failed`, and `at column 19` | `migration "x" up failed`, and `character 19` | It says everything once. PostgreSQL counts from the start of the statement, and not of the line |
| `SQL` in the error is the last statement, also when that one worked | Only a statement that the database refused | A migration can fail for a reason of its own, after SQL that was fine |
| `refresh reset phase:` and `refresh up phase:` in front of an error | Nothing | The direction in the error tells it |
| A migration without a transaction can use several connections | One connection for the whole migration | A `SET` counts for the next statement too |
| A dry-run ignores that its output cannot be written | An error | Otherwise a part of the SQL is missing without a word |
| `migrate:install` has no dry-run | `install` writes the SQL | The same as the other methods |
| The lock is released with the function that `Lock` returns, and kept when that is forgotten | Dropping it closes its connection, which releases the lock | A future in Rust can stop at every `await` |

## Tests of Go

| Go | Rust |
|---|---|
| `pkg/schema/grammars`: `postgres_test.go`, `mysql_test.go`, `sqlite_test.go`, `alter_test.go`, `defaults_test.go`, `dialect_test.go`, `escape_test.go`, `qualified_test.go` | The golden files: every column type with every modifier, every index, foreign key and command, and names and texts with quotes |
| `pkg/schema/grammars`: the property tests, which make random tables | The golden files have all combinations instead of random ones |
| `pkg/schema`: `blueprint_test.go`, `blueprint_property_test.go`, `alter_columns_test.go`, `column_test.go` | The golden files, because these only read the fields of a `Blueprint` |
| `pkg/schema`: `TestBlueprint_DefinitionsStayValid`, `TestBlueprint_Columns_ReturnsCopy` | Not needed: the compiler checks this |
| `pkg/schema`: `schema_test.go`, and `TestBuilder_Create_*` in `dry_run_test.go` | `tests/schema.rs`, with real databases |
| `pkg/schema`: the other tests in `dry_run_test.go` | `tests/dry_run.rs` |
| `pkg/schema`: `TestSplitQualified` | `src/migrator/tracker.rs` |
| `TestX_CompileColumnType_Unsupported`, `TestProperty18_...` | Not needed: a column cannot have an unknown type |
| `tests/integration/schema_test.go`, except the parts about migrations | `tests/schema.rs`; each test says from which one it comes |
| `tests/integration`: `TestQuotedIdentifiers` (the part about tables), `TestAlterReusesColumnName`, `TestDefaultValues`, `TestMySQLImplicitTimestampDefaults` | `tests/schema.rs` |
| `tests/integration`: `migrator_test.go`, `order_test.go`, `qualified_test.go`, `TestQuotedIdentifiers` (the part about migrations), `TestFreshDropsViews`, `TestPanicReleasesConnection`, `TestPostgresErrorPosition`, `TestPostgresSearchPath` | `tests/migrator.rs`; each test says from which one it comes |
| `tests/integration`: `lock_test.go`, `TestMySQLLongDatabaseName` | `tests/lock.rs` |
| `tests/integration`: `seeder_test.go`, `TestCreateManyWideTable`, `TestSQLiteDriverOpen`, and the part of `TestQuotedIdentifiers` about seeders | Later, together with the seeders and the connections |
| `pkg/migrator`: `lock_test.go` | `tests/lock.rs` |
| `pkg/migrator`: `registry_test.go`, `registry_property_test.go`, `TestCompareMigrationNames` | `src/migrator/registry.rs`, with the names in `tests/golden/go/names.json` |
| `pkg/migrator`: `errors_test.go`, `errors_property_test.go`, `TestExtractPosition` | `src/error.rs` and `tests/migrator.rs`. An `enum` needs no tests for wrapped errors |
| `pkg/migrator`: `auto_registry_test.go`, `migrator_autodiscover_test.go`, and their property tests | `tests/migrations_macro.rs` |
| `pkg/migrator`: the dry-runs in `migrator_test.go`, `runner_test.go`, `dialect_test.go` and `rollback_order_test.go` | `tests/dry_run.rs` compares the output with that of Go, in `tests/golden/go/dry_run.json` |
| `pkg/migrator`: the other tests, which use a fake database | `tests/migrator.rs`, with real databases |
| There is none | `tests/interop.rs`: Go and Rust take turns on one database |
