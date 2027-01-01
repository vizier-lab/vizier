//! An app's own SQLite database (`specs/072-agent-apps` research D3, data-model "Files on
//! disk"): `{workspace}/apps/{app_id}/app.sqlite`, opened for each use.
//!
//! The page, the app's functions and its driver run SQL here, so every statement is checked by an
//! authorizer as SQLite compiles it: no other database can be attached, no setting changed, no
//! transaction managed, the `_vizier_*` tables are read-only to them, and only a migration may
//! change the tables. A query is bounded in time, rows and bytes, and the file in size.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use rusqlite::{
    Connection, ErrorCode, OpenFlags,
    config::DbConfig,
    hooks::{AuthAction, AuthContext, Authorization},
    limits::Limit,
    types::{Value as SqlValue, ValueRef},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    epoch_millis,
    limits::{
        MAX_DATABASE_BYTES, MAX_SQL_BYTES, MAX_VALUE_BYTES, MIGRATION_TIMEOUT, QueryLimits,
    },
    manifest::Migration,
};

/// A table of the app database and how many rows it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TableInfo {
    pub name: String,
    pub rows: u64,
}

/// A file the app keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AppFile {
    pub id: String,
    pub name: String,
    pub media_type: String,
    pub size: u64,
    /// `upload` (added from the page), or `conversation` (kept from a chat).
    pub origin: String,
    /// Epoch milliseconds.
    pub created_at: i64,
}

/// The prefix of the tables Vizier keeps inside each app database.
const RESERVED_PREFIX: &str = "_vizier_";

/// The settings a query may read; every other `PRAGMA` is refused. `data_version` is read by
/// SQLite's own full-text search.
const READ_PRAGMAS: &[&str] = &[
    "table_info",
    "table_xinfo",
    "table_list",
    "index_list",
    "index_info",
    "index_xinfo",
    "foreign_key_list",
    "data_version",
];

/// The statements a query may start with. `VACUUM` in particular is not one: `VACUUM INTO`
/// writes a file and reaches no authorizer.
const QUERY_KEYWORDS: &[&str] = &[
    "select", "with", "insert", "update", "delete", "replace", "values", "explain", "pragma",
];

/// How often SQLite asks whether a statement is out of time, in virtual machine steps.
const PROGRESS_STEPS: i32 = 1_000;

/// The blob form of a value: `{"blob_base64": "…"}`.
const BLOB_KEY: &str = "blob_base64";

/// Whether a query only reads or may also write.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QueryMode {
    #[default]
    Read,
    Write,
}

/// What a query returned.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QueryOutcome {
    pub columns: Vec<String>,
    /// One array per row, in the order of `columns`.
    pub rows: Vec<Vec<Value>>,
    /// Rows changed, for a write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<u64>,
    /// The tables a write changed, for the open views of the app.
    #[serde(skip)]
    pub changed_tables: Vec<String>,
}

/// Why a query did not run, or did not finish. Nothing it changed is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryError {
    /// The rules refuse it.
    Refused(String),
    /// SQLite reported an error.
    Failed(String),
    /// Too many rows or bytes, or the database is full.
    TooLarge(String),
    /// It ran past its time limit.
    Timeout,
}

impl QueryError {
    /// The status word a page, a function and the driver read.
    pub fn status(&self) -> &'static str {
        match self {
            Self::Refused(_) => "refused",
            Self::Failed(_) => "error",
            Self::TooLarge(_) => "too_large",
            Self::Timeout => "timeout",
        }
    }

    pub fn reason(&self) -> String {
        match self {
            Self::Refused(reason) | Self::Failed(reason) | Self::TooLarge(reason) => reason.clone(),
            Self::Timeout => "the query ran past its time limit".into(),
        }
    }
}

/// Why a migration was not applied. The database is left as it was.
#[derive(Debug)]
pub enum MigrationError {
    /// An applied migration was changed or removed, or the numbers do not follow on.
    NotAppendOnly(String),
    /// A new migration failed.
    Failed { seq: u32, message: String },
    Other(anyhow::Error),
}

impl std::fmt::Display for MigrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAppendOnly(message) => f.write_str(message),
            Self::Failed { seq, message } => write!(f, "migration {seq} failed: {message}"),
            Self::Other(error) => write!(f, "{error:#}"),
        }
    }
}

