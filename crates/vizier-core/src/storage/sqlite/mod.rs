use std::sync::Arc;

use anyhow::Result;
use rusqlite::Connection;

use crate::error::VizierError;
use crate::storage::sql::SqlValue;
use crate::storage::VizierStorageProvider;
use crate::utils::build_path;

pub(crate) mod agent;
mod agent_change;
pub mod artifact;
mod detached_script;
mod ui_page;
mod subagent;
mod catalogue;
pub(crate) mod cleanup;
mod client_call;
mod collection;
pub(crate) mod core_revision;
mod dream_journal;
pub(crate) mod fence;
#[cfg(test)]
mod fence_tests;
mod global_config;
mod history;
#[cfg(test)]
mod history_search_tests;
mod global_secret;
mod install_integration;
mod integration;
mod learning;
mod media_catalogue;
mod catalogue_source;
mod memory;
pub(crate) mod memory_revision;
mod notification;
mod platform_link;
mod rail;
mod conversation_pin;
mod provider;
mod question;
mod reaction;
mod scratch;
mod share;
pub(crate) mod upload;
mod secret;
mod custom_tool;
pub(crate) use custom_tool::delete_agent_custom_tools;
pub(crate) mod session;
mod session_file;
mod sso_session;
mod state;
pub(crate) mod task;
mod task_run;
pub(crate) mod trigger;
mod turn;
pub(crate) mod usage;
mod user;
mod whatsapp;

#[derive(Clone)]
pub struct SqlStorage {
    /// Every storage method checks a connection out of here (`self.conn.lock()?`).
    pub conn: crate::storage::sql::SqlStore,
    /// Every saved or relabelled session file, for `SessionFrame::File`.
    pub session_files: tokio::sync::broadcast::Sender<(
        crate::schema::VizierSession,
        crate::schema::session_file::SessionFileRecord,
    )>,
    /// The workspace cipher. `disabled()` for tests and the pre-encryption
    /// filesystem import; production always enables it.
    pub(crate) cipher: crate::encryption::SecretCipher,
    /// Which integration settings are secret, from the kind registry.
    pub(crate) secret_paths: Arc<dyn crate::encryption::IntegrationSecretPaths>,
    /// The ownership fences this process holds.
    /// Shared by every clone, so one process has one registry; empty until something claims.
    pub(crate) fences: Arc<crate::storage::fence::Fences>,
}

/// The memory tables: the documents (`memory_node`, their bodies in `content`), their links
/// (`memory_edge`) and the derived passage coordinate table (`memory_passage`,
/// `specs/009-memory-semantic-chunking/data-model.md` §3), split out from `init_schema` so unit
/// tests (`src/storage/memory_bundle.rs`) can stand up just these tables against an in-memory
/// connection without the rest of the application schema.
///
/// `memory_node` is the source of truth for memory; edges and
/// passages are derived from it. For `memory_passage` specifically, the *absence* of rows for a document is the only marker that it
/// has not been chunked yet — there is no separate progress table.
pub fn init_memory_graph_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS memory_node (
            agent_id TEXT NOT NULL,
            bundle TEXT NOT NULL,
            path TEXT NOT NULL,
            slug TEXT NOT NULL,
            title TEXT NOT NULL,
            tags_json TEXT NOT NULL,
            attachment_count INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            read_count INTEGER NOT NULL DEFAULT 0,
            content TEXT,
            PRIMARY KEY (agent_id, bundle, path)
        );
        CREATE INDEX IF NOT EXISTS idx_memory_node_agent_bundle ON memory_node(agent_id, bundle);

        CREATE TABLE IF NOT EXISTS memory_edge (
            agent_id TEXT NOT NULL,
            source_bundle TEXT NOT NULL,
            source_path TEXT NOT NULL,
            target_bundle TEXT NOT NULL,
            target_path TEXT,
            target_kind TEXT NOT NULL,
            broken INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_memory_edge_source ON memory_edge(agent_id, source_bundle, source_path);
        CREATE INDEX IF NOT EXISTS idx_memory_edge_target ON memory_edge(agent_id, target_bundle, target_path);

        CREATE TABLE IF NOT EXISTS memory_passage (
            agent_id TEXT NOT NULL,
            bundle TEXT NOT NULL,
            path TEXT NOT NULL,
            ordinal INTEGER NOT NULL,
            line_start INTEGER NOT NULL,
            line_end INTEGER NOT NULL,
            char_start INTEGER NOT NULL,
            char_end INTEGER NOT NULL,
            continues INTEGER NOT NULL DEFAULT 0,
            content_hash TEXT NOT NULL,
            PRIMARY KEY (agent_id, bundle, path, ordinal)
        );
        CREATE INDEX IF NOT EXISTS idx_memory_passage_doc ON memory_passage(agent_id, bundle, path);
        ",
    )?;
    // A database from before memory moved into it. The body stays NULL until the
    // one-time file migration fills it.
    add_column_if_missing(conn, "memory_node", "content", "TEXT")?;
    Ok(())
}

/// The append-only version-history tables (`core_revision`/`memory_revision`,
/// specs/006-memory-version-history/data-model.md). Split out like `init_memory_graph_schema`
/// so the `core_revision`/`memory_revision`/`memory_bundle` unit tests can stand them up on an
/// in-memory connection.
pub fn init_revision_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS core_revision (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            agent_id TEXT NOT NULL,
            seq INTEGER NOT NULL,
            content TEXT NOT NULL,
            actor_kind TEXT NOT NULL,
            actor_id TEXT,
            actor_name TEXT,
            trigger TEXT NOT NULL,
            restored_from INTEGER,
            created_at INTEGER NOT NULL,
            UNIQUE(agent_id, seq)
        );
        CREATE INDEX IF NOT EXISTS idx_core_rev_doc ON core_revision(agent_id, seq DESC);

        CREATE TABLE IF NOT EXISTS memory_revision (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            agent_id TEXT NOT NULL,
            bundle TEXT NOT NULL,
            path TEXT NOT NULL,
            seq INTEGER NOT NULL,
            content TEXT,
            deleted INTEGER NOT NULL DEFAULT 0,
            actor_kind TEXT NOT NULL,
            actor_id TEXT,
            actor_name TEXT,
            trigger TEXT NOT NULL,
            restored_from INTEGER,
            created_at INTEGER NOT NULL,
            UNIQUE(agent_id, bundle, path, seq)
        );
        CREATE INDEX IF NOT EXISTS idx_mem_rev_doc ON memory_revision(agent_id, bundle, path, seq DESC);
        CREATE INDEX IF NOT EXISTS idx_mem_rev_agent ON memory_revision(agent_id);
        ",
    )?;
    // The dream cycle that made a revision. Tracked for removal in #82.
    add_column_if_missing(conn, "core_revision", "dream_cycle_id", "TEXT")?;
    add_column_if_missing(conn, "memory_revision", "dream_cycle_id", "TEXT")?;
    conn.execute_batch(
        "
        CREATE INDEX IF NOT EXISTS idx_core_rev_cycle ON core_revision(agent_id, dream_cycle_id);
        CREATE INDEX IF NOT EXISTS idx_mem_rev_cycle ON memory_revision(agent_id, dream_cycle_id);
        ",
    )?;
    Ok(())
}

/// `INSERT` of `id` and `columns`, numbered in that order.
pub(crate) fn insert_statement(table: &str, columns: &[&str]) -> String {
    let places = (1..=columns.len() + 1).map(|i| format!("?{i}")).collect::<Vec<_>>().join(", ");
    format!("INSERT INTO {table} (id, {}) VALUES ({places})", columns.join(", "))
}

/// `UPDATE` of `columns` by `id`, taking the values [`insert_statement`] takes.
pub(crate) fn update_statement(table: &str, columns: &[&str]) -> String {
    let sets = columns.iter().enumerate().map(|(i, c)| format!("{c} = ?{}", i + 2)).collect::<Vec<_>>();
    format!("UPDATE {table} SET {} WHERE id = ?1", sets.join(", "))
}

pub(crate) fn text(value: impl Into<String>) -> SqlValue {
    SqlValue::Text(value.into())
}

