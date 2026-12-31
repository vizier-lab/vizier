use std::collections::BTreeMap;

use anyhow::{Context, Result, anyhow};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{
    plugins::{fetch::PluginSource, manifest::Point},
    schema::{
        InstallEventDraft, InstallSubject,
        plugin::{
            HookOutcome, HookPlace, InstallState, Plugin, PluginEvent, PluginHealth, PluginInstall, PluginLimits, PluginNode,
            PluginVersion,
        },
    },
    storage::{
        plugin::{PluginChange, PluginStorage},
        sql::{Connection, OptionalExtension, Row, ToSql, params},
        sqlite::{
            SqlStorage,
            install_integration::{LOCK, record_install},
            integration::parse_time,
        },
    },
    time::Timestamp,
};

pub(super) fn init_plugin_schema(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS plugin (
            id           TEXT PRIMARY KEY,
            source_kind  TEXT NOT NULL,
            source       TEXT NOT NULL,
            reference    TEXT,
            subfolder    TEXT,
            secret       TEXT,
            current      TEXT NOT NULL,
            previous     TEXT,
            enabled      INTEGER NOT NULL,
            daily_cost   REAL,
            daily_calls  INTEGER,
            installed_by TEXT NOT NULL,
            installed_at TEXT NOT NULL,
            restarted_at TEXT
        );

        -- The manifest is always read whole.
        CREATE TABLE IF NOT EXISTS plugin_version (
            plugin_id   TEXT NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
            fingerprint TEXT NOT NULL,
            commit_id   TEXT,
            manifest    TEXT NOT NULL,
            approved_by TEXT NOT NULL,
            approved_at TEXT NOT NULL,
            PRIMARY KEY (plugin_id, fingerprint)
        );

        CREATE TABLE IF NOT EXISTS plugin_setting (
            plugin_id TEXT NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
            field     TEXT NOT NULL,
            value     TEXT NOT NULL,
            PRIMARY KEY (plugin_id, field)
        );

        CREATE TABLE IF NOT EXISTS plugin_install (
            id          TEXT PRIMARY KEY,
            plugin_id   TEXT,
            is_update   INTEGER NOT NULL,
            source_kind TEXT NOT NULL,
            source      TEXT NOT NULL,
            reference   TEXT,
            subfolder   TEXT,
            secret      TEXT,
            fingerprint TEXT,
            commit_id   TEXT,
            state       TEXT NOT NULL,
            problem     TEXT,
            review      TEXT,
            chosen      TEXT NOT NULL,
            daily_cost  REAL,
            daily_calls INTEGER,
            for_install TEXT,
            started_by  TEXT NOT NULL,
            approved_by TEXT,
            node        TEXT,
            updated_at  TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS plugin_node (
            node        TEXT NOT NULL,
            plugin_id   TEXT NOT NULL,
            fingerprint TEXT NOT NULL,
            health      TEXT NOT NULL,
            at          TEXT NOT NULL,
            PRIMARY KEY (node, plugin_id)
        );

        -- Where an administrator put a hook. One without a row comes last.
        CREATE TABLE IF NOT EXISTS plugin_hook_order (
            point     TEXT NOT NULL,
            guard     INTEGER NOT NULL,
            position  INTEGER NOT NULL,
            plugin_id TEXT NOT NULL,
            hook      TEXT NOT NULL,
            PRIMARY KEY (point, guard, plugin_id, hook)
        );

        -- What hooks did, never what it was about.
        CREATE TABLE IF NOT EXISTS plugin_event (
            seq          INTEGER PRIMARY KEY AUTOINCREMENT,
            at           TEXT NOT NULL,
            plugin_id    TEXT NOT NULL,
            hook         TEXT NOT NULL,
            agent_id     TEXT NOT NULL,
            point        TEXT NOT NULL,
            tool         TEXT,
            outcome      TEXT NOT NULL,
            reason       TEXT,
            bytes_before INTEGER,
            bytes_after  INTEGER,
            duration_ms  INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS plugin_event_by_plugin ON plugin_event (plugin_id, seq);
        CREATE INDEX IF NOT EXISTS plugin_event_by_time ON plugin_event (at);
        ",
    )
}

/// The columns a [`PluginSource`] is stored in.
#[derive(Default)]
struct SourceColumns {
    kind: String,
    source: String,
    reference: Option<String>,
    subfolder: Option<String>,
    secret: Option<String>,
}

impl SourceColumns {
    fn of(source: &PluginSource) -> Self {
        let kind = source.kind().to_string();
        match source.clone() {
            PluginSource::Git { url, reference, subfolder, secret } => Self { kind, source: url, reference, subfolder, secret },
            PluginSource::Archive { url, subfolder, secret } => Self { kind, source: url, subfolder, secret, ..Self::default() },
            PluginSource::Upload { file } => Self { kind, source: file, ..Self::default() },
            PluginSource::Folder { path } | PluginSource::Link { path } => Self { kind, source: path, ..Self::default() },
        }
    }

    /// From five columns that stand together in a query.
    fn read(row: &Row, first: usize) -> crate::storage::sql::Result<Self> {
        Ok(Self {
            kind: row.get(first)?,
            source: row.get(first + 1)?,
            reference: row.get(first + 2)?,
            subfolder: row.get(first + 3)?,
            secret: row.get(first + 4)?,
        })
    }

    fn source(self) -> Result<PluginSource> {
        let Self { kind, source, reference, subfolder, secret } = self;
        Ok(match kind.as_str() {
            "git" => PluginSource::Git { url: source, reference, subfolder, secret },
            "archive" => PluginSource::Archive { url: source, subfolder, secret },
            "upload" => PluginSource::Upload { file: source },
            "folder" => PluginSource::Folder { path: source },
            "link" => PluginSource::Link { path: source },
            other => return Err(anyhow!("unknown plugin source '{other}'")),
        })
    }
}

fn json<T: Serialize>(value: &T) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

fn read<T: DeserializeOwned>(text: &str, what: &str) -> Result<T> {
    serde_json::from_str(text).with_context(|| format!("{what} can't be read"))
}

fn versions(conn: &Connection, id: &str) -> Result<BTreeMap<String, PluginVersion>> {
    let mut stmt = conn.prepare(
        "SELECT fingerprint, commit_id, manifest, approved_by, approved_at FROM plugin_version WHERE plugin_id = ?1",
    )?;
    let rows = stmt
        .query_map([id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?
        .collect::<crate::storage::sql::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(fingerprint, commit, manifest, approved_by, approved_at)| {
            let manifest = read(&manifest, &format!("the manifest of plugin '{id}'"))?;
            let approved_at = parse_time(&approved_at);
            Ok((fingerprint.clone(), PluginVersion { fingerprint, commit, manifest, approved_by, approved_at }))
        })
        .collect()
}

fn settings(conn: &Connection, id: &str) -> Result<BTreeMap<String, Value>> {
    let mut stmt = conn.prepare("SELECT field, value FROM plugin_setting WHERE plugin_id = ?1")?;
    let rows = stmt
        .query_map([id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
        .collect::<crate::storage::sql::Result<Vec<_>>>()?;
    rows.into_iter().map(|(field, value)| Ok((field, read(&value, &format!("a setting of plugin '{id}'"))?))).collect()
}

fn load(conn: &Connection, id: Option<&str>) -> Result<Vec<Plugin>> {
    struct Stored {
        id: String,
        source: SourceColumns,
        current: String,
        previous: Option<String>,
        enabled: bool,
        limits: PluginLimits,
        installed_by: String,
        installed_at: String,
        restarted_at: Option<String>,
    }
    let filter = if id.is_some() { "WHERE id = ?1" } else { "" };
    let mut stmt = conn.prepare(&format!(
        "SELECT id, source_kind, source, reference, subfolder, secret, current, previous, enabled, \
         daily_cost, daily_calls, installed_by, installed_at, restarted_at FROM plugin {filter} ORDER BY id"
    ))?;
    let params: Vec<&dyn ToSql> = id.iter().map(|id| id as &dyn ToSql).collect();
    let rows = stmt
        .query_map(params.as_slice(), |row| {
            Ok(Stored {
                id: row.get(0)?,
                source: SourceColumns::read(row, 1)?,
                current: row.get(6)?,
                previous: row.get(7)?,
                enabled: row.get::<_, i64>(8)? != 0,
                limits: PluginLimits {
                    daily_cost: row.get(9)?,
                    daily_calls: row.get::<_, Option<i64>>(10)?.map(|calls| calls as u32),
                },
                installed_by: row.get(11)?,
                installed_at: row.get(12)?,
                restarted_at: row.get(13)?,
            })
        })?
        .collect::<crate::storage::sql::Result<Vec<_>>>()?;
    drop(stmt);
    rows.into_iter()
        .map(|row| {
            let mut versions = versions(conn, &row.id)?;
            let current =
                versions.remove(&row.current).ok_or_else(|| anyhow!("plugin '{}' has no version in force", row.id))?;
            Ok(Plugin {
                previous: row.previous.and_then(|previous| versions.remove(&previous)),
                settings: settings(conn, &row.id)?,
                source: row.source.source()?,
                current,
                id: row.id,
                enabled: row.enabled,
                limits: row.limits,
                installed_by: row.installed_by,
                installed_at: parse_time(&row.installed_at),
                restarted_at: row.restarted_at.as_deref().map(parse_time),
            })
        })
        .collect()
}

fn save_settings(conn: &Connection, id: &str, settings: &BTreeMap<String, Value>) -> Result<()> {
    conn.execute("DELETE FROM plugin_setting WHERE plugin_id = ?1", [id])?;
    for (field, value) in settings {
        conn.execute(
            "INSERT INTO plugin_setting (plugin_id, field, value) VALUES (?1, ?2, ?3)",
            params![id, field, json(value)?],
        )?;
    }
    Ok(())
}

/// What isn't there can't be required, nor be on by default. The settings held for it stay.
fn lift_policy(conn: &Connection, plugin: &str) -> Result<()> {
    conn.execute(
        "UPDATE connection_policy SET availability = 'available' WHERE subject_kind = 'addon' AND subject = ?1",
        [plugin],
    )?;
    Ok(())
}

const INSTALL_COLUMNS: &str = "id, plugin_id, is_update, source_kind, source, reference, subfolder, secret, \
     fingerprint, commit_id, state, problem, review, chosen, daily_cost, daily_calls, for_install, started_by, \
     approved_by, node, updated_at";

fn installs(conn: &Connection, id: Option<&str>) -> Result<Vec<PluginInstall>> {
    let filter = if id.is_some() { "WHERE id = ?1" } else { "" };
    let mut stmt =
        conn.prepare(&format!("SELECT {INSTALL_COLUMNS} FROM plugin_install {filter} ORDER BY updated_at DESC, id"))?;
    let params: Vec<&dyn ToSql> = id.iter().map(|id| id as &dyn ToSql).collect();
    type Texts = (SourceColumns, String, Option<String>, Option<String>, String, String);
    let rows = stmt
        .query_map(params.as_slice(), |row| {
            let install = PluginInstall {
                id: row.get(0)?,
                plugin_id: row.get(1)?,
                is_update: row.get::<_, i64>(2)? != 0,
                source: PluginSource::Upload { file: String::new() },
                fingerprint: row.get(8)?,
                commit: row.get(9)?,
                state: InstallState::Failed,
                problem: None,
                review: None,
                settings: BTreeMap::new(),
                limits: PluginLimits {
                    daily_cost: row.get(14)?,
                    daily_calls: row.get::<_, Option<i64>>(15)?.map(|calls| calls as u32),
                },
                for_install: row.get(16)?,
                started_by: row.get(17)?,
                approved_by: row.get(18)?,
                node: row.get(19)?,
                updated_at: crate::time::now(),
            };
            let texts: Texts =
                (SourceColumns::read(row, 3)?, row.get(10)?, row.get(11)?, row.get(12)?, row.get(13)?, row.get(20)?);
            Ok((install, texts))
        })?
        .collect::<crate::storage::sql::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(mut install, (source, state, problem, review, chosen, updated_at))| {
            install.source = source.source()?;
            install.state = InstallState::parse(&state).ok_or_else(|| anyhow!("unknown install state '{state}'"))?;
            install.problem = problem.map(|text| read(&text, "an install's problem")).transpose()?;
            install.review = review.map(|text| read(&text, "an install's review")).transpose()?;
            install.settings = read(&chosen, "an install's settings")?;
            install.updated_at = parse_time(&updated_at);
            Ok(install)
        })
        .collect()
}

fn put_install(conn: &Connection, install: &PluginInstall) -> Result<()> {
    let source = SourceColumns::of(&install.source);
    conn.execute("DELETE FROM plugin_install WHERE id = ?1", [&install.id])?;
    conn.execute(
        &format!(
            "INSERT INTO plugin_install ({INSTALL_COLUMNS}) VALUES \
             (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)"
        ),
        params![
            install.id,
            install.plugin_id,
            install.is_update as i64,
            source.kind,
            source.source,
            source.reference,
            source.subfolder,
            source.secret,
            install.fingerprint,
            install.commit,
            install.state.as_str(),
            install.problem.as_ref().map(json).transpose()?,
            install.review.as_ref().map(json).transpose()?,
            json(&install.settings)?,
            install.limits.daily_cost,
            install.limits.daily_calls.map(i64::from),
            install.for_install,
            install.started_by,
            install.approved_by,
            install.node,
            crate::time::stored_now(),
        ],
    )?;
    Ok(())
}

#[async_trait::async_trait]
impl PluginStorage for SqlStorage {
    async fn list_plugins(&self) -> Result<Vec<Plugin>> {
        load(&self.conn.lock()?, None)
    }

    async fn get_plugin(&self, id: &str) -> Result<Option<Plugin>> {
        Ok(load(&self.conn.lock()?, Some(id))?.pop())
    }

    async fn save_plugin(&self, plugin: &Plugin, event: &InstallEventDraft) -> Result<()> {
        let source = SourceColumns::of(&plugin.source);
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        let previous = plugin.previous.as_ref().map(|version| version.fingerprint.clone());
        tx.execute(
            "INSERT INTO plugin (id, source_kind, source, reference, subfolder, secret, current, previous, enabled, \
             daily_cost, daily_calls, installed_by, installed_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13) \
             ON CONFLICT (id) DO UPDATE SET source_kind = excluded.source_kind, source = excluded.source, \
             reference = excluded.reference, subfolder = excluded.subfolder, secret = excluded.secret, \
             current = excluded.current, previous = excluded.previous, enabled = excluded.enabled, \
             daily_cost = excluded.daily_cost, daily_calls = excluded.daily_calls",
            params![
                plugin.id,
                source.kind,
                source.source,
                source.reference,
                source.subfolder,
                source.secret,
                plugin.current.fingerprint,
                previous,
                plugin.enabled as i64,
                plugin.limits.daily_cost,
                plugin.limits.daily_calls.map(i64::from),
                plugin.installed_by,
                crate::time::stored(plugin.installed_at),
            ],
        )?;
        tx.execute("DELETE FROM plugin_version WHERE plugin_id = ?1", [&plugin.id])?;
        let mut kept = vec![&plugin.current];
        kept.extend(plugin.previous.as_ref().filter(|previous| previous.fingerprint != plugin.current.fingerprint));
        for version in kept {
            tx.execute(
                "INSERT INTO plugin_version (plugin_id, fingerprint, commit_id, manifest, approved_by, approved_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    plugin.id,
                    version.fingerprint,
                    version.commit,
                    json(&version.manifest)?,
                    version.approved_by,
                    crate::time::stored(version.approved_at),
                ],
            )?;
        }
        save_settings(&tx, &plugin.id, &plugin.settings)?;
        record_install(&tx, InstallSubject::Plugin, &plugin.id, &plugin.current.manifest.name, event)?;
        tx.commit()?;
        Ok(())
    }

    async fn change_plugin(&self, id: &str, change: &PluginChange, event: &InstallEventDraft) -> Result<bool> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        let Some(plugin) = load(&tx, Some(id))?.pop() else { return Ok(false) };
        if let Some(enabled) = change.enabled {
            tx.execute("UPDATE plugin SET enabled = ?2 WHERE id = ?1", params![id, enabled as i64])?;
        }
        if let Some(limits) = change.limits {
            tx.execute(
                "UPDATE plugin SET daily_cost = ?2, daily_calls = ?3 WHERE id = ?1",
                params![id, limits.daily_cost, limits.daily_calls.map(i64::from)],
            )?;
        }
        if let Some(settings) = &change.settings {
            save_settings(&tx, id, settings)?;
        }
        if change.restart {
            tx.execute("UPDATE plugin SET restarted_at = ?2 WHERE id = ?1", params![id, crate::time::stored_now()])?;
        }
        if change.lift_policy {
            lift_policy(&tx, id)?;
        }
        if change.go_back {
            let Some(previous) = &plugin.previous else { return Ok(false) };
            tx.execute(
                "UPDATE plugin SET current = ?2, previous = ?3 WHERE id = ?1",
                params![id, previous.fingerprint, plugin.current.fingerprint],
            )?;
        }
        record_install(&tx, InstallSubject::Plugin, id, &plugin.current.manifest.name, event)?;
        tx.commit()?;
        Ok(true)
    }

    async fn delete_plugin(&self, id: &str, event: &InstallEventDraft) -> Result<bool> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        let Some(plugin) = load(&tx, Some(id))?.pop() else { return Ok(false) };
        lift_policy(&tx, id)?;
        for table in ["plugin_version", "plugin_setting", "plugin_node", "plugin_hook_order", "plugin_event"] {
            tx.execute(&format!("DELETE FROM {table} WHERE plugin_id = ?1"), [id])?;
        }
        tx.execute("DELETE FROM plugin WHERE id = ?1", [id])?;
        record_install(&tx, InstallSubject::Plugin, id, &plugin.current.manifest.name, event)?;
        tx.commit()?;
        Ok(true)
    }

    async fn save_install(&self, install: &PluginInstall) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        put_install(&tx, install)?;
        tx.commit()?;
        Ok(())
    }

    async fn get_install(&self, id: &str) -> Result<Option<PluginInstall>> {
        Ok(installs(&self.conn.lock()?, Some(id))?.pop())
    }

    async fn list_installs(&self) -> Result<Vec<PluginInstall>> {
        installs(&self.conn.lock()?, None)
    }

    async fn move_install(&self, install: &PluginInstall, from: InstallState) -> Result<bool> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        let state = tx
            .query_row("SELECT state FROM plugin_install WHERE id = ?1", [&install.id], |row| row.get::<_, String>(0))
            .optional()?;
        if state.as_deref() != Some(from.as_str()) {
            return Ok(false);
        }
        put_install(&tx, install)?;
        tx.commit()?;
        Ok(true)
    }

    async fn claim_install(&self, id: &str, state: InstallState, node: &str) -> Result<bool> {
        let taken = self.conn.lock()?.execute(
            "UPDATE plugin_install SET node = ?3 WHERE id = ?1 AND state = ?2 AND node IS NULL",
            params![id, state.as_str(), node],
        )?;
        Ok(taken == 1)
    }

    async fn delete_install(&self, id: &str) -> Result<()> {
        self.conn.lock()?.execute("DELETE FROM plugin_install WHERE id = ?1", [id])?;
        Ok(())
    }

    async fn report_plugin(&self, node: &str, plugin: &str, fingerprint: &str, health: &PluginHealth) -> Result<()> {
        self.conn.lock()?.execute(
            "INSERT INTO plugin_node (node, plugin_id, fingerprint, health, at) VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT (node, plugin_id) DO UPDATE SET fingerprint = excluded.fingerprint, \
             health = excluded.health, at = excluded.at",
            params![node, plugin, fingerprint, json(health)?, crate::time::stored_now()],
        )?;
        Ok(())
    }

    async fn forget_plugins(&self, node: &str, keep: &[String]) -> Result<()> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT plugin_id FROM plugin_node WHERE node = ?1")?;
        let known =
            stmt.query_map([node], |row| row.get(0))?.collect::<crate::storage::sql::Result<Vec<String>>>()?;
        drop(stmt);
        for plugin in known.iter().filter(|plugin| !keep.contains(plugin)) {
            conn.execute("DELETE FROM plugin_node WHERE node = ?1 AND plugin_id = ?2", params![node, plugin])?;
        }
        Ok(())
    }

    async fn plugin_nodes(&self) -> Result<BTreeMap<String, Vec<PluginNode>>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT plugin_id, node, fingerprint, health, at FROM plugin_node ORDER BY node")?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })?
            .collect::<crate::storage::sql::Result<Vec<_>>>()?;
        let mut out: BTreeMap<String, Vec<PluginNode>> = BTreeMap::new();
        for (plugin, node, fingerprint, health, at) in rows {
            let node =
                PluginNode { node, fingerprint, health: read(&health, "a plugin's state")?, at: parse_time(&at) };
            out.entry(plugin).or_default().push(node);
        }
        Ok(out)
    }

    async fn hook_order(&self) -> Result<Vec<HookPlace>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare(
            "SELECT point, guard, position, plugin_id, hook FROM plugin_hook_order ORDER BY point, guard, position",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })?
            .collect::<crate::storage::sql::Result<Vec<_>>>()?;
        let place = |(point, guard, position, plugin, hook): (String, i64, i64, String, String)| {
            let point = Point::parse(&point).with_context(|| format!("no place for a hook is called {point}"))?;
            Ok(HookPlace { point, guard: guard != 0, position: position as u32, plugin, hook })
        };
        rows.into_iter().map(place).collect()
    }

    async fn set_hook_order(&self, places: &[HookPlace], event: &InstallEventDraft) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        tx.execute("DELETE FROM plugin_hook_order", params![])?;
        for place in places {
            tx.execute(
                "INSERT INTO plugin_hook_order (point, guard, position, plugin_id, hook) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![place.point.as_str(), place.guard as i64, i64::from(place.position), place.plugin, place.hook],
            )?;
        }
        record_install(&tx, InstallSubject::Plugin, "hooks", "Order of hooks", event)?;
        tx.commit()?;
        Ok(())
    }

    async fn add_plugin_event(&self, event: &PluginEvent) -> Result<()> {
        self.conn.lock()?.execute(
            "INSERT INTO plugin_event (at, plugin_id, hook, agent_id, point, tool, outcome, reason, bytes_before, \
             bytes_after, duration_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                crate::time::stored(event.at),
                event.plugin,
                event.hook,
                event.agent,
                event.point.as_str(),
                event.tool,
                event.outcome.as_str(),
                event.reason,
                event.bytes_before.map(|n| n as i64),
                event.bytes_after.map(|n| n as i64),
                event.duration_ms as i64,
            ],
        )?;
        Ok(())
    }

    async fn plugin_events(&self, plugin: &str, before: Option<i64>, limit: u32) -> Result<Vec<PluginEvent>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare(
            "SELECT seq, at, hook, agent_id, point, tool, outcome, reason, bytes_before, bytes_after, duration_ms \
             FROM plugin_event WHERE plugin_id = ?1 AND seq < ?2 ORDER BY seq DESC LIMIT ?3",
        )?;
        let rows = stmt
            .query_map(params![plugin, before.unwrap_or(i64::MAX), i64::from(limit)], |row| {
                let (point, outcome): (String, String) = (row.get(4)?, row.get(6)?);
                let event = PluginEvent {
                    seq: row.get(0)?,
                    at: parse_time(&row.get::<_, String>(1)?),
                    plugin: plugin.to_string(),
                    hook: row.get(2)?,
                    agent: row.get(3)?,
                    point: Point::Message,
                    tool: row.get(5)?,
                    outcome: HookOutcome::Failed,
                    reason: row.get(7)?,
                    bytes_before: row.get::<_, Option<i64>>(8)?.map(|n| n as u64),
                    bytes_after: row.get::<_, Option<i64>>(9)?.map(|n| n as u64),
                    duration_ms: row.get::<_, i64>(10)? as u64,
                };
                Ok((point, outcome, event))
            })?
            .collect::<crate::storage::sql::Result<Vec<_>>>()?;
        // One a newer Vizier wrote, of a kind this one doesn't know, is left out.
        let known = |(point, outcome, event): (String, String, PluginEvent)| {
            Some(PluginEvent { point: Point::parse(&point)?, outcome: HookOutcome::parse(&outcome)?, ..event })
        };
        Ok(rows.into_iter().filter_map(known).collect())
    }

    async fn forget_plugin_events(&self, before: Timestamp) -> Result<()> {
        self.conn.lock()?.execute("DELETE FROM plugin_event WHERE at < ?1", [crate::time::stored(before)])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        encryption::storage_tests::file_backed,
        plugins::manifest::Manifest,
        schema::InstallAction,
        storage::install_integration::InstallIntegrationStorage,
    };

    fn version(fingerprint: &str, number: &str) -> PluginVersion {
        let manifest = Manifest::parse(&format!(
            "manifest: 1\nid: weather\nname: Weather\nversion: {number}\nsummary: Forecasts.\nvizier: '>=0.1'\nrun: {{ command: [weather] }}\ntools: {{}}\n"
        ))
        .unwrap();
        PluginVersion {
            fingerprint: fingerprint.into(),
            commit: Some("c0ffee".into()),
            manifest,
            approved_by: "root".into(),
            approved_at: crate::time::now(),
        }
    }

    fn event(action: InstallAction) -> InstallEventDraft {
        InstallEventDraft::new("root", action)
    }

    fn plugin() -> Plugin {
        Plugin {
            id: "weather".into(),
            source: PluginSource::Git {
                url: "https://example.com/p.git".into(),
                reference: Some("v1".into()),
                subfolder: None,
                secret: Some("GIT".into()),
            },
            current: version("aaa", "1.0.0"),
            previous: None,
            enabled: true,
            limits: PluginLimits { daily_cost: Some(1.5), daily_calls: None },
            settings: BTreeMap::from([("units".to_string(), "metric".into())]),
            installed_by: "root".into(),
            installed_at: crate::time::now(),
            restarted_at: None,
        }
    }

    #[tokio::test]
    async fn a_plugin_reads_back_and_every_change_moves_the_revision() {
        let s = file_backed().storage;
        let first = plugin();
        s.save_plugin(&first, &event(InstallAction::Installed)).await.unwrap();
        let stored = s.get_plugin("weather").await.unwrap().unwrap();
        assert_eq!((stored.source, stored.settings, stored.limits), (first.source.clone(), first.settings.clone(), first.limits));
        assert_eq!(stored.current.manifest, first.current.manifest);
        let before = s.install_revision().await.unwrap();

        let updated = Plugin { current: version("bbb", "1.1.0"), previous: Some(first.current.clone()), ..first };
        s.save_plugin(&updated, &event(InstallAction::Updated)).await.unwrap();
        assert!(s.install_revision().await.unwrap() > before);
        let back = PluginChange { go_back: true, ..Default::default() };
        assert!(s.change_plugin("weather", &back, &event(InstallAction::WentBack)).await.unwrap());
        let stored = s.get_plugin("weather").await.unwrap().unwrap();
        assert_eq!((stored.current.fingerprint.as_str(), stored.previous.unwrap().fingerprint.as_str()), ("aaa", "bbb"));

        let off = PluginChange { enabled: Some(false), settings: Some(BTreeMap::new()), ..Default::default() };
        assert!(s.change_plugin("weather", &off, &event(InstallAction::TurnedOff)).await.unwrap());
        let stored = s.list_plugins().await.unwrap().pop().unwrap();
        assert!(!stored.enabled && stored.settings.is_empty());
        assert!(!s.change_plugin("nope", &off, &event(InstallAction::TurnedOff)).await.unwrap());
        assert!(s.delete_plugin("weather", &event(InstallAction::Removed)).await.unwrap());
        assert!(s.list_plugins().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_install_is_taken_by_one_node_and_moves_only_from_the_state_it_is_in() {
        let s = file_backed().storage;
        let mut install = PluginInstall {
            id: "i1".into(),
            plugin_id: None,
            is_update: false,
            source: PluginSource::Folder { path: "/srv/weather".into() },
            fingerprint: None,
            commit: None,
            state: InstallState::Fetching,
            problem: None,
            review: None,
            settings: BTreeMap::new(),
            limits: PluginLimits::default(),
            for_install: None,
            started_by: "root".into(),
            approved_by: None,
            node: None,
            updated_at: crate::time::now(),
        };
        s.save_install(&install).await.unwrap();
        assert!(s.claim_install("i1", InstallState::Fetching, "one").await.unwrap());
        assert!(!s.claim_install("i1", InstallState::Fetching, "two").await.unwrap());
        install.state = InstallState::Cancelled;
        assert!(s.move_install(&install, InstallState::Fetching).await.unwrap());
        install.state = InstallState::Review;
        assert!(!s.move_install(&install, InstallState::Fetching).await.unwrap(), "it was cancelled meanwhile");
        assert_eq!(s.get_install("i1").await.unwrap().unwrap().state, InstallState::Cancelled);
    }

    #[tokio::test]
    async fn each_node_says_how_its_plugins_do() {
        let s = file_backed().storage;
        s.report_plugin("one", "weather", "aaa", &PluginHealth::Starting).await.unwrap();
        s.report_plugin("one", "weather", "aaa", &PluginHealth::Failed { detail: "gone".into() }).await.unwrap();
        s.report_plugin("two", "weather", "aaa", &PluginHealth::Ready).await.unwrap();
        s.report_plugin("one", "old", "ccc", &PluginHealth::Ready).await.unwrap();
        s.forget_plugins("one", &["weather".into()]).await.unwrap();
        let nodes = s.plugin_nodes().await.unwrap();
        assert_eq!(nodes.keys().collect::<Vec<_>>(), ["weather"]);
        assert_eq!(nodes["weather"][0].health, PluginHealth::Failed { detail: "gone".into() });
        assert!(nodes["weather"][1].health.is_ready());
    }

    #[tokio::test]
    async fn the_order_of_hooks_is_replaced_as_a_whole_and_events_are_read_newest_first() {
        let s = file_backed().storage;
        let place = |position, hook: &str| HookPlace {
            point: Point::BeforeTool,
            guard: true,
            position,
            plugin: "weather".into(),
            hook: hook.into(),
        };
        s.set_hook_order(&[place(0, "a"), place(1, "b")], &event(InstallAction::Edited)).await.unwrap();
        let before = s.install_revision().await.unwrap();
        s.set_hook_order(&[place(0, "b")], &event(InstallAction::Edited)).await.unwrap();
        assert_eq!(s.hook_order().await.unwrap(), [place(0, "b")]);
        assert!(s.install_revision().await.unwrap() > before, "agents have to take their gate anew");

        let happened = |tool: &str, at| PluginEvent {
            seq: 0,
            at,
            plugin: "weather".into(),
            hook: "a".into(),
            agent: "talos".into(),
            point: Point::AfterTool,
            tool: Some(tool.into()),
            outcome: HookOutcome::Changed,
            reason: None,
            bytes_before: Some(100),
            bytes_after: Some(10),
            duration_ms: 3,
        };
        let now = crate::time::now();
        for (tool, days) in [("old", 40), ("one", 2), ("two", 1)] {
            s.add_plugin_event(&happened(tool, now - chrono::Duration::days(days))).await.unwrap();
        }
        s.forget_plugin_events(now - chrono::Duration::days(30)).await.unwrap();
        let events = s.plugin_events("weather", None, 10).await.unwrap();
        let tools: Vec<_> = events.iter().map(|event| event.tool.as_deref().unwrap()).collect();
        assert_eq!(tools, ["two", "one"]);
        assert_eq!((events[0].bytes_before, events[0].outcome, events[0].point), (Some(100), HookOutcome::Changed, Point::AfterTool));
        let earlier = s.plugin_events("weather", Some(events[0].seq), 10).await.unwrap();
        assert_eq!(earlier, events[1..]);
        assert!(s.plugin_events("other", None, 10).await.unwrap().is_empty());
    }
}