impl<E: Into<anyhow::Error>> From<E> for MigrationError {
    fn from(error: E) -> Self {
        Self::Other(error.into())
    }
}

/// The page's saved state and how many times it was saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageState {
    pub value: Option<Value>,
    pub seq: u64,
}

/// What saving the state did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateSaved {
    Saved(u64),
    /// Saved meanwhile; the latest number.
    Stale(u64),
}

fn read_state(conn: &Connection) -> Result<PageState> {
    let mut statement = conn.prepare("SELECT value, seq FROM _vizier_state WHERE id = 1")?;
    let mut rows = statement.query([])?;
    Ok(match rows.next()? {
        Some(row) => {
            let value: String = row.get(0)?;
            let seq: i64 = row.get(1)?;
            PageState {
                value: serde_json::from_str(&value).ok(),
                seq: seq.max(0) as u64,
            }
        }
        None => PageState::default(),
    })
}

/// New migrations applied in an open transaction: [`commit`](Self::commit) keeps them, dropping
/// undoes them. The caller saves the app version in between, so a refused save leaves the
/// database untouched.
pub struct PendingMigration {
    conn: Option<Connection>,
    pub applied: Vec<u32>,
}

impl PendingMigration {
    pub fn commit(mut self) -> Result<()> {
        if let Some(conn) = self.conn.take() {
            conn.execute_batch("COMMIT")
                .context("could not keep the migrations")?;
        }
        Ok(())
    }
}

impl Drop for PendingMigration {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take()
            && let Err(e) = conn.execute_batch("ROLLBACK")
        {
            tracing::warn!("could not undo an app's migrations: {e}");
        }
    }
}

/// What one statement is compiled under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Policy {
    Query(QueryMode),
    Migration,
}

/// What the authorizer saw while a statement compiled.
#[derive(Default)]
struct Seen {
    refusal: Option<String>,
    written: BTreeSet<String>,
}

fn is_reserved(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with(RESERVED_PREFIX)
}

/// The rule for one action SQLite is about to compile: `Err` is why it is refused.
fn rule(policy: Policy, action: &AuthAction<'_>) -> Result<(), &'static str> {
    use AuthAction as A;
    const RESERVED: &str = "the _vizier_ tables are managed by Vizier";
    const SCHEMA: &str = "changing the tables needs a migration, saved with an app version";
    let reserved = |name: &str| if is_reserved(name) { Err(RESERVED) } else { Ok(()) };
    let schema = |name: &str| match policy {
        Policy::Migration => reserved(name),
        Policy::Query(_) => Err(SCHEMA),
    };
    match *action {
        A::Attach { .. } | A::Detach { .. } => Err("attaching another database is not allowed"),
        A::Transaction { .. } | A::Savepoint { .. } => {
            Err("transactions are managed by the app database")
        }
        A::Pragma { pragma_name, .. } => {
            if READ_PRAGMAS.contains(&pragma_name.to_ascii_lowercase().as_str()) {
                Ok(())
            } else {
                Err("changing database settings is not allowed")
            }
        }
        A::Function { function_name } => {
            if ["load_extension", "fts3_tokenizer"]
                .contains(&function_name.to_ascii_lowercase().as_str())
            {
                Err("that function is not allowed")
            } else {
                Ok(())
            }
        }
        A::Insert { table_name } | A::Delete { table_name } | A::Update { table_name, .. } => {
            reserved(table_name)?;
            if policy == Policy::Query(QueryMode::Read) {
                return Err("this query only reads; use a write to change data");
            }
            Ok(())
        }
        A::CreateIndex { index_name, table_name }
        | A::CreateTempIndex { index_name, table_name }
        | A::DropIndex { index_name, table_name }
        | A::DropTempIndex { index_name, table_name } => {
            schema(index_name)?;
            schema(table_name)
        }
        A::CreateTrigger { trigger_name, table_name }
        | A::CreateTempTrigger { trigger_name, table_name }
        | A::DropTrigger { trigger_name, table_name }
        | A::DropTempTrigger { trigger_name, table_name } => {
            schema(trigger_name)?;
            schema(table_name)
        }
        A::CreateTable { table_name }
        | A::CreateTempTable { table_name }
        | A::DropTable { table_name }
        | A::DropTempTable { table_name }
        | A::AlterTable { table_name, .. }
        | A::Analyze { table_name }
        | A::CreateVtable { table_name, .. }
        | A::DropVtable { table_name, .. } => schema(table_name),
        A::CreateView { view_name }
        | A::CreateTempView { view_name }
        | A::DropView { view_name }
        | A::DropTempView { view_name } => schema(view_name),
        A::Reindex { index_name } => schema(index_name),
        A::Read { .. } | A::Select | A::Recursive => Ok(()),
        _ => Err("that statement is not allowed"),
    }
}

/// Install the authorizer for `policy`, recording refusals and written tables in `seen`.
fn guard(conn: &Connection, policy: Policy, seen: Arc<Mutex<Seen>>) -> rusqlite::Result<()> {
    conn.authorizer(Some(move |context: AuthContext<'_>| {
        let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
        match rule(policy, &context.action) {
            Ok(()) => {
                if let AuthAction::Insert { table_name }
                | AuthAction::Delete { table_name }
                | AuthAction::Update { table_name, .. } = context.action
                    && !table_name.starts_with("sqlite_")
                {
                    seen.written.insert(table_name.to_string());
                }
                Authorization::Allow
            }
            Err(why) => {
                seen.refusal.get_or_insert_with(|| why.to_string());
                Authorization::Deny
            }
        }
    }))
}