pub(crate) fn opt_text(value: Option<impl Into<String>>) -> SqlValue {
    value.map_or(SqlValue::Null, text)
}

impl SqlStorage {
    /// Register sqlite-vec for every connection opened after this call. Idempotent.
    fn register_sqlite_vec() {
        // SAFETY: `sqlite3_vec_init` has exactly the signature SQLite expects of an auto-loaded
        // extension entry point; registering the same pointer twice is a no-op.
        unsafe {
            rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute::<
                *const (),
                unsafe extern "C" fn(
                    *mut rusqlite::ffi::sqlite3,
                    *mut *mut std::ffi::c_char,
                    *const rusqlite::ffi::sqlite3_api_routines,
                ) -> i32,
            >(
                sqlite_vec::sqlite3_vec_init as *const (),
            )));
        }
    }

    pub fn open_connection(workspace: &str) -> Result<Connection> {
        let db_path = build_path(workspace, &[".runtime"]);
        std::fs::create_dir_all(&db_path)?;

        let db_file = db_path.join("vizier.db");

        Self::register_sqlite_vec();
        let conn = Connection::open(&db_file)?;

        conn.execute_batch("PRAGMA journal_mode=WAL;")?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        conn.execute_batch("PRAGMA busy_timeout=5000;")?;

        Self::init_baseline(&conn)?;

        Ok(conn)
    }

    /// Open an existing workspace database without writing to it (no schema init, no WAL
    /// switch), for `vizier storage migrate`. `None` when the workspace has no database.
    pub(crate) fn open_read_only(workspace: &std::path::Path) -> Result<Option<Connection>> {
        let db_file = workspace.join(".runtime").join("vizier.db");
        if !db_file.is_file() {
            return Ok(None);
        }
        Self::register_sqlite_vec();
        let conn = Connection::open_with_flags(
            &db_file,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.execute_batch("PRAGMA busy_timeout=5000;")?;
        Ok(Some(conn))
    }

    /// The schema this binary creates on SQLite, on a scratch in-memory database: what a
    /// migration source must match.
    pub(crate) fn expected_schema() -> Result<Connection> {
        Self::register_sqlite_vec();
        let conn = Connection::open_in_memory()?;
        Self::init_schema(&conn)?;
        Ok(conn)
    }

    pub fn new(conn: crate::storage::sql::SqlStore) -> Self {
        Self {
            conn,
            session_files: tokio::sync::broadcast::channel(64).0,
            cipher: crate::encryption::SecretCipher::disabled(),
            secret_paths: Arc::new(crate::encryption::NoIntegrationSecretPaths),
            fences: Arc::default(),
        }
    }

    /// The production constructor: every in-scope secret read/write goes through `cipher`, and
    /// integration settings are classified by `secret_paths`. No schema change.
    pub fn with_secrets(
        conn: crate::storage::sql::SqlStore,
        cipher: crate::encryption::SecretCipher,
        secret_paths: Arc<dyn crate::encryption::IntegrationSecretPaths>,
    ) -> Self {
        Self {
            conn,
            session_files: tokio::sync::broadcast::channel(64).0,
            cipher,
            secret_paths,
            fences: Arc::default(),
        }
    }

    pub fn bundle_store(&self) -> crate::storage::memory_bundle::BundleMemoryStore {
        crate::storage::memory_bundle::BundleMemoryStore::new(self.conn.clone())
    }

    /// The whole current schema: the baseline and every numbered migration.
    pub(crate) fn init_schema(conn: &Connection) -> Result<()> {
        Self::init_baseline(conn)?;
        crate::storage::migrations::apply_all(&crate::storage::sql::sqlite::borrowed(conn))
    }

    /// Version 0 of the numbered migrations: idempotent, run on every start.
    pub(crate) fn init_baseline(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS memory (
                id TEXT PRIMARY KEY,
                agent_id TEXT NOT NULL,
                slug TEXT NOT NULL,
                visibility TEXT NOT NULL,
                data TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_memory_agent ON memory(agent_id);
            CREATE INDEX IF NOT EXISTS idx_memory_visibility ON memory(visibility);

            CREATE TABLE IF NOT EXISTS task (
                id TEXT PRIMARY KEY,
                agent_id TEXT NOT NULL,
                slug TEXT NOT NULL,
                is_active INTEGER NOT NULL DEFAULT 1,
                data TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_task_agent ON task(agent_id);

            CREATE TABLE IF NOT EXISTS session_detail (
                id TEXT PRIMARY KEY,
                agent_id TEXT NOT NULL,
                channel TEXT NOT NULL,
                topic TEXT,
                data TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_sd_agent ON session_detail(agent_id);

            CREATE TABLE IF NOT EXISTS \"user\" (
                user_id TEXT PRIMARY KEY,
                username TEXT NOT NULL UNIQUE,
                data TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS user_profile (
                user_id TEXT PRIMARY KEY,
                data TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS role (
                role_id TEXT PRIMARY KEY,
                is_system INTEGER NOT NULL DEFAULT 0,
                data TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS api_key (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                key_hash TEXT NOT NULL UNIQUE,
                data TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_apikey_user ON api_key(user_id);
            CREATE INDEX IF NOT EXISTS idx_apikey_hash ON api_key(key_hash);

            CREATE TABLE IF NOT EXISTS agent_config (
                agent_id TEXT PRIMARY KEY,
                data TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS agent_core (
                agent_id TEXT PRIMARY KEY,
                content TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS provider_config (
                variant TEXT PRIMARY KEY,
                data TEXT NOT NULL
            );

            -- One Bedrock SSO session per profile (spec 044, research D3). `data` is the
            -- SecretCipher envelope of the session secret, AAD-bound to the profile.
            CREATE TABLE IF NOT EXISTS bedrock_sso_session (
                profile TEXT PRIMARY KEY,
                data TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS custom_provider (
                id TEXT PRIMARY KEY,
                data TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS model_collection (
                id TEXT PRIMARY KEY,
                data TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS catalogue_snapshot (
                id          INTEGER PRIMARY KEY CHECK (id = 1),
                schema      INTEGER NOT NULL,
                source_url  TEXT NOT NULL,
                etag        TEXT,
                fetched_at  INTEGER NOT NULL,
                checked_at  INTEGER NOT NULL,
                last_error  TEXT,
                failed_at   INTEGER,
                data        BLOB NOT NULL
            );

            CREATE TABLE IF NOT EXISTS catalogue_logo (
                id          TEXT PRIMARY KEY,
                svg         BLOB,
                fetched_at  INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS global_config (
                key TEXT PRIMARY KEY,
                data TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS dream_journal (
                id TEXT PRIMARY KEY,
                agent_id TEXT NOT NULL,
                dream_cycle_id TEXT,
                stage TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                data TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_dj_agent ON dream_journal(agent_id);
            CREATE INDEX IF NOT EXISTS idx_dj_cycle ON dream_journal(dream_cycle_id);

            CREATE TABLE IF NOT EXISTS state (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS session_file (
                id TEXT PRIMARY KEY,
                session_slug TEXT NOT NULL,
                agent_id TEXT NOT NULL,
                data TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_sf_session ON session_file(session_slug, agent_id);
            ",
        )?;

        // FTS5 table for memory content search
        // We use content sync (external content) with triggers
        conn.execute_batch(
            "
            CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(
                id UNINDEXED,
                title,
                content,
                tags,
                content='memory',
                content_rowid='rowid'
            );

            CREATE TRIGGER IF NOT EXISTS memory_ai AFTER INSERT ON memory BEGIN
                INSERT INTO memory_fts(rowid, id, title, content, tags)
                VALUES (new.rowid, new.id,
                    json_extract(new.data, '$.title'),
                    json_extract(new.data, '$.content'),
                    json_extract(new.data, '$.tags'));
            END;

            CREATE TRIGGER IF NOT EXISTS memory_ad AFTER DELETE ON memory BEGIN
                INSERT INTO memory_fts(memory_fts, rowid, id, title, content, tags)
                VALUES ('delete', old.rowid, old.id,
                    json_extract(old.data, '$.title'),
                    json_extract(old.data, '$.content'),
                    json_extract(old.data, '$.tags'));
            END;

            CREATE TRIGGER IF NOT EXISTS memory_au AFTER UPDATE ON memory BEGIN
                INSERT INTO memory_fts(memory_fts, rowid, id, title, content, tags)
                VALUES ('delete', old.rowid, old.id,
                    json_extract(old.data, '$.title'),
                    json_extract(old.data, '$.content'),
                    json_extract(old.data, '$.tags'));
                INSERT INTO memory_fts(rowid, id, title, content, tags)
                VALUES (new.rowid, new.id,
                    json_extract(new.data, '$.title'),
                    json_extract(new.data, '$.content'),
                    json_extract(new.data, '$.tags'));
            END;
            ",
        )?;

        // When a person was last seen and the visit before it (spec 024, "Since you were
        // away"). Tracked for removal in #82.
        add_column_if_missing(conn, "user", "last_seen_at", "TEXT")?;
        add_column_if_missing(conn, "user", "previous_visit_at", "TEXT")?;
        // A role's optional list of allowed collections and providers (#82).
        add_column_if_missing(conn, "role", "models", "TEXT")?;

        init_artifact_schema(conn)?;
        init_history_baseline(conn)?;
        init_reaction_schema(conn)?;
        init_memory_graph_schema(conn)?;
        init_revision_schema(conn)?;
        init_task_run_schema(conn)?;
        init_trigger_schema(conn)?;
        init_integration_schema(conn)?;
        init_usage_schema(conn)?;
        init_client_call_schema(conn)?;
        init_question_schema(conn)?;
        init_sensitive_ask_schema(conn)?;
        init_scratch_schema(conn)?;
        init_turn_schema(conn)?;
        init_learning_schema(conn)?;
        init_secret_schema(conn)?;
        init_media_catalogue_schema(conn)?;
        init_catalogue_source_schema(conn)?;
        init_notification_schema(conn)?;
        init_detached_script_schema(conn)?;
        init_subagent_schema(conn)?;
        init_custom_tool_schema(conn)?;
        init_ui_page_schema(conn)?;
        share::init_share_schema(conn)?;
        upload::init_upload_schema(conn)?;
        platform_link::init_platform_link_schema(conn)?;
        rail::init_rail_schema(conn)?;
        conversation_pin::init_conversation_pin_schema(conn)?;
        agent_change::init_agent_change_schema(conn)?;
        // Agent apps. The server never runs them; the tables are only made by a
        // build that carries them.
        init_ownership_schema(conn)?;

        Ok(())
    }
}

/// Row ownership: the `owner_fence` table, one
/// row per ownership scope, and the recovery indexes. Runs after the `init_*_schema` of the five
/// tables of in-flight work, each of which adds its own owner columns ([`add_owner_columns`]).
pub fn init_ownership_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS owner_fence (
            scope       TEXT PRIMARY KEY,
            node        TEXT NOT NULL,
            token       INTEGER NOT NULL,
            lease_token INTEGER,
            claimed_at  TEXT NOT NULL
        );
        ",
    )?;
    let has = |table: &str| -> Result<bool> {
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |row| row.get::<_, i64>(0),
        )? > 0)
    };
    // The recovery predicates, per agent (`detached_script (agent_id, state)` is
    // `idx_detached_agent_state`).
    if has("client_tool_call")? {
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_client_call_agent_status ON client_tool_call(agent_id, status);",
        )?;
    }
    if has("sensitive_ask")? {
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_sa_agent_state ON sensitive_ask(agent_id, state);",
        )?;
    }
    Ok(())
}

/// Subagents: one row per worker, owned like the
/// other in-flight tables. Split out so the tests in `src/storage/sqlite/subagent.rs`
/// can build just this table.
pub fn init_subagent_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS subagent (
            id                 TEXT PRIMARY KEY,
            agent_id           TEXT NOT NULL,
            hiring_channel     TEXT NOT NULL,
            hiring_topic       TEXT,
            parent_detached_id TEXT,
            group_id           TEXT NOT NULL,
            position           INTEGER NOT NULL,
            group_size         INTEGER NOT NULL,
            worker_topic       TEXT NOT NULL,
            task               TEXT NOT NULL,
            timeout_secs       INTEGER NOT NULL,
            state              TEXT NOT NULL,
            stop_reason        TEXT,
            question           TEXT,
            result             TEXT,
            result_truncated   INTEGER NOT NULL DEFAULT 0,
            error              TEXT,
            outcome_seq        INTEGER NOT NULL DEFAULT 0,
            seen_seq           INTEGER NOT NULL DEFAULT 0,
            delivered_seq      INTEGER NOT NULL DEFAULT 0,
            deadline_at        INTEGER,
            remaining_ms       INTEGER,
            created_at         INTEGER NOT NULL,
            updated_at         INTEGER NOT NULL,
            ended_at           INTEGER,
            owner_node         TEXT,
            owner_token        INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_subagent_hiring ON subagent(agent_id, hiring_channel, hiring_topic, created_at);
        CREATE INDEX IF NOT EXISTS idx_subagent_agent_state ON subagent(agent_id, state);
        CREATE UNIQUE INDEX IF NOT EXISTS idx_subagent_worker ON subagent(worker_topic);
        ",
    )?;
    // Consultations: a row with a consultee is a
    // consultation of another agent. New columns, not compatibility code.
    add_column_if_missing(conn, "subagent", "consultee_id", "TEXT")?;
    add_column_if_missing(conn, "subagent", "principal_user_id", "TEXT")?;
    add_column_if_missing(conn, "subagent", "follow_ups", "INTEGER NOT NULL DEFAULT 0")?;
    // The model and effort of the hiring turn, as JSON (#82).
    add_column_if_missing(conn, "subagent", "run_choice", "TEXT")?;
    // The files of the newest question or answer, as JSON (#82).
    add_column_if_missing(conn, "subagent", "outcome_files", "TEXT")?;
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_subagent_consultee ON subagent(consultee_id) \
         WHERE consultee_id IS NOT NULL;",
    )?;
    Ok(())
}

/// Detached scripts: one row per detached
/// `execute_python` run, owned like the other in-flight tables. Split out so the
/// tests in `src/storage/sqlite/detached_script.rs` can build just this table.
pub fn init_detached_script_schema(conn: &Connection) -> Result<()> {
    // Spec 058 replaced background jobs: their tables and notifications go, with no data
    // migration (an old job has nothing to resume). Tracked for removal in #82.
    conn.execute_batch(
        "
        DROP TABLE IF EXISTS background_piece;
        DROP TABLE IF EXISTS background_job;
        ",
    )?;
    if conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'notification'",
            [],
            |row| row.get::<_, i64>(0),
        )?
        > 0
    {
        conn.execute("DELETE FROM notification WHERE category = 'background_job'", [])?;
    }
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS detached_script (
            id              TEXT PRIMARY KEY,
            agent_id        TEXT NOT NULL,
            session_channel TEXT NOT NULL,
            session_topic   TEXT,
            parent_id       TEXT,
            depth           INTEGER NOT NULL,
            intent          TEXT NOT NULL,
            state           TEXT NOT NULL,
            timeout_secs    INTEGER NOT NULL,
            code            TEXT NOT NULL,
            tool_calls      TEXT NOT NULL DEFAULT '[]',
            created_at      INTEGER NOT NULL,
            finished_at     INTEGER,
            outcome         TEXT,
            delivered_at    INTEGER,
            cancelled_by    TEXT,
            owner_node      TEXT,
            owner_token     INTEGER
        );
        -- recovery and the running list
        CREATE INDEX IF NOT EXISTS idx_detached_agent_state ON detached_script(agent_id, state);
        -- the delivery claim and the panel
        CREATE INDEX IF NOT EXISTS idx_detached_session ON detached_script(agent_id, session_channel, session_topic, state, delivered_at);
        -- the cancel cascade
        CREATE INDEX IF NOT EXISTS idx_detached_parent ON detached_script(parent_id);
        ",
    )?;
    Ok(())
}

/// The `owner_node`/`owner_token` columns of a table of in-flight work (`session_turn`,
/// `task_run`, `client_tool_call`, `sensitive_ask`), called by that table's own
/// `init_*_schema`. A null `owner_token` is a row written before 057, read as owned by an expired
/// owner; the ten `add_column_if_missing` calls and that rule are tracked for removal in #82.
fn add_owner_columns(conn: &Connection, table: &str) -> Result<()> {
    add_column_if_missing(conn, table, "owner_node", "TEXT")?;
    add_column_if_missing(conn, table, "owner_token", "INTEGER")?;
    Ok(())
}

/// The artifact tables. Metadata, change events
/// and the derived reference index; content lives on disk under `artifacts/`. Events have no
/// foreign-key cascade so a deletion record survives its artifact row.
pub fn init_artifact_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS artifact (
            id            TEXT PRIMARY KEY,
            agent_id      TEXT NOT NULL,
            name          TEXT NOT NULL,
            kind          TEXT NOT NULL,
            mime_type     TEXT NOT NULL,
            size          INTEGER NOT NULL,
            version       INTEGER NOT NULL,
            content_file  TEXT NOT NULL,
            origin_channel TEXT,
            origin_topic  TEXT,
            source_filename TEXT,
            created_by    TEXT NOT NULL,
            created_at    INTEGER NOT NULL,
            updated_at    INTEGER NOT NULL,
            UNIQUE (agent_id, name)
        );
        CREATE INDEX IF NOT EXISTS idx_artifact_agent_updated
            ON artifact(agent_id, updated_at DESC, id DESC);
        CREATE INDEX IF NOT EXISTS idx_artifact_agent_kind
            ON artifact(agent_id, kind, updated_at DESC, id DESC);

        CREATE TABLE IF NOT EXISTS artifact_event (
            id            TEXT PRIMARY KEY,
            agent_id      TEXT NOT NULL,
            artifact_id   TEXT NOT NULL,
            artifact_name TEXT NOT NULL,
            action        TEXT NOT NULL,
            actor         TEXT NOT NULL,
            source_channel TEXT,
            source_topic  TEXT,
            source_filename TEXT,
            created_at    INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_artifact_event_agent_time
            ON artifact_event(agent_id, created_at DESC, id DESC);
        CREATE INDEX IF NOT EXISTS idx_artifact_event_artifact
            ON artifact_event(artifact_id, created_at);

        CREATE TABLE IF NOT EXISTS artifact_reference (
            artifact_id  TEXT NOT NULL,
            agent_id     TEXT NOT NULL,
            kind         TEXT NOT NULL,
            target       TEXT NOT NULL,
            session_slug TEXT,
            history_uid  TEXT,
            channel      TEXT,
            topic        TEXT,
            bundle       TEXT,
            path         TEXT,
            label        TEXT NOT NULL,
            created_at   INTEGER NOT NULL,
            PRIMARY KEY (artifact_id, kind, target)
        );
        CREATE INDEX IF NOT EXISTS idx_artifact_ref_artifact
            ON artifact_reference(artifact_id, kind, created_at);
        CREATE INDEX IF NOT EXISTS idx_artifact_ref_session
            ON artifact_reference(kind, agent_id, session_slug);
        CREATE INDEX IF NOT EXISTS idx_artifact_ref_memory
            ON artifact_reference(kind, agent_id, bundle, path);
        ",
    )?;
    Ok(())
}

/// The notification inbox: one row per notable event, and one read row per person
/// who has read it. New tables, so no migration; `notification_read` cascades with its
/// notification. Split out like [`init_scratch_schema`] so the tests in
/// `src/storage/sqlite/notification.rs` can stand them up against an in-memory connection.
pub fn init_notification_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS notification (
            id               INTEGER PRIMARY KEY AUTOINCREMENT,
            event_key        TEXT NOT NULL UNIQUE,
            agent_id         TEXT NOT NULL,
            audience_user_id TEXT,
            category         TEXT NOT NULL,
            tone        TEXT NOT NULL,
            summary     TEXT NOT NULL,
            href        TEXT NOT NULL,
            created_at  INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_notification_created
            ON notification(created_at DESC, id DESC);

        CREATE INDEX IF NOT EXISTS idx_notification_agent_created
            ON notification(agent_id, created_at DESC, id DESC);

        CREATE TABLE IF NOT EXISTS notification_read (
            user_id         TEXT NOT NULL,
            notification_id INTEGER NOT NULL REFERENCES notification(id) ON DELETE CASCADE,
            read_at         INTEGER NOT NULL,
            PRIMARY KEY (user_id, notification_id)
        );
        ",
    )?;
    // Spec 029 grew a per-person audience after the table first shipped on a dev branch:
    // a WebUI chat reply belongs to one person. Everyone else keeps the default (NULL).
    add_column_if_missing(conn, "notification", "audience_user_id", "TEXT")?;
    // Spec 051: where a row came from (the session as JSON, or a stored title for a source with
    // no session) and a short plain-text excerpt. Old rows keep NULL and read as their summary.
    add_column_if_missing(conn, "notification", "source_session", "TEXT")?;
    add_column_if_missing(conn, "notification", "source_title", "TEXT")?;
    add_column_if_missing(conn, "notification", "excerpt", "TEXT")?;
    // Spec 053: which Workspace a message was written in, and who wrote it (a person's user id or
    // an agent's id), so its author is never notified of it.
    add_column_if_missing(conn, "notification", "workspace_id", "TEXT")?;
    add_column_if_missing(conn, "notification", "author", "TEXT")?;
    // Discord and Telegram no longer notify; the hourly aggregate rows an older build wrote are
    // dropped (their read rows cascade). Tracked for removal on #82.
    conn.execute("DELETE FROM notification WHERE category = 'channel_replies'", [])?;
    Ok(())
}

/// The interactive page tables: pages and their
/// versions. The HTML is in the blob store. New tables, so no migration is needed. Split out so
/// the storage tests can stand them up in memory.
pub fn init_ui_page_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(UI_PAGE_SCHEMA)?;
    Ok(())
}

/// Shared by SQLite init and the PostgreSQL migration `0011_ui_pages.sql`, which spells the same
/// tables. Times are epoch milliseconds; JSON is kept as text.
const UI_PAGE_SCHEMA: &str = "
        CREATE TABLE IF NOT EXISTS ui_page (
            id              TEXT PRIMARY KEY,
            agent_id        TEXT NOT NULL,
            session_channel TEXT NOT NULL,
            session_topic   TEXT,
            title           TEXT NOT NULL,
            latest_version  INTEGER NOT NULL,
            state           TEXT,
            state_seq       INTEGER NOT NULL DEFAULT 0,
            created_at      INTEGER NOT NULL,
            updated_at      INTEGER NOT NULL,
            owner_node      TEXT,
            owner_token     INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_ui_page_session
            ON ui_page(agent_id, session_channel, session_topic);

        CREATE TABLE IF NOT EXISTS ui_page_version (
            page_id      TEXT NOT NULL,
            version      INTEGER NOT NULL,
            size         INTEGER NOT NULL,
            sha256       TEXT NOT NULL,
            origin       TEXT NOT NULL,
            base_version INTEGER,
            edit_count   INTEGER,
            verification TEXT NOT NULL,
            history_uid  TEXT,
            created_at   INTEGER NOT NULL,
            owner_node   TEXT,
            owner_token  INTEGER,
            PRIMARY KEY (page_id, version)
        );
";

/// The custom tool tables: tools, their
/// immutable versions, agent-owned categories and the lifecycle event log. New tables, so no
/// migration is needed. Split out so the storage tests can stand them up in memory.
pub fn init_custom_tool_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(CUSTOM_TOOL_SCHEMA)?;
    Ok(())
}

/// Shared by SQLite init and the PostgreSQL migration `0010_custom_tools.sql`, which spells
/// the same tables.
const CUSTOM_TOOL_SCHEMA: &str = "
        CREATE TABLE IF NOT EXISTS custom_tool (
            id             TEXT PRIMARY KEY,
            agent_id       TEXT NOT NULL,
            name           TEXT NOT NULL,
            category       TEXT NOT NULL,
            current_seq    INTEGER NOT NULL,
            enabled        INTEGER NOT NULL DEFAULT 1,
            disabled_by    TEXT,
            last_called_at INTEGER,
            created_at     INTEGER NOT NULL,
            updated_at     INTEGER NOT NULL,
            UNIQUE (agent_id, name)
        );
        CREATE INDEX IF NOT EXISTS idx_custom_tool_agent
            ON custom_tool(agent_id, enabled, category);

        CREATE TABLE IF NOT EXISTS custom_tool_version (
            agent_id           TEXT NOT NULL,
            tool_id            TEXT NOT NULL,
            seq                INTEGER NOT NULL,
            name               TEXT NOT NULL,
            category           TEXT NOT NULL,
            description        TEXT NOT NULL,
            input_schema       TEXT NOT NULL,
            output_description TEXT,
            script             TEXT NOT NULL,
            calls              TEXT NOT NULL,
            sample_input       TEXT,
            actor_kind         TEXT NOT NULL,
            actor_id           TEXT,
            actor_name         TEXT,
            dream_cycle_id     TEXT,
            trigger_kind       TEXT NOT NULL,
            restored_from      INTEGER,
            reason             TEXT,
            created_at         INTEGER NOT NULL,
            PRIMARY KEY (tool_id, seq)
        );
        CREATE INDEX IF NOT EXISTS idx_custom_tool_version_agent
            ON custom_tool_version(agent_id);

        CREATE TABLE IF NOT EXISTS custom_tool_category (
            agent_id    TEXT NOT NULL,
            name        TEXT NOT NULL,
            description TEXT NOT NULL,
            updated_by  TEXT,
            updated_at  INTEGER NOT NULL,
            PRIMARY KEY (agent_id, name)
        );

        CREATE TABLE IF NOT EXISTS custom_tool_event (
            id             TEXT PRIMARY KEY,
            agent_id       TEXT NOT NULL,
            tool_id        TEXT,
            tool_name      TEXT,
            kind           TEXT NOT NULL,
            detail         TEXT,
            actor_kind     TEXT NOT NULL,
            actor_id       TEXT,
            actor_name     TEXT,
            dream_cycle_id TEXT,
            at             INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_custom_tool_event_agent
            ON custom_tool_event(agent_id, at DESC);
";

/// The `agent_secret` and `agent_secret_event` tables (`specs/027-agent-secrets/data-model.md`
/// §1–2): an agent's named values and the append-only log of who changed which name. New
/// tables, so no migration is needed; the event log never holds a value. Split out like
/// [`init_scratch_schema`] so the tests in `src/storage/sqlite/secret.rs` can stand them up
/// against an in-memory connection.
pub fn init_secret_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS agent_secret (
            agent_id   TEXT NOT NULL,
            name       TEXT NOT NULL,
            value      TEXT NOT NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            updated_by TEXT NOT NULL,
            PRIMARY KEY (agent_id, name)
        );

        CREATE TABLE IF NOT EXISTS agent_secret_event (
            id       TEXT PRIMARY KEY,
            agent_id TEXT NOT NULL,
            name     TEXT NOT NULL,
            action   TEXT NOT NULL,
            actor    TEXT NOT NULL,
            at       TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_agent_secret_event_agent
            ON agent_secret_event(agent_id, at DESC);
        ",
    )?;
    Ok(())
}

/// The `client_tool_call` table: the outcome and
/// saved state of each client tool call, keyed by its history entry's uid. Split out like
/// [`init_task_run_schema`] so the tests in `src/storage/sqlite/client_call.rs` can stand it
/// up against an in-memory connection.
pub fn init_client_call_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS client_tool_call (
            history_uid      TEXT PRIMARY KEY,
            agent_id         TEXT NOT NULL,
            channel          TEXT NOT NULL,
            topic            TEXT,
            status           TEXT NOT NULL,
            detail           TEXT,
            state            TEXT,
            state_updated_at TEXT,
            created_at       TEXT NOT NULL,
            finished_at      TEXT,
            claimed_by       TEXT,
            claimed_at       TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_client_call_session ON client_tool_call(agent_id, channel, topic);
        CREATE INDEX IF NOT EXISTS idx_client_call_pending ON client_tool_call(status) WHERE status = 'pending';
        ",
    )?;
    // The claim is a lease on the row, not a
    // status. `CREATE TABLE IF NOT EXISTS` does nothing to a table that is already there,
    // so an existing workspace gets the two columns here.
    add_column_if_missing(conn, "client_tool_call", "claimed_by", "TEXT")?;
    add_column_if_missing(conn, "client_tool_call", "claimed_at", "TEXT")?;
    add_owner_columns(conn, "client_tool_call")?;
    Ok(())
}

/// The `question_set` table: one row per set
/// the agent asked. `questions` is the immutable set; `state`, `answers` and `answerer` change
/// after the insert and are filled into the history entry on every read, exactly as
/// `client_tool_call`'s are. `short_id` is the only thing a platform control carries.
///
/// A new table needs no migration and no `add_column_if_missing`: `CREATE TABLE IF NOT EXISTS` is
/// all a table that never existed before needs. Split out like
/// [`init_client_call_schema`] so the tests in `src/storage/sqlite/question.rs` can stand it up
/// against an in-memory connection.
pub fn init_question_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS question_set (
            set_id     TEXT PRIMARY KEY,
            short_id   TEXT NOT NULL UNIQUE,
            agent_id   TEXT NOT NULL,
            channel    TEXT NOT NULL,
            channel_json TEXT NOT NULL,
            topic      TEXT,
            state      TEXT NOT NULL,
            questions  TEXT NOT NULL,
            answers    TEXT,
            answerer   TEXT,
            controls   TEXT,
            created_at INTEGER NOT NULL,
            closed_at  INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_qs_session ON question_set(agent_id, channel, topic);
        CREATE UNIQUE INDEX IF NOT EXISTS idx_qs_short ON question_set(short_id);
        ",
    )?;
    Ok(())
}

