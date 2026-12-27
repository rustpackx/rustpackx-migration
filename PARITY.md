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

`Schema::dialect` is new here. It tells a migration which database it runs on, for `raw_exec`. In Go,
a migration can have a field for that; here, the list in `migrations![...]` has only names.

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
| `ErrConnectionFailed`, `ErrConnectionNotFound`, `ErrDriverNotFound` | same, with the name of the connection |
| `ErrNoDefault` | `NoDefaultConnection` |
| `ErrConfigValidation`, and the errors of the configuration without a name | `InvalidConfig`, and `ReadConfig` for a file that cannot be opened |
| `ErrDuplicateSeeder`, `ErrInvalidSeederName`, `ErrCircularDependency` | same. `CircularDependency` has the names |
| `ErrSeederNotFound` | `SeederNotFound`, and `DependencyNotFound` when another seeder needs it |
| `ErrUnsupportedType` | not needed |

## `pkg/seeder`

| Go | Rust | |
|---|---|---|
| `Seeder` | same | A trait with `async fn`, which gets a `Db` |
| `DependentSeeder`, `TaggedSeeder`, `RollbackableSeeder` | replaced | The methods `depends_on`, `tags` and `rollback` of `Seeder`, which are optional |
| `Registry`, `NewRegistry`, `Register` | same | |
| `Registry.Get`, `Registry.GetAll` | replaced | `Registry::names`. Only the runner needs the seeders themselves |
| `Runner`, `NewRunner`, `RunAll`, `Run`, `RunByTag`, `Rollback`, `Truncate` | same | `Runner::new(registry, pool)` |
| `CreateMany` | same | `Db::create_many`, and `Db::create_many_in_chunks` with another number than 500 |
| `map[string]any` for a row | replaced | `Record`, which the macro `record!` makes, or a type of your own with a `From` for it |
| `CreateManyWithDialect`, `WithDialect`, `RunnerOption`, `Dialect`, `DialectPostgres`, `DialectMySQL`, `DialectSQLite` | not needed | The database is known from the pool |
| `Logger` | replaced | The crate `tracing`, with the same texts |
| `AutoRegister`, `GetAutoRegistered`, `ResetAutoRegistry` | replaced | The macro `seeders!` and `register_all` |
| Errors without a name: a seeder that fails, or that cannot be rolled back, `Truncate`, and those of `CreateMany` | `Seeder`, `RollbackNotSupported`, `SeederRollback`, `Truncate`, `InvalidRecords`, `CreateMany` | With the same texts |

### `pkg/seeder/factory`

| Go | Rust | |
|---|---|---|
| `Factory`, `NewFactory`, `State`, `WithState`, `WithFaker`, `Make`, `MakeMany` | same | `state` returns the factory instead of changing it |
| `Faker`, `DefaultFaker`, `NewFaker` | same | One type: `Faker::new(seed)`, or `Faker::random()`. A copy continues with the same series, like a pointer in Go |
| `NewFakerWithRand` | not needed | The generator is a part of the library, so that a seed gives the same values in every version |
| `Name`, `FirstName`, `LastName`, `Email`, `Phone`, `Address`, `City`, `Country`, `UUID`, `Paragraph`, `Sentence`, `Word`, `Bool`, `Pick` | same | With the same lists of names and words |
| `IntBetween`, `Float64Between` | same | `int_between` with an `i64`, and `float_between` |
| `Date`, `DateBetween` | same | With the feature `time` |

## `pkg/database`

| Go | Rust | |
|---|---|---|
| `Manager`, `NewManager`, `AddConnection`, `Connection`, `SetDefault`, `Close` | same | |
| `Default` | same | It is called `default_connection`, because `default` makes a new value in Rust |
| `ConnectionConfig` | same | |
| `Driver`, `RegisterDriver`, and `PostgresDriver`, `MySQLDriver`, `SQLiteDriver` in `drivers` | replaced | The features `postgres`, `mysql` and `sqlite` |
| `WithTransaction`, `TxFunc` | not needed | SQLx has transactions |

## `pkg/config`

| Go | Rust | |
|---|---|---|
| `Config`, `Load`, `LoadSettings`, `Validate` | same | |
| `LoadFromEnv` | same | It is called `Config::from_env` |
| `ApplyDefaults` | replaced | `Config::default` |
| `ConnectionConfig` | replaced | That of `database` |
| `InterpolateEnv` | not needed | Only `Load` uses it |
| YAML | not needed | Go calls it deprecated |

There is one method more: `Config::manager` makes the `Manager`. In Go, this is a part of the
command line tool.

## `pkg/cli`

| Go | Rust | |
|---|---|---|
| `app.Run` | same | `cli::run(migrations, seeders)`, which returns the exit code |
| The commands `init`, `migrate`, `migrate:rollback`, `migrate:reset`, `migrate:refresh`, `migrate:fresh`, `migrate:status`, `migrate:install`, `make:migration`, `make:seeder`, `make:factory`, `db:seed`, `db:seed:rollback`, `db:seed:truncate`, `version` | same | |
| `--config`, `--step`, `--force`, `--dry-run`, `--lock-timeout`, `--no-lock`, `--check`, `--class`, `--tag`, `--create`, `--table` | same | |
| `--module` of `init` | not needed | It is for the imports of Go |
| Flags with one dash, such as `-step` | not needed | Tools in Rust have two |
| `App`, `Router`, `CLIContext`, and everything in `commands` | not needed | Only the tool uses them |
| `cmd/migrator` | same | The program `rustpackx-migration`, for `init` and `make:*` |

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

Seeders and factories:

| Go | Rust | Why |
|---|---|---|
| `CreateMany` on PostgreSQL has a parameter for every value | All rows are one parameter with JSON, and `json_populate_recordset` makes rows of it | A parameter of SQLx has a type, and PostgreSQL does not take a text for a `uuid`, `timestamptz` or `jsonb` |
| `CreateMany` can use another connection for every statement | One connection for all | It asks PostgreSQL about the table first |
| A seed gives other values than in Rust | The same seed gives the same values in Rust, in every version | The generator of Go is not in Rust |
| `Rollback` logs nothing when a seeder has no rollback | `Rolling back seeder: x`, and then the same error | It is not known before the method is called |
| `MakeMany` with 0 or less is `nil` | An empty list, and a negative number is an error of the compiler | |
| SQLite gets a time in the form of the driver | `2026-01-02 03:04:05` in UTC, like `CURRENT_TIMESTAMP` | All times in a column can be compared |

Connections, configuration and the command line tool:

| Go | Rust | Why |
|---|---|---|
| An option of a connection that the driver does not know goes to the server, or does nothing | An error with its name. The known ones are `sslmode`, `charset`, `collation` and `_pragma`; `parseTime` and `loc` do nothing | A setting without an effect is a surprise. One of them is `search_path`: set it in the database, with `ALTER ROLE app SET search_path = app` |
| MySQL has the option `tls`, and no encryption without it | It has `sslmode`, and encryption when the server has it | That is what SQLx has. MySQL 8.4 only accepts a password with encryption or RSA |
| `max_idle_conns` closes connections that wait | No effect | SQLx has no such setting |
| `max_open_conns` 0 is no limit | It is 10 | The default of SQLx |
| A negative port or number of connections is an error of `Validate` | It is an error when the file is read | The fields cannot be negative |
| `make:migration` refuses names such as `add_test` and `users_linux` | They are fine | Only Go has a rule for such names of files |
| `make:migration` accepts `result` and `schema` | An error | The file already has a type with that name |
| `make:migration` only writes a file | It also adds a line to `mod.rs`, and stops when that has no list | Rust runs nothing before `main` |
| `init` needs `go.mod`, and writes `cmd/migrator/main.go` | It needs `Cargo.toml`, and writes `src/bin/migrator.rs` and three times `mod.rs` | |
| The text of the help, of `version`, and of a wrong flag | That of `clap`. The exit codes are the same | |
| Missing or wrong `--class`, `--tag` and `--table` are found after connecting | Before | |

An error of PostgreSQL has no `(SQLSTATE 23505)` at the end, as it has in Go. `sqlx::Error`, which is
the source of the error, still has the code.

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
| `tests/integration`: `seeder_test.go`, `TestCreateManyWideTable`, and the part of `TestQuotedIdentifiers` about seeders | `tests/seeder.rs` |
| `tests/integration`: `TestSQLiteDriverOpen` | `tests/database.rs` |
| `pkg/database`: `manager_test.go`, `manager_property_test.go`, `drivers/driver_test.go`, `drivers/dsn_test.go` | `tests/database.rs`, with real databases, and `src/database/open.rs` |
| `pkg/database`: `transaction_test.go`, `TestWithTransaction_PanicRollsBack` | Not needed: these are transactions of SQLx |
| `pkg/config`: all, except those of YAML | `src/config`, and `src/duration.rs` |
| `pkg/cli`: `router_test.go`, `router_property_test.go`, `commands/args_test.go`, `TestLockSettingsFromFlags` | `src/cli/args.rs` |
| `pkg/cli`: the other tests | `tests/cli.rs`, which runs the program, and compares it with what Go shows, in `tests/golden/cli` |
| `internal/generator`: all | `src/cli/generator.rs`, and `tests/cli.rs`, which compiles a new project |
| `internal/logger`: all | `tests/cli.rs` |
| `pkg/seeder`: `registry_test.go`, `runner_test.go`, `runner_property_test.go`, `seeder_property_test.go`, `limits_test.go`, `quote_test.go`, `truncate_test.go`, `batch_insert_property_test.go` | `tests/seeder.rs`, with real databases where Go has a fake one. The property tests are lists of cases, and random dependencies |
| `pkg/seeder`: `TestGetAllReturnsCopy`, `TestResolveOrder_KeepsTheSeedersSlice`, `TestRunWithNilLogger` | Not needed: the compiler checks this |
| `pkg/seeder/factory`: all | `tests/factory.rs` |
| There is none | `tests/seeders_macro.rs`, and `tests/seeder.rs` for every type of column |
| `pkg/migrator`: `lock_test.go` | `tests/lock.rs` |
| `pkg/migrator`: `registry_test.go`, `registry_property_test.go`, `TestCompareMigrationNames` | `src/migrator/registry.rs`, with the names in `tests/golden/go/names.json` |
| `pkg/migrator`: `errors_test.go`, `errors_property_test.go`, `TestExtractPosition` | `src/error.rs` and `tests/migrator.rs`. An `enum` needs no tests for wrapped errors |
| `pkg/migrator`: `auto_registry_test.go`, `migrator_autodiscover_test.go`, and their property tests | `tests/migrations_macro.rs` |
| `pkg/migrator`: the dry-runs in `migrator_test.go`, `runner_test.go`, `dialect_test.go` and `rollback_order_test.go` | `tests/dry_run.rs` compares the output with that of Go, in `tests/golden/go/dry_run.json` |
| `pkg/migrator`: the other tests, which use a fake database | `tests/migrator.rs`, with real databases |
| There is none | `tests/interop.rs`: Go and Rust take turns on one database, and their command line tools do the same with one `migration.json` |