fn unguard(conn: &Connection) -> rusqlite::Result<()> {
    conn.authorizer(None::<for<'r> fn(AuthContext<'r>) -> Authorization>)
}

/// Stop the connection's statements once `timeout` has passed.
fn deadline(conn: &Connection, timeout: Duration) -> rusqlite::Result<()> {
    let until = Instant::now() + timeout;
    conn.progress_handler(PROGRESS_STEPS, Some(move || Instant::now() >= until))
}

/// The first keyword of `sql`, past whitespace, comments and empty statements.
fn first_keyword(sql: &str) -> String {
    let mut rest = sql;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ';');
        if let Some(after) = rest.strip_prefix("--") {
            rest = after.split_once('\n').map_or("", |(_, tail)| tail);
        } else if let Some(after) = rest.strip_prefix("/*") {
            rest = after.split_once("*/").map_or("", |(_, tail)| tail);
        } else {
            break;
        }
    }
    rest.chars()
        .take_while(char::is_ascii_alphabetic)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// A parameter as SQLite takes it.
fn parameter(value: &Value) -> Result<SqlValue, QueryError> {
    Ok(match value {
        Value::Null => SqlValue::Null,
        Value::Bool(flag) => SqlValue::Integer(*flag as i64),
        Value::Number(number) => match (number.as_i64(), number.is_u64(), number.as_f64()) {
            (Some(integer), _, _) => SqlValue::Integer(integer),
            (None, false, Some(real)) => SqlValue::Real(real),
            _ => {
                return Err(QueryError::Refused(format!(
                    "{number} does not fit a database integer"
                )));
            }
        },
        Value::String(text) => SqlValue::Text(text.clone()),
        Value::Object(map) if map.len() == 1 && map.get(BLOB_KEY).is_some_and(Value::is_string) => {
            let encoded = map[BLOB_KEY].as_str().unwrap_or_default();
            SqlValue::Blob(
                base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .map_err(|_| QueryError::Refused("blob_base64 is not base64".into()))?,
            )
        }
        _ => {
            return Err(QueryError::Refused(
                "a parameter is a string, a number, a boolean, null or {\"blob_base64\": …}; \
                 store a list or an object as JSON text"
                    .into(),
            ));
        }
    })
}

/// A column value as JSON, and about how many bytes it takes.
fn cell(value: ValueRef<'_>) -> (Value, usize) {
    match value {
        ValueRef::Null => (Value::Null, 4),
        ValueRef::Integer(integer) => (json!(integer), 8),
        ValueRef::Real(real) => (json!(real), 8),
        ValueRef::Text(text) => {
            let text = String::from_utf8_lossy(text).into_owned();
            let size = text.len();
            (Value::String(text), size)
        }
        ValueRef::Blob(bytes) => {
            let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
            let size = encoded.len();
            (json!({ BLOB_KEY: encoded }), size)
        }
    }
}