/// The `sensitive_ask` table: one row per ask
/// for a sensitive value. It holds **no value** — only that one was wanted, why, and what came of
/// it. The value lives in the running tool until the script takes it.
///
/// New table, so no migration. Split out like [`init_question_schema`] so the
/// tests can stand it up on an in-memory connection.
pub fn init_sensitive_ask_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS sensitive_ask (
            ask_id       TEXT PRIMARY KEY,
            agent_id     TEXT NOT NULL,
            channel      TEXT NOT NULL,
            channel_json TEXT NOT NULL,
            topic        TEXT,
            purpose      TEXT NOT NULL,
            label        TEXT,
            state        TEXT NOT NULL,
            requested_at INTEGER NOT NULL,
            closed_at    INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_sa_session
            ON sensitive_ask(agent_id, channel, topic, state);
        CREATE INDEX IF NOT EXISTS idx_sa_open ON sensitive_ask(state) WHERE state = 'open';
        ",
    )?;
    add_owner_columns(conn, "sensitive_ask")?;
    Ok(())
}

/// The `scratch_file` table: an agent's
/// temporary notes, private to one conversation and cleared once it goes idle. `topic` is `''`
/// for a session without one, so the upsert's `ON CONFLICT` sees one key. Split
/// out so the tests in `src/storage/sqlite/scratch.rs` can stand it up against an in-memory
/// connection.
pub fn init_scratch_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS scratch_file (
            agent_id   TEXT    NOT NULL,
            channel    TEXT    NOT NULL,
            topic      TEXT    NOT NULL DEFAULT '',
            name       TEXT    NOT NULL,
            content    TEXT    NOT NULL,
            size       INTEGER NOT NULL,
            updated_at TEXT    NOT NULL,
            PRIMARY KEY (agent_id, channel, topic, name)
        );
        ",
    )?;
    Ok(())
}

