//! `AppStorage` and `RailOrderStorage` over the shared SQL connection
//! (`specs/071-agent-apps/data-model.md`). Apps run only on SQLite (research D3).

use anyhow::Result;
use serde_json::Value;

use crate::{
    schema::APP_CHANNEL_PREFIX,
    storage::{
        app::{
            AppApproval, AppDetails, AppLockOutcome, AppRecord, AppRunState, AppScheduleKind,
            AppScheduleRecord, AppScheduleRun, AppStorage, AppVersionOutcome, AppVersionRecord,
            NewAppVersion, RemovedApp,
        },
        rail::{RailEntry, RailOrderStorage},
        sql::{self, Connection, Row, params},
        sqlite::SqlStorage,
    },
};

/// The app tables. New tables only, so no migration is needed.
pub fn init_app_schema(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS app (
            id              TEXT PRIMARY KEY,
            owner_user_id   TEXT NOT NULL,
            name            TEXT NOT NULL,
            icon            TEXT,
            description     TEXT NOT NULL DEFAULT '',
            current_version INTEGER NOT NULL DEFAULT 0,
            latest_version  INTEGER NOT NULL DEFAULT 0,
            driver_agent_id TEXT,
            last_topic      TEXT NOT NULL,
            badge           INTEGER,
            locked          INTEGER NOT NULL DEFAULT 0,
            locked_at       INTEGER,
            db_bytes        INTEGER NOT NULL DEFAULT 0,
            files_bytes     INTEGER NOT NULL DEFAULT 0,
            created_at      INTEGER NOT NULL,
            updated_at      INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_app_owner ON app(owner_user_id);
        CREATE INDEX IF NOT EXISTS idx_app_driver ON app(driver_agent_id);

        CREATE TABLE IF NOT EXISTS app_version (
            app_id       TEXT    NOT NULL REFERENCES app(id) ON DELETE CASCADE,
            version      INTEGER NOT NULL,
            page_sha256  TEXT    NOT NULL,
            page_size    INTEGER NOT NULL,
            manifest     TEXT    NOT NULL,
            base_version INTEGER,
            origin       TEXT    NOT NULL,
            verification TEXT    NOT NULL,
            history_uid  TEXT,
            created_at   INTEGER NOT NULL,
            PRIMARY KEY (app_id, version)
        );

        CREATE TABLE IF NOT EXISTS app_approval (
            app_id          TEXT    NOT NULL REFERENCES app(id) ON DELETE CASCADE,
            driver_agent_id TEXT    NOT NULL,
            function        TEXT    NOT NULL,
            sensitive       INTEGER NOT NULL,
            granted_at      INTEGER NOT NULL,
            PRIMARY KEY (app_id, driver_agent_id, function)
        );

        CREATE TABLE IF NOT EXISTS app_schedule (
            app_id      TEXT    NOT NULL REFERENCES app(id) ON DELETE CASCADE,
            name        TEXT    NOT NULL,
            cron        TEXT    NOT NULL,
            kind        TEXT    NOT NULL,
            target      TEXT    NOT NULL,
            topic       TEXT,
            episode     TEXT,
            last_run_at INTEGER,
            created_at  INTEGER NOT NULL,
            PRIMARY KEY (app_id, name)
        );

        CREATE TABLE IF NOT EXISTS app_schedule_run (
            id              TEXT    PRIMARY KEY,
            app_id          TEXT    NOT NULL REFERENCES app(id) ON DELETE CASCADE,
            schedule        TEXT    NOT NULL,
            driver_agent_id TEXT,
            started_at      INTEGER NOT NULL,
            finished_at     INTEGER,
            state           TEXT    NOT NULL,
            reason          TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_app_run
            ON app_schedule_run(app_id, schedule, started_at);

        -- What is left of a removed app: the name its conversations are listed under.
        CREATE TABLE IF NOT EXISTS app_removed (
            app_id        TEXT    PRIMARY KEY,
            owner_user_id TEXT    NOT NULL,
            name          TEXT    NOT NULL,
            removed_at    INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS rail_order (
            user_id    TEXT    PRIMARY KEY,
            items      TEXT    NOT NULL,
            updated_at INTEGER NOT NULL
        );
        ",
    )?;
    Ok(())
}

const APP_COLUMNS: &str = "id, owner_user_id, name, icon, description, current_version, \
     latest_version, driver_agent_id, last_topic, badge, locked, locked_at, db_bytes, \
     files_bytes, created_at, updated_at";

const VERSION_COLUMNS: &str = "app_id, version, page_sha256, page_size, manifest, base_version, \
     origin, verification, history_uid, created_at";

const SCHEDULE_COLUMNS: &str =
    "app_id, name, cron, kind, target, topic, episode, last_run_at, created_at";

const RUN_COLUMNS: &str =
    "id, app_id, schedule, driver_agent_id, started_at, finished_at, state, reason";

fn now_ms() -> i64 {
    crate::time::now().timestamp_millis()
}

fn unsigned(value: i64) -> u64 {
    value.max(0) as u64
}

fn version_number(value: i64) -> u32 {
    value.clamp(0, u32::MAX as i64) as u32
}

fn app_from_row(row: &Row) -> sql::Result<AppRecord> {
    Ok(AppRecord {
        id: row.get(0)?,
        owner_user_id: row.get(1)?,
        name: row.get(2)?,
        icon: row.get(3)?,
        description: row.get(4)?,
        current_version: version_number(row.get(5)?),
        latest_version: version_number(row.get(6)?),
        driver_agent_id: row.get(7)?,
        last_topic: row.get(8)?,
        badge: row.get(9)?,
        locked: row.get::<_, i64>(10)? != 0,
        locked_at: row.get(11)?,
        db_bytes: unsigned(row.get(12)?),
        files_bytes: unsigned(row.get(13)?),
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
    })
}

fn app_version_from_row(row: &Row) -> sql::Result<AppVersionRecord> {
    let verification: String = row.get(7)?;
    let base: Option<i64> = row.get(5)?;
    Ok(AppVersionRecord {
        app_id: row.get(0)?,
        version: version_number(row.get(1)?),
        page_sha256: row.get(2)?,
        page_size: unsigned(row.get(3)?),
        manifest: row.get(4)?,
        base_version: base.map(version_number),
        origin: row.get(6)?,
        verification: serde_json::from_str(&verification)
            .unwrap_or_else(|_| crate::storage::ui_page::pending_verification()),
        history_uid: row.get(8)?,
        created_at: row.get(9)?,
    })
}

/// A schedule row whose kind this build does not know reads as absent.
fn schedule_from_row(row: &Row) -> sql::Result<Option<AppScheduleRecord>> {
    let kind: String = row.get(3)?;
    let Some(kind) = AppScheduleKind::parse(&kind) else {
        return Ok(None);
    };
    Ok(Some(AppScheduleRecord {
        app_id: row.get(0)?,
        name: row.get(1)?,
        cron: row.get(2)?,
        kind,
        target: row.get(4)?,
        topic: row.get(5)?,
        episode: row.get(6)?,
        last_run_at: row.get(7)?,
        created_at: row.get(8)?,
    }))
}

fn run_from_row(row: &Row) -> sql::Result<AppScheduleRun> {
    let state: String = row.get(6)?;
    Ok(AppScheduleRun {
        id: row.get(0)?,
        app_id: row.get(1)?,
        schedule: row.get(2)?,
        driver_agent_id: row.get(3)?,
        started_at: row.get(4)?,
        finished_at: row.get(5)?,
        state: AppRunState::parse(&state).unwrap_or(AppRunState::Failed),
        reason: row.get(7)?,
    })
}

fn find_app(conn: &Connection, app_id: &str) -> Result<Option<AppRecord>> {
    let rows = conn.query_all(
        &format!("SELECT {APP_COLUMNS} FROM app WHERE id = ?1"),
        params![app_id],
    )?;
    Ok(rows.first().map(app_from_row).transpose()?)
}

fn apps_where(conn: &Connection, filter: &str, values: &[&dyn sql::ToSql]) -> Result<Vec<AppRecord>> {
    let rows = conn.query_all(
        &format!("SELECT {APP_COLUMNS} FROM app WHERE {filter} ORDER BY created_at, id"),
        values,
    )?;
    Ok(rows.iter().map(app_from_row).collect::<sql::Result<_>>()?)
}

fn read_rail(conn: &Connection, user_id: &str) -> Result<Option<Vec<RailEntry>>> {
    let rows = conn.query_all(
        "SELECT items FROM rail_order WHERE user_id = ?1",
        params![user_id],
    )?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let items: String = row.get(0)?;
    Ok(Some(serde_json::from_str(&items).unwrap_or_default()))
}

fn write_rail(conn: &Connection, user_id: &str, items: &[RailEntry]) -> Result<()> {
    conn.execute(
        "INSERT INTO rail_order (user_id, items, updated_at) VALUES (?1, ?2, ?3) \
         ON CONFLICT(user_id) DO UPDATE SET items = excluded.items, updated_at = excluded.updated_at",
        params![user_id, serde_json::to_string(items)?, now_ms()],
    )?;
    Ok(())
}

#[async_trait::async_trait]
impl AppStorage for SqlStorage {
    async fn create_app(&self, app: &AppRecord) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            &format!(
                "INSERT INTO app ({APP_COLUMNS}) VALUES \
                 (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)"
            ),
            params![
                app.id,
                app.owner_user_id,
                app.name,
                app.icon,
                app.description,
                app.current_version as i64,
                app.latest_version as i64,
                app.driver_agent_id,
                app.last_topic,
                app.badge,
                app.locked as i64,
                app.locked_at,
                app.db_bytes as i64,
                app.files_bytes as i64,
                app.created_at,
                app.updated_at,
            ],
        )?;
        Ok(())
    }

    async fn get_app(&self, app_id: &str) -> Result<Option<AppRecord>> {
        let conn = self.conn.lock()?;
        find_app(&conn, app_id)
    }

    async fn list_apps_for_owner(&self, owner_user_id: &str) -> Result<Vec<AppRecord>> {
        let conn = self.conn.lock()?;
        apps_where(&conn, "owner_user_id = ?1", params![owner_user_id])
    }

    async fn list_apps_for_driver(&self, agent_id: &str) -> Result<Vec<AppRecord>> {
        let conn = self.conn.lock()?;
        apps_where(&conn, "driver_agent_id = ?1", params![agent_id])
    }

    async fn list_draft_apps_before(&self, before_ms: i64) -> Result<Vec<AppRecord>> {
        let conn = self.conn.lock()?;
        apps_where(
            &conn,
            "current_version = 0 AND created_at < ?1",
            params![before_ms],
        )
    }

    async fn app_has_requests(&self, app_id: &str) -> Result<bool> {
        let conn = self.conn.lock()?;
        // Every driver's conversations: the channel slug is `app__{user}__{id}`.
        let escaped = app_id.replace('_', "\\_");
        let pattern = format!("app\\_\\_%\\_\\_{escaped}");
        let history: i64 = conn.query_row(
            "SELECT COUNT(*) FROM session_history \
             WHERE channel LIKE ?1 ESCAPE '\\' AND content_type = 'Request'",
            params![pattern],
            |row| row.get(0),
        )?;
        if history > 0 {
            return Ok(true);
        }
        let queued: i64 = conn.query_row(
            "SELECT COUNT(*) FROM session_turn WHERE channel LIKE ?1 ESCAPE '\\'",
            params![pattern],
            |row| row.get(0),
        )?;
        Ok(queued > 0)
    }

    async fn agents_by_last_chat(&self, username: &str) -> Result<Vec<String>> {
        let conn = self.conn.lock()?;
        let escaped = username
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let rows = conn.query_all(
            "SELECT agent_id FROM session_history \
             WHERE channel LIKE ?1 ESCAPE '\\' OR channel LIKE ?2 ESCAPE '\\' \
             GROUP BY agent_id ORDER BY MAX(timestamp) DESC",
            params![
                format!("http\\_\\_{escaped}\\_\\_%"),
                format!("app\\_\\_{escaped}\\_\\_%")
            ],
        )?;
        Ok(rows
            .iter()
            .map(|row| row.get::<_, String>(0))
            .collect::<sql::Result<_>>()?)
    }

    async fn delete_app(&self, app_id: &str) -> Result<bool> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        let Some(app) = find_app(&tx, app_id)? else {
            return Ok(false);
        };
        for table in ["app_schedule_run", "app_schedule", "app_approval", "app_version"] {
            tx.execute(&format!("DELETE FROM {table} WHERE app_id = ?1"), params![app_id])?;
        }
        tx.execute("DELETE FROM app WHERE id = ?1", params![app_id])?;
        tx.execute(
            "INSERT INTO app_removed (app_id, owner_user_id, name, removed_at) \
             VALUES (?1, ?2, ?3, ?4) ON CONFLICT(app_id) DO UPDATE SET \
             name = excluded.name, removed_at = excluded.removed_at",
            params![app_id, app.owner_user_id, app.name, now_ms()],
        )?;
        // A link into one of its conversations (`/apps/{id}/{topic}`) now opens that
        // conversation in its agent's chat; a link to the app itself leads nowhere.
        let inside = format!("/apps/{app_id}/");
        let length = inside.len() as i64;
        let channel = format!("?channel={APP_CHANNEL_PREFIX}{app_id}");
        tx.execute(
            "UPDATE notification SET href = '/' || agent_id || '/chat/' || substr(href, ?1) || ?2 \
             WHERE substr(href, 1, ?3) = ?4",
            params![length + 1, channel, length, inside],
        )?;
        tx.execute(
            "DELETE FROM notification WHERE href = ?1",
            params![format!("/apps/{app_id}")],
        )?;
        if let Some(mut items) = read_rail(&tx, &app.owner_user_id)? {
            let before = items.len();
            items.retain(|item| !matches!(item, RailEntry::App(id) if id == app_id));
            if items.len() != before {
                write_rail(&tx, &app.owner_user_id, &items)?;
            }
        }
        tx.commit()?;
        Ok(true)
    }

    async fn removed_app(&self, app_id: &str) -> Result<Option<RemovedApp>> {
        let conn = self.conn.lock()?;
        let rows = conn.query_all(
            "SELECT owner_user_id, name FROM app_removed WHERE app_id = ?1",
            params![app_id],
        )?;
        rows.first()
            .map(|row| {
                Ok(RemovedApp {
                    owner_user_id: row.get(0)?,
                    name: row.get(1)?,
                })
            })
            .transpose()
    }

    async fn update_app_details(&self, app_id: &str, details: &AppDetails) -> Result<bool> {
        let conn = self.conn.lock()?;
        let changed = conn.execute(
            "UPDATE app SET name = COALESCE(?1, name), \
             icon = CASE WHEN ?2 IS NULL THEN icon ELSE NULLIF(?2, '') END, \
             description = COALESCE(?3, description), updated_at = ?4 WHERE id = ?5",
            params![details.name, details.icon, details.description, now_ms(), app_id],
        )?;
        Ok(changed > 0)
    }

    async fn set_app_lock(&self, app_id: &str, locked: bool) -> Result<AppLockOutcome> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        let Some(app) = find_app(&tx, app_id)? else {
            return Ok(AppLockOutcome::NotFound);
        };
        if locked && app.is_draft() {
            return Ok(AppLockOutcome::Draft);
        }
        let at = now_ms();
        let locked_at = locked.then_some(app.locked_at.filter(|_| app.locked).unwrap_or(at));
        tx.execute(
            "UPDATE app SET locked = ?1, locked_at = ?2, updated_at = ?3 WHERE id = ?4",
            params![locked as i64, locked_at, at, app_id],
        )?;
        tx.commit()?;
        Ok(AppLockOutcome::Done)
    }

    async fn set_app_driver(&self, app_id: &str, driver: Option<&str>) -> Result<bool> {
        let conn = self.conn.lock()?;
        let changed = conn.execute(
            "UPDATE app SET driver_agent_id = ?1, updated_at = ?2 WHERE id = ?3",
            params![driver, now_ms(), app_id],
        )?;
        Ok(changed > 0)
    }

    async fn set_app_last_topic(&self, app_id: &str, topic: &str) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "UPDATE app SET last_topic = ?1 WHERE id = ?2",
            params![topic, app_id],
        )?;
        Ok(())
    }

    async fn set_app_badge(&self, app_id: &str, badge: Option<i64>) -> Result<bool> {
        let conn = self.conn.lock()?;
        let changed = conn.execute(
            "UPDATE app SET badge = ?1 WHERE id = ?2",
            params![badge, app_id],
        )?;
        Ok(changed > 0)
    }

    async fn set_app_sizes(&self, app_id: &str, db_bytes: u64, files_bytes: u64) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "UPDATE app SET db_bytes = ?1, files_bytes = ?2 WHERE id = ?3",
            params![db_bytes as i64, files_bytes as i64, app_id],
        )?;
        Ok(())
    }

    async fn add_app_version(
        &self,
        app_id: &str,
        expected_current: u32,
        version: &NewAppVersion,
        details: &AppDetails,
        refuse_if_locked: bool,
    ) -> Result<AppVersionOutcome> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        let Some(app) = find_app(&tx, app_id)? else {
            return Ok(AppVersionOutcome::NotFound);
        };
        if refuse_if_locked && app.locked {
            return Ok(AppVersionOutcome::Locked);
        }
        if app.current_version != expected_current {
            return Ok(AppVersionOutcome::Stale {
                current: app.current_version,
                latest: app.latest_version,
            });
        }
        let next = app.latest_version + 1;
        let at = now_ms();
        tx.execute(
            &format!(
                "INSERT INTO app_version ({VERSION_COLUMNS}) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, ?9)"
            ),
            params![
                app_id,
                next as i64,
                version.page_sha256,
                version.page_size as i64,
                version.manifest,
                version.base_version.map(|v| v as i64),
                version.origin,
                crate::storage::ui_page::pending_verification().to_string(),
                at,
            ],
        )?;
        tx.execute(
            "UPDATE app SET current_version = ?1, latest_version = ?1, name = COALESCE(?2, name), \
             icon = COALESCE(?3, icon), description = COALESCE(?4, description), updated_at = ?5 \
             WHERE id = ?6",
            params![next as i64, details.name, details.icon, details.description, at, app_id],
        )?;
        tx.commit()?;
        Ok(AppVersionOutcome::Added(next))
    }

    async fn get_app_version(&self, app_id: &str, version: u32) -> Result<Option<AppVersionRecord>> {
        let conn = self.conn.lock()?;
        let rows = conn.query_all(
            &format!("SELECT {VERSION_COLUMNS} FROM app_version WHERE app_id = ?1 AND version = ?2"),
            params![app_id, version as i64],
        )?;
        Ok(rows.first().map(app_version_from_row).transpose()?)
    }

    async fn list_app_versions(
        &self,
        app_id: &str,
        before: Option<u32>,
        limit: usize,
    ) -> Result<Vec<AppVersionRecord>> {
        let conn = self.conn.lock()?;
        let rows = conn.query_all(
            &format!(
                "SELECT {VERSION_COLUMNS} FROM app_version WHERE app_id = ?1 AND version < ?2 \
                 ORDER BY version DESC LIMIT ?3"
            ),
            params![
                app_id,
                before.map_or(i64::MAX, |v| v as i64),
                limit.min(i64::MAX as usize) as i64
            ],
        )?;
        Ok(rows.iter().map(app_version_from_row).collect::<sql::Result<_>>()?)
    }

    async fn set_app_current_version(&self, app_id: &str, version: u32) -> Result<bool> {
        let conn = self.conn.lock()?;
        let changed = conn.execute(
            "UPDATE app SET current_version = ?1, updated_at = ?2 WHERE id = ?3 AND EXISTS \
             (SELECT 1 FROM app_version WHERE app_id = ?3 AND version = ?1)",
            params![version as i64, now_ms(), app_id],
        )?;
        Ok(changed > 0)
    }

    async fn set_app_verification(&self, app_id: &str, version: u32, verification: &Value) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "UPDATE app_version SET verification = ?1 WHERE app_id = ?2 AND version = ?3",
            params![verification.to_string(), app_id, version as i64],
        )?;
        Ok(())
    }

    async fn set_app_history_uid(&self, app_id: &str, version: u32, uid: &str) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "UPDATE app_version SET history_uid = ?1 WHERE app_id = ?2 AND version = ?3",
            params![uid, app_id, version as i64],
        )?;
        Ok(())
    }

    async fn list_app_approvals(&self, app_id: &str, driver: &str) -> Result<Vec<AppApproval>> {
        let conn = self.conn.lock()?;
        let rows = conn.query_all(
            "SELECT app_id, driver_agent_id, function, sensitive, granted_at FROM app_approval \
             WHERE app_id = ?1 AND driver_agent_id = ?2 ORDER BY function",
            params![app_id, driver],
        )?;
        Ok(rows
            .iter()
            .map(|row| {
                Ok(AppApproval {
                    app_id: row.get(0)?,
                    driver_agent_id: row.get(1)?,
                    function: row.get(2)?,
                    sensitive: row.get::<_, i64>(3)? != 0,
                    granted_at: row.get(4)?,
                })
            })
            .collect::<sql::Result<_>>()?)
    }

    async fn put_app_approval(&self, approval: &AppApproval) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "INSERT INTO app_approval (app_id, driver_agent_id, function, sensitive, granted_at) \
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(app_id, driver_agent_id, function) \
             DO UPDATE SET sensitive = excluded.sensitive, granted_at = excluded.granted_at",
            params![
                approval.app_id,
                approval.driver_agent_id,
                approval.function,
                approval.sensitive as i64,
                approval.granted_at,
            ],
        )?;
        Ok(())
    }

    async fn delete_app_approval(&self, app_id: &str, driver: &str, function: &str) -> Result<bool> {
        let conn = self.conn.lock()?;
        let changed = conn.execute(
            "DELETE FROM app_approval WHERE app_id = ?1 AND driver_agent_id = ?2 AND function = ?3",
            params![app_id, driver, function],
        )?;
        Ok(changed > 0)
    }

    async fn replace_app_schedules(&self, app_id: &str, schedules: &[AppScheduleRecord]) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        let rows = tx.query_all(
            &format!("SELECT {SCHEDULE_COLUMNS} FROM app_schedule WHERE app_id = ?1"),
            params![app_id],
        )?;
        let mut old = std::collections::HashMap::new();
        for row in &rows {
            if let Some(schedule) = schedule_from_row(row)? {
                old.insert(schedule.name.clone(), schedule);
            }
        }
        tx.execute("DELETE FROM app_schedule WHERE app_id = ?1", params![app_id])?;
        for schedule in schedules {
            let kept = old.get(&schedule.name);
            tx.execute(
                &format!(
                    "INSERT INTO app_schedule ({SCHEDULE_COLUMNS}) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"
                ),
                params![
                    app_id,
                    schedule.name,
                    schedule.cron,
                    schedule.kind.as_str(),
                    schedule.target,
                    schedule.topic,
                    kept.and_then(|k| k.episode.clone()),
                    kept.and_then(|k| k.last_run_at),
                    kept.map_or(schedule.created_at, |k| k.created_at),
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    async fn list_app_schedules(&self, app_id: &str) -> Result<Vec<AppScheduleRecord>> {
        let conn = self.conn.lock()?;
        let rows = conn.query_all(
            &format!("SELECT {SCHEDULE_COLUMNS} FROM app_schedule WHERE app_id = ?1 ORDER BY name"),
            params![app_id],
        )?;
        let mut schedules = Vec::with_capacity(rows.len());
        for row in &rows {
            schedules.extend(schedule_from_row(row)?);
        }
        Ok(schedules)
    }

    async fn list_all_app_schedules(&self) -> Result<Vec<AppScheduleRecord>> {
        let conn = self.conn.lock()?;
        let rows = conn.query_all(
            &format!("SELECT {SCHEDULE_COLUMNS} FROM app_schedule ORDER BY app_id, name"),
            (),
        )?;
        let mut schedules = Vec::with_capacity(rows.len());
        for row in &rows {
            schedules.extend(schedule_from_row(row)?);
        }
        Ok(schedules)
    }

    async fn set_app_schedule_state(
        &self,
        app_id: &str,
        name: &str,
        episode: Option<&str>,
        last_run_at: i64,
    ) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "UPDATE app_schedule SET episode = ?1, last_run_at = ?2 WHERE app_id = ?3 AND name = ?4",
            params![episode, last_run_at, app_id, name],
        )?;
        Ok(())
    }

    async fn start_app_run(&self, run: &AppScheduleRun) -> Result<bool> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        let running: i64 = tx.query_row(
            "SELECT COUNT(*) FROM app_schedule_run \
             WHERE app_id = ?1 AND schedule = ?2 AND state = 'running'",
            params![run.app_id, run.schedule],
            |row| row.get(0),
        )?;
        if running > 0 {
            return Ok(false);
        }
        tx.execute(
            &format!("INSERT INTO app_schedule_run ({RUN_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
            params![
                run.id,
                run.app_id,
                run.schedule,
                run.driver_agent_id,
                run.started_at,
                run.finished_at,
                run.state.as_str(),
                run.reason,
            ],
        )?;
        tx.commit()?;
        Ok(true)
    }

    async fn finish_app_run(
        &self,
        run_id: &str,
        state: AppRunState,
        reason: Option<&str>,
        finished_at: i64,
    ) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "UPDATE app_schedule_run SET state = ?1, reason = ?2, finished_at = ?3 \
             WHERE id = ?4 AND state = 'running'",
            params![state.as_str(), reason, finished_at, run_id],
        )?;
        Ok(())
    }

    async fn list_app_runs(&self, app_id: &str, schedule: &str, limit: usize) -> Result<Vec<AppScheduleRun>> {
        let conn = self.conn.lock()?;
        let rows = conn.query_all(
            &format!(
                "SELECT {RUN_COLUMNS} FROM app_schedule_run WHERE app_id = ?1 AND schedule = ?2 \
                 ORDER BY started_at DESC, id DESC LIMIT ?3"
            ),
            params![app_id, schedule, limit.min(i64::MAX as usize) as i64],
        )?;
        Ok(rows.iter().map(run_from_row).collect::<sql::Result<_>>()?)
    }

    async fn interrupt_app_runs(&self, at: i64) -> Result<usize> {
        let conn = self.conn.lock()?;
        Ok(conn.execute(
            "UPDATE app_schedule_run SET state = 'failed', reason = 'interrupted', finished_at = ?1 \
             WHERE state = 'running'",
            params![at],
        )?)
    }
}

#[async_trait::async_trait]
impl RailOrderStorage for SqlStorage {
    async fn get_rail_order(&self, user_id: &str) -> Result<Option<Vec<RailEntry>>> {
        let conn = self.conn.lock()?;
        read_rail(&conn, user_id)
    }

    async fn set_rail_order(&self, user_id: &str, items: &[RailEntry]) -> Result<()> {
        let conn = self.conn.lock()?;
        write_rail(&conn, user_id, items)
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
