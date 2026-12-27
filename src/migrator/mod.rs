mod lock;
mod registry;
mod tracker;

use std::collections::HashMap;
use std::fmt;
use std::io::Write;
use std::time::{Duration, Instant};

pub use lock::MigrationLock;

use crate::connection::Record;
use crate::dry_run::DryRun;
use crate::error::MigrationError;
use crate::migration::BoxFuture;
use crate::{Db, Direction, Error, Migration, Migrations, Result, Schema};
use registry::{Registered, Registry, compare};
use tracker::Tracker;

type BeforeHook = Box<dyn Fn(String, Direction) -> BoxFuture<'static, Result<()>> + Send + Sync>;
type AfterHook =
    Box<dyn Fn(String, Direction, Duration) -> BoxFuture<'static, Result<()>> + Send + Sync>;
type Progress = Box<dyn Fn(&ProgressEvent) + Send + Sync>;

/// Runs migrations, and remembers which ones ran.
///
/// ```no_run
/// # #[cfg(feature = "postgres")]
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// # use rustpackx_migration::{Migration, Result as R, Schema};
/// # struct CreateUsersTable;
/// # impl Migration for CreateUsersTable {
/// #     async fn up(&self, s: &mut Schema<'_>) -> R<()> { s.drop("a").await }
/// #     async fn down(&self, s: &mut Schema<'_>) -> R<()> { s.drop("a").await }
/// # }
/// use rustpackx_migration::Migrator;
/// use sqlx::PgPool;
///
/// let pool = PgPool::connect("postgres://localhost/shop").await?;
/// let mut migrator = Migrator::new(pool);
/// migrator.register("20260101120000_create_users_table", CreateUsersTable)?;
/// migrator.up().await?;
/// # Ok(())
/// # }
/// ```
///
/// Migrations run in the order of the time in their name. All that run in one [`up`](Self::up)
/// form a batch, which [`rollback`](Self::rollback) can undo together. Every migration runs in a
/// transaction, and the database remembers it in the same transaction. MySQL saves every change
/// of a table at once, so there a migration that fails halfway leaves something behind.
///
/// Everything that changes the database takes a lock first, so several processes can start at the
/// same time. See [`lock`](Self::lock).
///
/// The Go version uses the same table, names and lock, so both can work on one database.
pub struct Migrator {
    db: Db,
    table: String,
    registry: Registry,
    before: Vec<BeforeHook>,
    after: Vec<AfterHook>,
    progress: Option<Progress>,
    dry_run: Option<DryRun>,
    lock_timeout: Duration,
    lock_disabled: bool,
}

/// Whether a migration ran, from [`Migrator::status`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MigrationStatus {
    /// The name of the migration.
    pub name: String,
    /// Whether it ran.
    pub applied: bool,
    /// In which batch it ran.
    pub batch: Option<i64>,
    /// When it ran, such as `2026-12-27 13:20:48`, in the time zone of the connection. SQLx sets
    /// that to UTC.
    pub applied_at: Option<String>,
}

/// A migration that just ran, for [`Migrator::with_progress`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProgressEvent {
    /// The name of the migration.
    pub name: String,
    /// Its position in this operation, starting at 0.
    pub index: usize,
    /// How many migrations this operation runs.
    pub total: usize,
    /// How long it took.
    pub duration: Duration,
    /// Whether it was applied or rolled back.
    pub direction: Direction,
}

impl Migrator {
    /// The table that remembers which migrations ran, unless
    /// [`with_table_name`](Self::with_table_name) gives another name.
    pub const DEFAULT_TABLE_NAME: &'static str = "migrations";

    /// How long to wait for the lock, unless [`with_lock_timeout`](Self::with_lock_timeout) gives
    /// another time.
    pub const DEFAULT_LOCK_TIMEOUT: Duration = Duration::from_secs(30);

    /// Takes a `PgPool`, `MySqlPool`, `SqlitePool` or [`Db`]. The pool needs at least two
    /// connections on PostgreSQL and MySQL, because the lock uses one.
    pub fn new(db: impl Into<Db>) -> Self {
        Self {
            db: db.into(),
            table: Self::DEFAULT_TABLE_NAME.to_owned(),
            registry: Registry::default(),
            before: Vec::new(),
            after: Vec::new(),
            progress: None,
            dry_run: None,
            lock_timeout: Self::DEFAULT_LOCK_TIMEOUT,
            lock_disabled: false,
        }
    }