/// A linked WhatsApp device's protocol state (`storage::whatsapp`): one key-value table scoped
/// by integration, every value an encrypted envelope.
pub fn init_whatsapp_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS whatsapp_store (
            integration_id TEXT NOT NULL,
            space          TEXT NOT NULL,
            item           TEXT NOT NULL,
            value          TEXT NOT NULL,
            PRIMARY KEY (integration_id, space, item)
        );
        ",
    )?;
    Ok(())
}

/// The per-capability OpenRouter media model snapshots (`specs/028-openrouter-media-provider`
/// contract `media-catalogue-storage.md` § Table). Provider-wide, not agent-scoped, so deleting
/// an agent never touches it. Split out so `src/storage/sqlite/media_catalogue.rs` can stand it
/// up against an in-memory connection.
pub fn init_media_catalogue_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS media_catalogue_snapshot (
            capability  TEXT PRIMARY KEY CHECK (capability IN ('speech', 'transcription', 'image')),
            schema      INTEGER NOT NULL,
            fetched_at  INTEGER NOT NULL,
            checked_at  INTEGER NOT NULL,
            last_error  TEXT,
            failed_at   INTEGER,
            data        BLOB NOT NULL
        );
        ",
    )?;
    Ok(())
}

/// The catalogue sources' refreshed snapshots (spec 068, data-model §10): provider-wide, never
/// agent-scoped. models.dev keeps `catalogue_snapshot`.
pub fn init_catalogue_source_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS catalogue_source_snapshot (
            source      TEXT PRIMARY KEY,
            schema      INTEGER NOT NULL,
            fetched_at  INTEGER NOT NULL,
            checked_at  INTEGER NOT NULL,
            last_error  TEXT,
            failed_at   INTEGER,
            data        BLOB NOT NULL
        );
        ",
    )?;
    Ok(())
}