/// A SQLite error as the caller reads it; a refusal the authorizer recorded wins.
fn query_error(error: rusqlite::Error, seen: &Mutex<Seen>) -> QueryError {
    if let Some(refusal) = seen.lock().unwrap_or_else(|e| e.into_inner()).refusal.clone() {
        return QueryError::Refused(refusal);
    }
    if matches!(error, rusqlite::Error::MultipleStatement) {
        return QueryError::Refused("run one statement at a time".into());
    }
    match error.sqlite_error_code() {
        Some(ErrorCode::OperationInterrupted) => QueryError::Timeout,
        Some(ErrorCode::DiskFull) => QueryError::TooLarge(format!(
            "the app database is full (the limit is {} MiB)",
            MAX_DATABASE_BYTES / (1024 * 1024)
        )),
        Some(ErrorCode::TooBig) => QueryError::TooLarge("a value or statement is too large".into()),
        Some(ErrorCode::AuthorizationForStatementDenied) => {
            QueryError::Refused(error.to_string())
        }
        _ => QueryError::Failed(error.to_string()),
    }
}

fn digest(sql: &str) -> String {
    Sha256::digest(sql.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The database of one app.
#[derive(Debug, Clone)]
pub struct AppDatabase {
    path: PathBuf,
    max_bytes: u64,
}

impl AppDatabase {
    /// The database kept in an app's `folder`.
    pub fn at(folder: &Path) -> Self {
        Self {
            path: folder.join("data.sqlite"),
            max_bytes: MAX_DATABASE_BYTES,
        }
    }

    /// The same database with a smaller size limit.
    #[cfg(test)]
    pub fn with_max_bytes(mut self, max_bytes: u64) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The bytes the database takes on disk, its write-ahead log included.
    pub fn size(&self) -> u64 {
        let wal = self.path.with_extension("sqlite-wal");
        [self.path.as_path(), wal.as_path()]
            .iter()
            .filter_map(|path| std::fs::metadata(path).ok())
            .map(|meta| meta.len())
            .sum()
    }

    /// A configured connection, with Vizier's own tables in place and no authorizer yet.
    fn open(&self) -> Result<Connection> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        // No `SQLITE_OPEN_URI`: the path is a path, never a `file:` URI with options.
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(&self.path, flags)
            .with_context(|| format!("could not open {}", self.path.display()))?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; \
             PRAGMA cell_size_check=ON;",
        )?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS _vizier_migrations (
                seq        INTEGER PRIMARY KEY,
                version    INTEGER NOT NULL,
                sha256     TEXT    NOT NULL,
                applied_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS _vizier_state (
                id    INTEGER PRIMARY KEY CHECK (id = 1),
                value TEXT    NOT NULL,
                seq   INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS _vizier_files (
                id         TEXT PRIMARY KEY,
                name       TEXT    NOT NULL,
                media_type TEXT    NOT NULL,
                size       INTEGER NOT NULL,
                origin     TEXT    NOT NULL,
                created_at INTEGER NOT NULL
             );",
        )?;
        let page_size: i64 = conn.query_row("PRAGMA page_size", [], |row| row.get(0))?;
        let pages = (self.max_bytes / page_size.max(512) as u64).max(1);
        conn.query_row(&format!("PRAGMA max_page_count = {pages}"), [], |_| Ok(()))?;
        conn.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
        conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, MAX_VALUE_BYTES)?;
        Ok(conn)
    }

    /// Run one statement under the page's and driver's rules. A write runs in a transaction of
    /// its own and is kept only when the whole statement succeeds within `limits`.
    pub fn query(
        &self,
        sql: &str,
        params: &[Value],
        mode: QueryMode,
        limits: QueryLimits,
    ) -> Result<QueryOutcome, QueryError> {
        let keyword = first_keyword(sql);
        if !QUERY_KEYWORDS.contains(&keyword.as_str()) {
            return Err(QueryError::Refused(match keyword.as_str() {
                "create" | "drop" | "alter" => {
                    "changing the tables needs a migration, saved with an app version".into()
                }
                "" => "the statement is empty".into(),
                other => format!("{} is not allowed", other.to_ascii_uppercase()),
            }));
        }
        let values = params.iter().map(parameter).collect::<Result<Vec<_>, _>>()?;
        let internal = |e: anyhow::Error| QueryError::Failed(format!("{e:#}"));
        let conn = self.open().map_err(internal)?;
        conn.set_limit(Limit::SQLITE_LIMIT_SQL_LENGTH, MAX_SQL_BYTES)
            .map_err(|e| internal(e.into()))?;
        let seen = Arc::new(Mutex::new(Seen::default()));
        deadline(&conn, limits.timeout).map_err(|e| internal(e.into()))?;
        if mode == QueryMode::Write {
            conn.execute_batch("BEGIN IMMEDIATE")
                .map_err(|e| query_error(e, &seen))?;
        }
        guard(&conn, Policy::Query(mode), seen.clone()).map_err(|e| internal(e.into()))?;
        let result = run(&conn, sql, values, mode, limits, &seen);
        unguard(&conn).map_err(|e| internal(e.into()))?;
        // The commit or rollback is never cut off by the query's deadline.
        conn.progress_handler(0, None::<fn() -> bool>)
            .map_err(|e| internal(e.into()))?;
        if mode == QueryMode::Write {
            let end = if result.is_ok() { "COMMIT" } else { "ROLLBACK" };
            let ended = conn.execute_batch(end);
            if result.is_ok() {
                ended.map_err(|e| query_error(e, &seen))?;
            }
        }
        result.map(|mut outcome| {
            if outcome.changes.is_some_and(|changes| changes > 0) {
                let seen = seen.lock().unwrap_or_else(|e| e.into_inner());
                outcome.changed_tables = seen.written.iter().cloned().collect();
            }
            outcome
        })
    }

    /// The migrations already applied, as `(seq, sha256 of the SQL)`.
    fn applied(conn: &Connection) -> rusqlite::Result<Vec<(u32, String)>> {
        let mut statement = conn.prepare("SELECT seq, sha256 FROM _vizier_migrations ORDER BY seq")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    /// Apply the migrations of `all` not yet applied, in one open transaction, for the app
    /// version `version`. `all` must start with every applied migration unchanged.
    pub fn begin_migration(
        &self,
        all: &[Migration],
        version: u32,
    ) -> Result<PendingMigration, MigrationError> {
        let conn = self.open()?;
        conn.execute_batch("BEGIN IMMEDIATE")?;
        // From here the guard rolls back whatever fails.
        let mut pending = PendingMigration {
            conn: Some(conn),
            applied: vec![],
        };
        let conn = pending.conn.as_ref().ok_or_else(|| anyhow!("no connection"))?;
        let applied = Self::applied(conn)?;
        for (index, (seq, sha256)) in applied.iter().enumerate() {
            let same = all
                .get(index)
                .is_some_and(|migration| migration.seq == *seq && digest(&migration.sql) == *sha256);
            if !same {
                return Err(MigrationError::NotAppendOnly(format!(
                    "migration {seq} is already applied and may not be changed or removed"
                )));
            }
        }
        let mut done = vec![];
        for (index, migration) in all.iter().enumerate().skip(applied.len()) {
            if migration.seq as usize != index + 1 {
                return Err(MigrationError::NotAppendOnly(format!(
                    "migration numbers follow on from 1; expected {}, found {}",
                    index + 1,
                    migration.seq
                )));
            }
            let seen = Arc::new(Mutex::new(Seen::default()));
            deadline(conn, MIGRATION_TIMEOUT)?;
            guard(conn, Policy::Migration, seen.clone())?;
            let ran = conn.execute_batch(&migration.sql);
            unguard(conn)?;
            conn.progress_handler(0, None::<fn() -> bool>)?;
            if let Err(error) = ran {
                return Err(MigrationError::Failed {
                    seq: migration.seq,
                    message: query_error(error, &seen).reason(),
                });
            }
            conn.execute(
                "INSERT INTO _vizier_migrations (seq, version, sha256, applied_at) \
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![
                    migration.seq,
                    version,
                    digest(&migration.sql),
                    epoch_millis()
                ],
            )?;
            done.push(migration.seq);
        }
        pending.applied = done;
        Ok(pending)
    }

    /// The app's own tables and their row counts, bounded in time.
    pub fn tables(&self) -> Result<Vec<TableInfo>> {
        if !self.path.exists() {
            return Ok(vec![]);
        }
        let conn = self.open()?;
        deadline(&conn, super::limits::DRIVER_QUERY.timeout)?;
        let names: Vec<String> = {
            let mut statement = conn.prepare(
                "SELECT name FROM pragma_table_list \
                 WHERE schema = 'main' AND type IN ('table', 'virtual') ORDER BY name",
            )?;
            let rows = statement.query_map([], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        names
            .into_iter()
            .filter(|name| !is_reserved(name) && !name.starts_with("sqlite_"))
            .map(|name| {
                let quoted = name.replace('"', "\"\"");
                let rows: i64 = conn.query_row(
                    &format!("SELECT COUNT(*) FROM \"{quoted}\""),
                    [],
                    |row| row.get(0),
                )?;
                Ok(TableInfo {
                    name,
                    rows: rows.max(0) as u64,
                })
            })
            .collect()
    }

    /// The page's saved state (`vizier.state`), shared by every version and conversation.
    pub fn state(&self) -> Result<PageState> {
        if !self.path.exists() {
            return Ok(PageState::default());
        }
        let conn = self.open()?;
        read_state(&conn)
    }

    /// Replace the saved state, only on top of `expected_seq` when given.
    pub fn save_state(&self, value: &Value, expected_seq: Option<u64>) -> Result<StateSaved> {
        let conn = self.open()?;
        conn.execute_batch("BEGIN IMMEDIATE")?;
        let stored = read_state(&conn)?;
        if expected_seq.is_some_and(|expected| expected != stored.seq) {
            conn.execute_batch("ROLLBACK")?;
            return Ok(StateSaved::Stale(stored.seq));
        }
        let seq = stored.seq + 1;
        conn.execute(
            "INSERT INTO _vizier_state (id, value, seq) VALUES (1, ?1, ?2) \
             ON CONFLICT(id) DO UPDATE SET value = excluded.value, seq = excluded.seq",
            rusqlite::params![value.to_string(), seq as i64],
        )?;
        conn.execute_batch("COMMIT")?;
        Ok(StateSaved::Saved(seq))
    }

    /// The app's files as listed, oldest first.
    pub fn files(&self) -> Result<Vec<AppFile>> {
        let conn = self.open()?;
        let mut statement = conn.prepare(
            "SELECT id, name, media_type, size, origin, created_at FROM _vizier_files \
             ORDER BY created_at, id",
        )?;
        let files = statement
            .query_map([], |row| {
                Ok(AppFile {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    media_type: row.get(2)?,
                    size: row.get::<_, i64>(3)?.max(0) as u64,
                    origin: row.get(4)?,
                    created_at: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(files)
    }

    pub fn insert_file(&self, file: &AppFile) -> Result<()> {
        self.open()?.execute(
            "INSERT INTO _vizier_files (id, name, media_type, size, origin, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                file.id,
                file.name,
                file.media_type,
                file.size as i64,
                file.origin,
                file.created_at
            ],
        )?;
        Ok(())
    }

    pub fn delete_file(&self, file_id: &str) -> Result<bool> {
        let gone = self
            .open()?
            .execute("DELETE FROM _vizier_files WHERE id = ?1", [file_id])?;
        Ok(gone > 0)
    }

    /// Why a database that came from somewhere else may not be used in place of this one, which
    /// holds the app's migrations and nothing else; `None` when it may.
    ///
    /// The rules an app's tables are held to are enforced while a statement compiles, which a
    /// copied file skips. Equal schema proves it brings no table, trigger or view that no
    /// migration made.
    pub fn refusal_of(&self, incoming: &Path) -> Result<Option<String>> {
        let conn = Connection::open_with_flags(
            incoming,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let checked = (|| -> rusqlite::Result<Option<&'static str>> {
            conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
            conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA cell_size_check=ON;")?;
            conn.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
            conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, MAX_VALUE_BYTES)?;
            deadline(&conn, MIGRATION_TIMEOUT)?;
            let mine = self.open().map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
            if schema(&conn)? != schema(&mine)? {
                return Ok(Some("its tables are not the ones the app makes"));
            }
            let sound: String = conn.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
            if sound != "ok" {
                return Ok(Some("its database is damaged"));
            }
            if Self::applied(&conn)? != Self::applied(&mine)? {
                return Ok(Some("its database was not made by the app's migrations"));
            }
            Ok(None)
        })();
        Ok(match checked {
            Ok(refusal) => refusal.map(str::to_string),
            Err(_) => Some("its database can't be read".into()),
        })
    }

    /// Fold the write-ahead log into the database file, so the file alone holds everything.
    pub fn checkpoint(&self) -> Result<()> {
        let conn = self.open()?;
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    /// Write a consistent copy of the database to `target`, which must not exist yet.
    pub fn snapshot_to(&self, target: &Path) -> Result<()> {
        if target.exists() {
            bail!("{} already exists", target.display());
        }
        // Creates the database when the app has none yet, so the download is never a miss.
        drop(self.open()?);
        let conn = Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(Duration::from_secs(5))?;
        let target = target
            .to_str()
            .ok_or_else(|| anyhow!("the snapshot path is not UTF-8"))?;
        conn.execute("VACUUM INTO ?1", [target])?;
        Ok(())
    }
}

/// Every table, index, view and trigger, as it was declared. SQLite's own bookkeeping, which
/// comes and goes with use, is left out.
/// Kind, name, table and SQL of each thing in a database.
type Schema = BTreeSet<(String, String, String, Option<String>)>;

fn schema(conn: &Connection) -> rusqlite::Result<Schema> {
    let mut statement = conn.prepare(
        "SELECT type, name, tbl_name, sql FROM sqlite_master \
         WHERE name <> 'sqlite_sequence' AND name NOT LIKE 'sqlite~_stat%' ESCAPE '~'",
    )?;
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
        .collect()
}

/// Compile and run one guarded statement, collecting its rows within `limits`.
fn run(
    conn: &Connection,
    sql: &str,
    values: Vec<SqlValue>,
    mode: QueryMode,
    limits: QueryLimits,
    seen: &Mutex<Seen>,
) -> Result<QueryOutcome, QueryError> {
    let fail = |e| query_error(e, seen);
    let mut statement = conn.prepare(sql).map_err(fail)?;
    if mode == QueryMode::Read && !statement.readonly() {
        return Err(QueryError::Refused(
            "this query only reads; use a write to change data".into(),
        ));
    }
    if statement.parameter_count() != values.len() {
        return Err(QueryError::Refused(format!(
            "the statement has {} parameters and {} were given",
            statement.parameter_count(),
            values.len()
        )));
    }
    for (index, value) in values.iter().enumerate() {
        statement.raw_bind_parameter(index + 1, value).map_err(fail)?;
    }
    let columns: Vec<String> = statement.column_names().iter().map(|c| c.to_string()).collect();
    let writes = !statement.readonly();
    let mut rows = Vec::new();
    let mut bytes = 0usize;
    {
        let mut cursor = statement.raw_query();
        while let Some(row) = cursor.next().map_err(fail)? {
            if rows.len() == limits.max_rows {
                return Err(QueryError::TooLarge(format!(
                    "more than {} rows; narrow the query or add LIMIT",
                    limits.max_rows
                )));
            }
            let mut values = Vec::with_capacity(columns.len());
            for index in 0..columns.len() {
                let (value, size) = cell(row.get_ref(index).map_err(fail)?);
                bytes = bytes.saturating_add(size);
                values.push(value);
            }
            if bytes > limits.max_bytes {
                return Err(QueryError::TooLarge(format!(
                    "the result is larger than {} KiB; select less",
                    limits.max_bytes / 1024
                )));
            }
            rows.push(values);
        }
    }
    drop(statement);
    let changes = (mode == QueryMode::Write).then(|| if writes { conn.changes() } else { 0 });
    Ok(QueryOutcome {
        columns,
        rows,
        changes,
        changed_tables: vec![],
    })
}

#[cfg(test)]
#[path = "database_tests.rs"]
mod tests;