    /// Changes the name of the table that remembers which migrations ran. A dot separates a
    /// schema that exists from the table: `app.migrations`.
    #[must_use]
    pub fn with_table_name(mut self, table: impl Into<String>) -> Self {
        self.table = table.into();
        self
    }

    /// Writes the SQL to `output`, and does not change the database.
    ///
    /// It still reads which migrations ran, so the table for that has to exist; see
    /// [`install`](Self::install). Hooks do not run, because no migration does.
    /// [`Schema::has_table`] and [`Schema::has_column`] are always `false`.
    ///
    /// ```no_run
    /// # use rustpackx_migration::{Db, Migrator, Result};
    /// # async fn example(db: Db) -> Result<()> {
    /// Migrator::new(db).with_dry_run(std::io::stdout()).up().await
    /// # }
    /// ```
    #[must_use]
    pub fn with_dry_run(mut self, output: impl Write + Send + 'static) -> Self {
        self.dry_run = Some(DryRun::new(output));
        self
    }

    /// Calls `progress` after every migration that ran, also in a dry-run.
    #[must_use]
    pub fn with_progress(
        mut self,
        progress: impl Fn(&ProgressEvent) + Send + Sync + 'static,
    ) -> Self {
        self.progress = Some(Box::new(progress));
        self
    }

    /// Changes how long to wait for the lock while another process has it. Zero means to try it
    /// once.
    #[must_use]
    pub fn with_lock_timeout(mut self, timeout: Duration) -> Self {
        self.lock_timeout = timeout;
        self
    }

    /// Takes no lock. Only for when a single process ever runs migrations, or when the pool
    /// cannot have a second connection.
    #[must_use]
    pub fn without_lock(mut self) -> Self {
        self.lock_disabled = true;
        self
    }

    /// Adds a migration. The name starts with a time: `YYYYMMDDHHMMSS_description` or
    /// `YYYY_MM_DD_HHMMSS_RRRR_description`, in which `RRRR` is a random number.
    pub fn register(
        &mut self,
        name: impl Into<String>,
        migration: impl Migration + 'static,
    ) -> Result<()> {
        self.registry.add(name.into(), Box::new(migration))
    }

    /// Adds the migrations of a folder, from the macro [`migrations!`](crate::migrations!).
    pub fn register_all(&mut self, migrations: Migrations) -> Result<()> {
        for (name, migration) in migrations.0 {
            self.registry.add(name, migration)?;
        }
        Ok(())
    }