/// Accepted work that has not finished.
/// What agents learn from their chats. Rows of `learning_progress` are written by the agent's
/// owner only.
pub fn init_learning_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS learning_progress (
            agent_id      TEXT    NOT NULL,
            channel       TEXT    NOT NULL,
            topic         TEXT    NOT NULL DEFAULT '',
            session       TEXT    NOT NULL,
            reflected_seq INTEGER,
            due_at        INTEGER,
            running       INTEGER NOT NULL DEFAULT 0,
            reflection_id TEXT,
            attempts      INTEGER NOT NULL DEFAULT 0,
            owner_node    TEXT,
            owner_token   INTEGER,
            PRIMARY KEY (agent_id, channel, topic)
        );
        CREATE INDEX IF NOT EXISTS idx_learning_progress_due
            ON learning_progress (agent_id, due_at) WHERE due_at IS NOT NULL;

        CREATE TABLE IF NOT EXISTS learning_entry (
            id          TEXT    PRIMARY KEY,
            agent_id    TEXT    NOT NULL,
            session     TEXT    NOT NULL,
            learned     TEXT    NOT NULL,
            noticed     TEXT    NOT NULL,
            created_at  INTEGER NOT NULL,
            reviewed_by TEXT,
            reviewed_at INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_learning_entry_agent
            ON learning_entry (agent_id, created_at);
        CREATE INDEX IF NOT EXISTS idx_learning_entry_unreviewed
            ON learning_entry (agent_id, created_at) WHERE reviewed_by IS NULL;

        CREATE TABLE IF NOT EXISTS learning_change (
            reflection_id TEXT    NOT NULL,
            agent_id      TEXT    NOT NULL,
            kind          TEXT    NOT NULL,
            action        TEXT    NOT NULL,
            bundle        TEXT    NOT NULL DEFAULT '',
            name          TEXT    NOT NULL,
            seq           INTEGER NOT NULL DEFAULT 0,
            at            INTEGER NOT NULL,
            PRIMARY KEY (reflection_id, kind, bundle, name, seq, action)
        );
        CREATE INDEX IF NOT EXISTS idx_learning_change_version
            ON learning_change (agent_id, kind, bundle, name, seq);
        ",
    )?;
    Ok(())
}

pub fn init_turn_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS session_turn (
            id              INTEGER PRIMARY KEY AUTOINCREMENT,
            agent_id        TEXT    NOT NULL,
            channel         TEXT    NOT NULL,
            topic           TEXT    NOT NULL DEFAULT '',
            session         TEXT    NOT NULL,
            request         TEXT    NOT NULL,
            state           TEXT    NOT NULL,
            request_uid     TEXT,
            accepted_at     TEXT    NOT NULL,
            started_at      TEXT,
            resume_count    INTEGER NOT NULL DEFAULT 0,
            steps_at_resume INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_session_turn_agent ON session_turn (agent_id, id);
        ",
    )?;
    add_owner_columns(conn, "session_turn")?;
    Ok(())
}

/// The usage accounting tables, split out like
/// [`init_task_run_schema`] so the tests in `src/storage/sqlite/usage.rs` can stand them up
/// against an in-memory connection. Rows are only ever inserted, and deleted with their agent.
/// A turn is failed iff its `turn_id` is in `usage_failed_turn`: a separate keyed row, so the
/// failure mark and the turn's last insert can land in either order.
pub fn init_usage_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS usage_event (
            id                          INTEGER PRIMARY KEY,
            agent_id                    TEXT    NOT NULL,
            at                          INTEGER NOT NULL,
            activity                    TEXT    NOT NULL,
            channel                     TEXT,
            topic                       TEXT,
            place                       TEXT    NOT NULL,
            turn_id                     TEXT,
            round                       INTEGER,
            provider                    TEXT    NOT NULL DEFAULT '',
            model                       TEXT    NOT NULL DEFAULT '',
            served_model                TEXT,
            input_tokens                INTEGER NOT NULL DEFAULT 0,
            cached_input_tokens         INTEGER NOT NULL DEFAULT 0,
            cache_creation_input_tokens INTEGER NOT NULL DEFAULT 0,
            output_tokens               INTEGER NOT NULL DEFAULT 0,
            duration_ms                 INTEGER NOT NULL DEFAULT 0,
            legacy                      INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS usage_event_agent_at   ON usage_event (agent_id, at);
        CREATE INDEX IF NOT EXISTS usage_event_agent_conv ON usage_event (agent_id, channel, topic);
        CREATE INDEX IF NOT EXISTS usage_event_turn       ON usage_event (turn_id) WHERE turn_id IS NOT NULL;

        CREATE TABLE IF NOT EXISTS usage_failed_turn (
            turn_id  TEXT    PRIMARY KEY,
            agent_id TEXT    NOT NULL,
            at       INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS usage_failed_turn_agent ON usage_failed_turn (agent_id);
        ",
    )?;

    // Spec 065: media calls (images, speech, transcription, embeddings) share the table. Old rows
    // read as completions with no media amount (#82).
    for (column, decl) in [
        ("kind", "TEXT NOT NULL DEFAULT 'text'"),
        ("variant", "TEXT"),
        ("images", "INTEGER NOT NULL DEFAULT 0"),
        ("characters", "INTEGER NOT NULL DEFAULT 0"),
        ("audio_ms", "INTEGER NOT NULL DEFAULT 0"),
        ("measured", "INTEGER NOT NULL DEFAULT 0"),
        ("local", "INTEGER NOT NULL DEFAULT 0"),
        ("call_id", "TEXT"),
    ] {
        add_column_if_missing(conn, "usage_event", column, decl)?;
    }
    conn.execute(
        "CREATE INDEX IF NOT EXISTS usage_event_call ON usage_event (call_id)          WHERE call_id IS NOT NULL",
        [],
    )?;

    // An HTTP place was briefly `http:{user}:{topic}`, which loses which HTTP channel it was;
    // it is `http:{channel slug}:{topic}`. Rewrites the earlier form, and matches nothing once
    // every row has the current one.
    conn.execute(
        "UPDATE usage_event SET place = 'http:' || channel || ':' || COALESCE(topic, '') \
         WHERE channel LIKE 'http\\_\\_%' ESCAPE '\\' \
           AND place <> 'http:' || channel || ':' || COALESCE(topic, '')",
        [],
    )?;

    Ok(())
}