    /// Runs `hook` before every migration, with the name of the migration. An error stops
    /// everything, and the migration does not run.
    ///
    /// ```no_run
    /// # use rustpackx_migration::Migrator;
    /// # fn example(migrator: &mut Migrator) {
    /// migrator.before_migrate(|name, direction| async move {
    ///     println!("About to run {name} ({direction})");
    ///     Ok(())
    /// });
    /// # }
    /// ```
    pub fn before_migrate<F, Fut>(&mut self, hook: F)
    where
        F: Fn(String, Direction) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.before.push(Box::new(move |name, direction| {
            Box::pin(hook(name, direction))
        }));
    }

    /// Runs `hook` after every migration, with the name of the migration and how long it took.
    /// The migration is saved by then, so an error does not stop anything. It goes to the log,
    /// with [`tracing`](https://docs.rs/tracing).
    pub fn after_migrate<F, Fut>(&mut self, hook: F)
    where
        F: Fn(String, Direction, Duration) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.after.push(Box::new(move |name, direction, duration| {
            Box::pin(hook(name, direction, duration))
        }));
    }

    /// Creates the table that remembers which migrations ran, if it does not exist. The other
    /// methods do this themselves; it is there to do before a dry-run.
    pub async fn install(&self) -> Result<()> {
        self.locked(async {
            match &self.dry_run {
                Some(output) => output.statement(&self.tracker().create_sql()),
                None => self.tracker().create().await,
            }
        })
        .await
    }

    /// Runs all migrations that did not run yet.
    pub async fn up(&self) -> Result<()> {
        self.locked(self.migrate(false)).await
    }

    /// Undoes migrations: the last batch when `steps` is 0, and otherwise that many migrations.
    /// It starts with the last batch, and in a batch with the newest migration.
    ///
    /// When one of them is not registered, nothing is undone.
    pub async fn rollback(&self, steps: usize) -> Result<()> {
        self.locked(async {
            let mut records = self.applied_last_first().await?;
            if steps > 0 {
                records.truncate(steps);
            } else if let Some(last) = records.first().map(|record| record.batch) {
                records.retain(|record| record.batch == last);
            }
            self.undo(&records).await
        })
        .await
    }

    /// Undoes all migrations, in the same order as [`rollback`](Self::rollback).
    pub async fn reset(&self) -> Result<()> {
        self.locked(self.undo_all()).await
    }

    /// Undoes all migrations, and runs them again.
    pub async fn refresh(&self) -> Result<()> {
        self.locked(async {
            self.undo_all().await?;
            self.migrate(self.dry_run.is_some()).await
        })
        .await
    }

    /// Drops **everything**, also tables that no migration made, and runs all migrations.
    ///
    /// On PostgreSQL it drops the current schema, the first one in the `search_path`, with all
    /// that is in it. On MySQL and SQLite it drops the tables and views of the database.
    pub async fn fresh(&self) -> Result<()> {
        self.locked(async {
            self.drop_all_tables().await?;
            // A tracking table in another schema is still there, and then `up` would find nothing
            // to do.
            if self.tracker().is_qualified() {
                match &self.dry_run {
                    Some(output) => output.statement(&self.tracker().drop_sql())?,
                    None => self.tracker().drop().await?,
                }
            }
            self.migrate(self.dry_run.is_some()).await
        })
        .await
    }

    /// Says for every registered migration whether it ran. It changes nothing and takes no lock,
    /// so it can be part of a health check.
    ///
    /// A migration that ran but is not registered is not in the list.
    pub async fn status(&self) -> Result<Vec<MigrationStatus>> {
        let applied = if self.tracker().exists().await? {
            self.tracker().applied().await?
        } else {
            Vec::new()
        };
        let mut applied: HashMap<_, _> = applied
            .into_iter()
            .map(|record| (record.name.clone(), record))
            .collect();
        let registered = self.registry.all().iter();
        Ok(registered
            .map(|migration| {
                let record = applied.remove(&migration.name);
                MigrationStatus {
                    name: migration.name.clone(),
                    applied: record.is_some(),
                    batch: record.as_ref().map(|record| record.batch),
                    applied_at: record
                        .and_then(|record| record.created_at)
                        .map(without_fraction),
                }
            })
            .collect())
    }

    /// Takes the lock that keeps other processes from migrating this database. Everything here
    /// that changes the database does this itself. Use it for other work that should not run at
    /// the same time.
    ///
    /// ```no_run
    /// # use rustpackx_migration::{Migrator, Result};
    /// # async fn example(migrator: Migrator) -> Result<()> {
    /// let lock = migrator.lock().await?;
    /// // Import something.
    /// lock.release().await
    /// # }
    /// ```
    ///
    /// The lock belongs to a connection of its own, so the pool needs at least two. While another
    /// process has it, this waits for 30 seconds, or for the time of
    /// [`with_lock_timeout`](Self::with_lock_timeout), and then returns [`Error::LockTimeout`].
    /// Its name has that of the tracking table in it.
    ///
    /// SQLite has no such lock: only one process can write to the file at a time.
    pub async fn lock(&self) -> Result<MigrationLock> {
        if self.lock_disabled {
            return Ok(MigrationLock::none());
        }
        let key = format!("go-migration:{}", self.table);
        MigrationLock::acquire(&self.db, key, self.lock_timeout).await
    }

    /// Runs `operation` with the lock.
    async fn locked(&self, operation: impl Future<Output = Result<()>>) -> Result<()> {
        let lock = self.lock().await?;
        let result = operation.await;
        // The work is done, and the lock disappears with its connection.
        if let Err(error) = lock.release().await {
            tracing::error!("{error}");
        }
        result
    }

    fn tracker(&self) -> Tracker<'_> {
        Tracker {
            db: &self.db,
            table: &self.table,
        }
    }

    /// Creates the tracking table if needed. A dry-run may not do that.
    async fn prepare_tracking_table(&self) -> Result<()> {
        if self.dry_run.is_none() {
            self.tracker().create().await
        } else if self.tracker().exists().await? {
            Ok(())
        } else {
            Err(Error::TrackingTableMissing(self.table.clone()))
        }
    }

    /// `from_scratch` is for a dry-run after everything would have been undone or dropped: the
    /// tracking table still has the old rows, so it is not used.
    async fn migrate(&self, from_scratch: bool) -> Result<()> {
        let applied = if from_scratch {
            Vec::new()
        } else {
            self.prepare_tracking_table().await?;
            self.tracker().applied().await?
        };
        let last_batch = applied.iter().map(|record| record.batch).max();
        let is_applied = |name: &str| {
            applied
                .binary_search_by(|record| compare(&record.name, name))
                .is_ok()
        };
        let pending = self
            .registry
            .all()
            .iter()
            .filter(|migration| !is_applied(&migration.name))
            .collect();
        let batch = last_batch.unwrap_or(0) + 1;
        self.run_all(pending, Change::Apply { batch }).await
    }

    async fn undo_all(&self) -> Result<()> {
        let records = self.applied_last_first().await?;
        self.undo(&records).await
    }

    /// The migrations that ran, in the order in which to undo them. The time in the name is not
    /// enough for that: a migration with an older time can run in a later batch, because it was
    /// merged later.
    async fn applied_last_first(&self) -> Result<Vec<Record>> {
        self.prepare_tracking_table().await?;
        let mut records = self.tracker().applied().await?;
        records.sort_by(|a, b| {
            let batches = b.batch.cmp(&a.batch);
            batches.then_with(|| compare(&b.name, &a.name))
        });
        Ok(records)
    }

    /// Looks up all migrations first, so that one that is not registered does not stop it
    /// halfway.
    async fn undo(&self, records: &[Record]) -> Result<()> {
        let migrations: Result<Vec<_>> = records
            .iter()
            .map(|record| self.registry.get(&record.name))
            .collect();
        self.run_all(migrations?, Change::Undo).await
    }

    async fn run_all(&self, migrations: Vec<&Registered>, change: Change) -> Result<()> {
        let direction = change.direction();
        let total = migrations.len();
        for (index, migration) in migrations.into_iter().enumerate() {
            let name = &migration.name;
            if self.dry_run.is_none() {
                self.run_before_hooks(name, direction).await?;
            }

            let start = Instant::now();
            match &self.dry_run {
                Some(output) => self.print(migration, direction, output).await?,
                None => self.run(migration, change).await?,
            }
            let duration = start.elapsed();

            if self.dry_run.is_none() {
                self.run_after_hooks(name, direction, duration).await;
            }
            if let Some(progress) = &self.progress {
                progress(&ProgressEvent {
                    name: name.clone(),
                    index,
                    total,
                    duration,
                    direction,
                });
            }
        }
        Ok(())
    }

    async fn run_before_hooks(&self, name: &str, direction: Direction) -> Result<()> {
        for hook in &self.before {
            hook(name.to_owned(), direction)
                .await
                .map_err(|source| Error::BeforeHook {
                    migration: name.to_owned(),
                    source: Box::new(source),
                })?;
        }
        Ok(())
    }

    async fn run_after_hooks(&self, name: &str, direction: Direction, duration: Duration) {
        for hook in &self.after {
            if let Err(error) = hook(name.to_owned(), direction, duration).await {
                tracing::error!("after hook for {name:?} ({direction}): {error}");
            }
        }
    }

    /// Writes the SQL of a migration to the output of the dry-run.
    async fn print(
        &self,
        migration: &Registered,
        direction: Direction,
        output: &DryRun,
    ) -> Result<()> {
        output.comment(&format!("Migration: {}", migration.name))?;
        let schema = Schema::dry_run(output, self.db.grammar());
        run_migration(migration, direction, schema).await
    }

    async fn run(&self, migration: &Registered, change: Change) -> Result<()> {
        if migration.migration.disable_transaction() {
            let mut connection = self.db.acquire().await?;
            run_migration(migration, change.direction(), connection.get().into()).await?;
            return self.track(connection.get(), &migration.name, change).await;
        }

        let mut transaction = self.db.begin().await?;
        let mut result =
            run_migration(migration, change.direction(), transaction.get().into()).await;
        if result.is_ok() {
            result = self.track(transaction.get(), &migration.name, change).await;
        }
        if let Err(error) = result {
            // When this fails as well, the connection is lost, and the database rolls back.
            if let Err(error) = transaction.rollback().await {
                tracing::error!("rollback of migration {:?}: {error}", migration.name);
            }
            return Err(error);
        }
        let committed = transaction.commit().await;
        committed.map_err(|source| Error::TransactionFailed {
            migration: migration.name.clone(),
            source,
        })
    }

    async fn track(
        &self,
        connection: crate::connection::Connection<'_>,
        name: &str,
        change: Change,
    ) -> Result<()> {
        match change {
            Change::Apply { batch } => self.tracker().record(connection, name, batch).await,
            Change::Undo => self.tracker().remove(connection, name).await,
        }
    }

    async fn drop_all_tables(&self) -> Result<()> {
        let grammar = self.db.grammar();
        let failed = |sql: &str| {
            let sql = sql.to_owned();
            move |source| Error::DropAllTables { sql, source }
        };

        // One connection for everything, because the foreign keys are switched off for a
        // connection.
        let mut connection = self.db.acquire().await?;
        let list_tables = grammar.compile_list_tables();
        let tables = connection.get().texts(list_tables).await;
        let tables = tables.map_err(failed(list_tables))?;
        // The views first; otherwise the migration that makes one would fail.
        let views = match grammar.compile_list_views() {
            Some(list_views) => {
                let views = connection.get().texts(list_views).await;
                views.map_err(failed(list_views))?
            }
            None => Vec::new(),
        };
        let drop_views = views
            .iter()
            .filter_map(|view| grammar.compile_drop_view(view));
        let statements = drop_views.chain(grammar.compile_drop_all_tables(&tables));

        if let Some(output) = &self.dry_run {
            output.comment("Fresh: drop all tables")?;
            for sql in statements {
                output.statement(&sql)?;
            }
            return Ok(());
        }

        // The pool may not use this connection again, because its foreign keys can still be off.
        connection.close_on_drop();
        for sql in statements {
            let dropped = connection.get().execute(&sql).await;
            dropped.map_err(failed(&sql))?;
        }
        // Wait for it, because the pool can be limited to this one connection.
        if let Err(error) = connection.close().await {
            tracing::warn!("closing the connection that dropped all tables: {error}");
        }
        Ok(())
    }
}

impl fmt::Debug for Migrator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<_> = self.registry.all().iter().map(|m| &m.name).collect();
        f.debug_struct("Migrator")
            .field("db", &self.db)
            .field("table", &self.table)
            .field("migrations", &names)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy)]
enum Change {
    Apply { batch: i64 },
    Undo,
}

impl Change {
    fn direction(self) -> Direction {
        match self {
            Self::Apply { .. } => Direction::Up,
            Self::Undo => Direction::Down,
        }
    }
}

async fn run_migration(
    migration: &Registered,
    direction: Direction,
    mut schema: Schema<'_>,
) -> Result<()> {
    let result = migration.migration.run(direction, &mut schema).await;
    result.map_err(|cause| {
        let failed_sql = schema.into_failed_sql();
        let error = MigrationError::new(&migration.name, direction, failed_sql, cause);
        Error::Migration(Box::new(error))
    })
}

/// Makes `2026-12-27 13:20:48` of a time with a fraction, which only PostgreSQL has.
fn without_fraction(mut time: String) -> String {
    if let Some(dot) = time.find('.') {
        time.truncate(dot);
    }
    time
}