/// The `task_run` table, split out of
/// `init_schema` like [`init_history_schema`] so the cursor and invariant tests in
/// `src/storage/sqlite/task_run.rs` can stand up just this table against an in-memory
/// connection.
///
/// `AUTOINCREMENT` matters: `id` is the low half of the run-list page cursor and must be
/// monotonic, which a plain `INTEGER PRIMARY KEY` is not — it can reuse a rowid freed by a
/// delete, and the cursor would then skip or duplicate a run.
/// The trigger tables. `agent_trigger` holds the sealed
/// settings and the rest of the trigger as JSON; events, runs, delivery ids, triage calls and
/// monitor state each have their own table.
pub fn init_trigger_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS agent_trigger (
            id          TEXT PRIMARY KEY,
            agent_id    TEXT NOT NULL,
            slug        TEXT NOT NULL,
            kind        TEXT NOT NULL,
            is_active   INTEGER NOT NULL,
            settings    TEXT NOT NULL,
            data        TEXT NOT NULL,
            created_at  INTEGER NOT NULL
        );
        CREATE UNIQUE INDEX IF NOT EXISTS idx_agent_trigger_slug ON agent_trigger(agent_id, slug);
        CREATE INDEX IF NOT EXISTS idx_agent_trigger_kind ON agent_trigger(kind, is_active);

        CREATE TABLE IF NOT EXISTS trigger_event (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            trigger_id     TEXT NOT NULL,
            agent_id       TEXT NOT NULL,
            received_at    INTEGER NOT NULL,
            payload        TEXT,
            status         TEXT NOT NULL,
            reason         TEXT,
            untriaged      INTEGER NOT NULL DEFAULT 0,
            count          INTEGER NOT NULL DEFAULT 1,
            attempts       INTEGER NOT NULL DEFAULT 0,
            run_id         INTEGER,
            summarised_at  INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_trigger_event_queue ON trigger_event(trigger_id, status, received_at, id);
        CREATE INDEX IF NOT EXISTS idx_trigger_event_list ON trigger_event(trigger_id, received_at DESC, id DESC);
        CREATE INDEX IF NOT EXISTS idx_trigger_event_run ON trigger_event(run_id);
        CREATE INDEX IF NOT EXISTS idx_trigger_event_received ON trigger_event(received_at);

        CREATE TABLE IF NOT EXISTS trigger_run (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            trigger_id     TEXT NOT NULL,
            agent_id       TEXT NOT NULL,
            trigger_slug   TEXT NOT NULL,
            started_at     INTEGER NOT NULL,
            finished_at    INTEGER,
            state          TEXT NOT NULL,
            session_key    TEXT NOT NULL,
            delivered_at   INTEGER,
            quiet_note     TEXT,
            summarised_at  INTEGER,
            owner_node     TEXT,
            owner_token    INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_trigger_run_list ON trigger_run(trigger_id, started_at DESC, id DESC);
        CREATE INDEX IF NOT EXISTS idx_trigger_run_state ON trigger_run(state);
        -- the overlap lock: at most one running run per trigger (FR-014)
        CREATE UNIQUE INDEX IF NOT EXISTS idx_trigger_run_running ON trigger_run(trigger_id) WHERE state = 'running';

        CREATE TABLE IF NOT EXISTS trigger_delivery (
            trigger_id   TEXT NOT NULL,
            delivery_id  TEXT NOT NULL,
            event_id     INTEGER NOT NULL,
            expires_at   INTEGER NOT NULL,
            PRIMARY KEY (trigger_id, delivery_id)
        );

        CREATE TABLE IF NOT EXISTS trigger_triage_call (
            trigger_id  TEXT NOT NULL,
            at          INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_trigger_triage_call ON trigger_triage_call(trigger_id, at);

        CREATE TABLE IF NOT EXISTS trigger_monitor (
            trigger_id     TEXT PRIMARY KEY,
            state          TEXT,
            last_check_at  INTEGER,
            next_check_at  INTEGER,
            last_error     TEXT,
            failures       INTEGER NOT NULL DEFAULT 0,
            failed_at      INTEGER
        );
        ",
    )?;
    Ok(())
}

pub fn init_task_run_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS task_run (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            agent_id     TEXT NOT NULL,
            task_slug    TEXT NOT NULL,
            ran_at       INTEGER NOT NULL,
            finished_at  INTEGER,
            session_key  TEXT NOT NULL,
            state        TEXT NOT NULL
        );
        -- the run list: newest-first within one task, the only ordering anything asks for
        CREATE INDEX IF NOT EXISTS idx_task_run_task ON task_run(agent_id, task_slug, ran_at DESC, id DESC);
        -- the startup sweep, and the overlap check
        CREATE INDEX IF NOT EXISTS idx_task_run_state ON task_run(state);
        ",
    )?;

    add_owner_columns(conn, "task_run")?;
    Ok(())
}

/// The integration tables (`specs/016-integrations-section/data-model.md` §1–2, and
/// `specs/017-agent-self-integrations/data-model.md` §3–4 for grants and events), split out like
/// [`init_task_run_schema`] so the tests in `src/storage/sqlite/integration.rs` can stand them up
/// against an in-memory connection.
///
/// `name` is deliberately not unique: two MCP integrations may share one, and only an agent
/// may not have both attached, which `IntegrationStorage` enforces.
pub fn init_integration_schema(conn: &Connection) -> Result<()> {
    init_whatsapp_schema(conn)?;
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS integration (
            id          TEXT PRIMARY KEY,
            kind        TEXT NOT NULL,
            family      TEXT NOT NULL,
            name        TEXT NOT NULL,
            settings    TEXT NOT NULL,
            enabled     INTEGER NOT NULL,
            scope       TEXT NOT NULL,
            created_by  TEXT,
            created_at  TEXT NOT NULL,
            updated_at  TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS integration_attachment (
            integration_id TEXT NOT NULL REFERENCES integration(id) ON DELETE CASCADE,
            agent_id       TEXT NOT NULL,
            created_at     TEXT NOT NULL,
            PRIMARY KEY (integration_id, agent_id)
        );
        CREATE INDEX IF NOT EXISTS idx_integration_attachment_agent ON integration_attachment(agent_id);

        CREATE TABLE IF NOT EXISTS integration_grant (
            agent_id    TEXT NOT NULL,
            family      TEXT NOT NULL,
            granted_by  TEXT NOT NULL,
            granted_at  TEXT NOT NULL,
            PRIMARY KEY (agent_id, family)
        );

        CREATE TABLE IF NOT EXISTS integration_event (
            id               TEXT PRIMARY KEY,
            agent_id         TEXT NOT NULL,
            integration_id   TEXT,
            integration_name TEXT NOT NULL,
            family           TEXT NOT NULL,
            actor            TEXT NOT NULL,
            action           TEXT NOT NULL,
            fields           TEXT NOT NULL DEFAULT '[]',
            session          TEXT,
            at               TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_integration_event_agent ON integration_event(agent_id, at DESC);
        CREATE INDEX IF NOT EXISTS idx_integration_event_integration ON integration_event(integration_id, at DESC);

        -- A row means the kind is off for the whole install.
        CREATE TABLE IF NOT EXISTS integration_kind_off (
            kind          TEXT PRIMARY KEY,
            turned_off_by TEXT NOT NULL,
            turned_off_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS global_mcp_server (
            id          TEXT PRIMARY KEY,
            name        TEXT NOT NULL UNIQUE,
            description TEXT NOT NULL,
            settings    TEXT NOT NULL,
            enabled     INTEGER NOT NULL,
            created_by  TEXT NOT NULL,
            created_at  TEXT NOT NULL,
            updated_at  TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS global_mcp_connection (
            server_id    TEXT NOT NULL REFERENCES global_mcp_server(id) ON DELETE CASCADE,
            agent_id     TEXT NOT NULL,
            connected_by TEXT NOT NULL,
            created_at   TEXT NOT NULL,
            PRIMARY KEY (server_id, agent_id)
        );
        CREATE INDEX IF NOT EXISTS idx_global_mcp_connection_agent ON global_mcp_connection(agent_id);

        -- The secrets global MCP servers refer to. Changes are recorded below.
        CREATE TABLE IF NOT EXISTS global_secret (
            name       TEXT PRIMARY KEY,
            value      TEXT NOT NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            updated_by TEXT NOT NULL
        );

        -- The newest seq is the revision agents compare their tools with.
        CREATE TABLE IF NOT EXISTS install_integration_event (
            seq          INTEGER PRIMARY KEY,
            subject      TEXT NOT NULL,
            subject_id   TEXT NOT NULL,
            subject_name TEXT NOT NULL,
            actor        TEXT NOT NULL,
            action       TEXT NOT NULL,
            fields       TEXT NOT NULL,
            at           TEXT NOT NULL
        );
        ",
    )?;
    // specs/017-agent-self-integrations data-model §1: who made it, as a `Requester`.
    add_column_if_missing(conn, "integration", "creator", "TEXT")
        .map_err(|e| anyhow::anyhow!(e.0))?;

    Ok(())
}

/// The whole `session_history` schema on its own, split out like [`init_memory_graph_schema`]
/// so storage tests can stand up just this table against an in-memory connection.
pub fn init_history_schema(conn: &Connection) -> Result<()> {
    init_history_baseline(conn)?;
    let has_text: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('session_history') WHERE name = 'text'",
        [],
        |row| row.get(0),
    )?;
    if has_text == 0 {
        crate::storage::migrations::history_text::up(&crate::storage::sql::sqlite::borrowed(conn))?;
    }
    Ok(())
}

/// `session_history` as of version 0.
fn init_history_baseline(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS session_history (
            uid TEXT PRIMARY KEY,
            agent_id TEXT NOT NULL,
            channel TEXT NOT NULL,
            topic TEXT,
            timestamp INTEGER NOT NULL,
            content_type TEXT NOT NULL,
            data TEXT NOT NULL,
            seq INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_sh_session ON session_history(agent_id, channel, topic);
        CREATE INDEX IF NOT EXISTS idx_sh_time ON session_history(timestamp);
        CREATE INDEX IF NOT EXISTS idx_sh_agent_time ON session_history(agent_id, timestamp);
        ",
    )?;

    // `seq` postdates the table, so a database created by an earlier build has
    // `session_history` without the column and `CREATE TABLE IF NOT EXISTS` will not add it.
    // The column has to exist before `idx_sh_seq` can reference it.
    add_column_if_missing(conn, "session_history", "seq", "INTEGER")?;
    conn.execute_batch("CREATE INDEX IF NOT EXISTS idx_sh_seq ON session_history(seq);")?;

    Ok(())
}

/// The reaction tables, split out like
/// [`init_history_schema`] so the tests in `src/storage/sqlite/reaction.rs` can stand them up
/// against an in-memory connection. Must run after `init_history_schema`, which owns the
/// table both cascade from.
///
/// Also moves reactions an earlier build kept inside each history row's `data` blob into
/// `message_reaction`, clearing the blob's array. It needs no marker: after one run no row
/// has a non-empty array left, so a second run finds nothing to do.
pub fn init_reaction_schema(conn: &Connection) -> Result<()> {
    add_reactor_kind(conn)?;
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS message_reaction (
            history_uid  TEXT NOT NULL REFERENCES session_history(uid) ON DELETE CASCADE,
            reactor_kind TEXT NOT NULL DEFAULT 'person',
            reactor_id   TEXT NOT NULL,
            reactor_name TEXT,
            emoji        TEXT NOT NULL,
            added_at     INTEGER NOT NULL,
            PRIMARY KEY (history_uid, reactor_kind, reactor_id, emoji)
        );
        CREATE INDEX IF NOT EXISTS idx_reaction_uid ON message_reaction(history_uid);

        -- A live voice reply's recording (spec 055), beside the reply rather than in its history
        -- row, filled on every read like the reactions above.
        CREATE TABLE IF NOT EXISTS reply_audio (
            history_uid TEXT PRIMARY KEY REFERENCES session_history(uid) ON DELETE CASCADE,
            attachment  TEXT NOT NULL,
            added_at    INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS platform_message_link (
            agent_id    TEXT NOT NULL,
            platform    TEXT NOT NULL,
            chat_id     TEXT NOT NULL,
            message_id  TEXT NOT NULL,
            history_uid TEXT NOT NULL REFERENCES session_history(uid) ON DELETE CASCADE,
            PRIMARY KEY (agent_id, platform, chat_id, message_id)
        );
        ",
    )?;

    let legacy: Vec<(String, i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT uid, timestamp, data FROM session_history
             WHERE json_array_length(json_extract(data, '$.reactions')) > 0",
        )?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    if legacy.is_empty() {
        return Ok(());
    }

    let tx = conn.unchecked_transaction()?;
    for (uid, timestamp, data) in legacy {
        let mut entry: crate::schema::SessionHistory = match serde_json::from_str(&data) {
            Ok(entry) => entry,
            Err(err) => {
                tracing::warn!("skipping reaction migration for history entry {uid}: {err}");
                continue;
            }
        };
        for reaction in entry.reactions.drain(..) {
            tx.execute(
                "INSERT OR IGNORE INTO message_reaction
                    (history_uid, reactor_id, reactor_name, emoji, added_at)
                 VALUES (?1, ?2, NULL, ?3, ?4)",
                rusqlite::params![uid, reaction.user_id, reaction.emoji, timestamp],
            )?;
        }
        tx.execute(
            "UPDATE session_history SET data = ?1 WHERE uid = ?2",
            rusqlite::params![serde_json::to_string(&entry)?, uid],
        )?;
    }
    tx.commit()?;

    Ok(())
}

/// Rebuild a `message_reaction` made before agents could react, whose rows are all people's:
/// `reactor_kind` is part of the primary key, which SQLite cannot alter. Tracked for removal
/// in #82.
fn add_reactor_kind(conn: &Connection) -> Result<()> {
    let (columns, has_kind): (i64, i64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(name = 'reactor_kind'), 0)
         FROM pragma_table_info('message_reaction')",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if columns == 0 || has_kind > 0 {
        return Ok(());
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(
        "
        CREATE TABLE message_reaction_new (
            history_uid  TEXT NOT NULL REFERENCES session_history(uid) ON DELETE CASCADE,
            reactor_kind TEXT NOT NULL DEFAULT 'person',
            reactor_id   TEXT NOT NULL,
            reactor_name TEXT,
            emoji        TEXT NOT NULL,
            added_at     INTEGER NOT NULL,
            PRIMARY KEY (history_uid, reactor_kind, reactor_id, emoji)
        );
        INSERT INTO message_reaction_new (history_uid, reactor_id, reactor_name, emoji, added_at)
            SELECT history_uid, reactor_id, reactor_name, emoji, added_at FROM message_reaction
            WHERE history_uid IN (SELECT uid FROM session_history)
            ORDER BY rowid;
        DROP TABLE message_reaction;
        ALTER TABLE message_reaction_new RENAME TO message_reaction;
        ",
    )?;
    tx.commit()?;
    Ok(())
}

/// Add `column` to `table` when it is not there already, leaving it alone when it is.
///
/// The project's whole schema is one batch of `CREATE TABLE IF NOT EXISTS`, which by
/// construction does nothing to a table that already exists — so a column added after a
/// table shipped needs an explicit `ALTER`. The `PRAGMA table_info` guard is preferred over
/// running the `ALTER` and ignoring its error, because "duplicate column name" is the only
/// failure that would be benign to ignore and swallowing it would hide every other one.
pub fn add_column_if_missing(
    conn: &Connection,
    table: &str,
    column: &str,
    decl: &str,
) -> crate::Result<()> {
    let present = {
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_info(\"{table}\")"))
            .map_err(|err| VizierError(format!("failed to read {table} columns: {err}")))?;
        let names = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|err| VizierError(format!("failed to read {table} columns: {err}")))?;
        let mut present = false;
        for name in names {
            let name =
                name.map_err(|err| VizierError(format!("failed to read {table} columns: {err}")))?;
            if name == column {
                present = true;
                break;
            }
        }
        present
    };

    if present {
        return Ok(());
    }

    conn.execute_batch(&format!(
        "ALTER TABLE \"{table}\" ADD COLUMN \"{column}\" {decl};"
    ))
    .map_err(|err| VizierError(format!("failed to add {table}.{column}: {err}")))?;
    tracing::info!("added column {table}.{column}");

    Ok(())
}

impl VizierStorageProvider for SqlStorage {}
