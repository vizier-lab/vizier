//! `AppStorage` over the shared SQL connection.
//! Apps run only on SQLite.

use anyhow::Result;
use serde_json::Value;

use crate::{
    schema::APP_CHANNEL_PREFIX,
    storage::{
        app::{
            AppDetails, AppLockOutcome, AppRecord, AppRunState, AppScheduleKind,
            AppScheduleRecord, AppScheduleRun, AppStorage, AppVersionOutcome, AppVersionRecord,
            NewAppVersion, RemovedApp, StagedRecord,
        },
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
        -- Who drove an app whose driver was deleted, so the app can say so.
        CREATE TABLE IF NOT EXISTS app_lost_driver (
            app_id   TEXT PRIMARY KEY,
            agent_id TEXT NOT NULL,
            name     TEXT NOT NULL
        );

        -- The one change the driver staged and has not saved.
        CREATE TABLE IF NOT EXISTS app_staged (
            app_id       TEXT    PRIMARY KEY REFERENCES app(id) ON DELETE CASCADE,
            base_version INTEGER NOT NULL,
            page_sha256  TEXT,
            manifest     TEXT    NOT NULL,
            details      TEXT    NOT NULL,
            updated_at   INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS app_removed (
            app_id        TEXT    PRIMARY KEY,
            owner_user_id TEXT    NOT NULL,
            name          TEXT    NOT NULL,
            removed_at    INTEGER NOT NULL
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

/// An agent is being deleted, in the caller's transaction: its apps stay, with no driver, and
/// remember who drove them. Run while its config row is still there.
pub(super) fn release_driver(conn: &Connection, agent_id: &str) -> Result<()> {
    let name = conn
        .query_all("SELECT data FROM agent_config WHERE agent_id = ?1", params![agent_id])?
        .first()
        .and_then(|row| row.get::<_, String>(0).ok())
        .and_then(|data| serde_json::from_str::<Value>(&data).ok())
        .and_then(|data| data["name"].as_str().map(str::to_string))
        .unwrap_or_else(|| agent_id.to_string());
    conn.execute(
        "INSERT INTO app_lost_driver (app_id, agent_id, name) \
         SELECT id, ?1, ?2 FROM app WHERE driver_agent_id = ?1 \
         ON CONFLICT(app_id) DO UPDATE SET agent_id = excluded.agent_id, name = excluded.name",
        params![agent_id, name],
    )?;
    conn.execute(
        "UPDATE app SET driver_agent_id = NULL, updated_at = ?1 WHERE driver_agent_id = ?2",
        params![now_ms(), agent_id],
    )?;
    Ok(())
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
        for table in [
            "app_schedule_run",
            "app_schedule",
            "app_version",
            "app_lost_driver",
            "app_staged",
        ] {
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
        tx.commit()?;
        Ok(true)
    }

    async fn lost_app_driver(&self, app_id: &str) -> Result<Option<(String, String)>> {
        let conn = self.conn.lock()?;
        let rows = conn.query_all(
            "SELECT agent_id, name FROM app_lost_driver WHERE app_id = ?1",
            params![app_id],
        )?;
        rows.first()
            .map(|row| Ok((row.get(0)?, row.get(1)?)))
            .transpose()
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

    async fn switch_app_driver(&self, app_id: &str, driver: Option<&str>, topic: &str) -> Result<bool> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        let Some(app) = find_app(&tx, app_id)? else {
            return Ok(false);
        };
        tx.execute(
            "UPDATE app SET driver_agent_id = ?1, last_topic = ?2, updated_at = ?3 WHERE id = ?4",
            params![driver, topic, now_ms(), app_id],
        )?;
        tx.execute("DELETE FROM app_lost_driver WHERE app_id = ?1", params![app_id])?;
        let channel = format!("?channel={APP_CHANNEL_PREFIX}{app_id}");
        let inside = format!("/apps/{app_id}/");
        let length = inside.len() as i64;
        if let Some(old) = app.driver_agent_id.as_deref() {
            tx.execute(
                "UPDATE notification SET href = '/' || agent_id || '/chat/' || substr(href, ?1) || ?2 \
                 WHERE agent_id = ?3 AND substr(href, 1, ?4) = ?5",
                params![length + 1, channel, old, length, inside],
            )?;
        }
        if let Some(new) = driver {
            let chat = format!("/{new}/chat/");
            let (start, end) = (chat.len() as i64, channel.len() as i64);
            tx.execute(
                "UPDATE notification SET href = ?1 || substr(href, ?2, length(href) - ?3 - ?4) \
                 WHERE agent_id = ?5 AND substr(href, 1, ?3) = ?6 \
                 AND substr(href, length(href) - ?4 + 1) = ?7",
                params![inside, start + 1, start, end, new, chat, channel],
            )?;
        }
        tx.commit()?;
        Ok(true)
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
        expected_latest: u32,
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
        if app.latest_version != expected_latest {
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
        if version.from_staged {
            tx.execute("DELETE FROM app_staged WHERE app_id = ?1", params![app_id])?;
        }
        tx.commit()?;
        Ok(AppVersionOutcome::Added(next))
    }

    async fn get_staged(&self, app_id: &str) -> Result<Option<StagedRecord>> {
        let conn = self.conn.lock()?;
        let rows = conn.query_all(
            "SELECT app_id, base_version, page_sha256, manifest, details, updated_at              FROM app_staged WHERE app_id = ?1",
            params![app_id],
        )?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        Ok(Some(StagedRecord {
            app_id: row.get(0)?,
            base_version: row.get::<_, i64>(1)? as u32,
            page_sha256: row.get(2)?,
            manifest: row.get(3)?,
            details: row.get(4)?,
            updated_at: row.get(5)?,
        }))
    }

    async fn put_staged(&self, record: &StagedRecord) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "INSERT INTO app_staged (app_id, base_version, page_sha256, manifest, details, updated_at)              VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT(app_id) DO UPDATE SET              base_version = excluded.base_version, page_sha256 = excluded.page_sha256,              manifest = excluded.manifest, details = excluded.details, updated_at = excluded.updated_at",
            params![
                record.app_id,
                record.base_version as i64,
                record.page_sha256,
                record.manifest,
                record.details,
                record.updated_at,
            ],
        )?;
        Ok(())
    }

    async fn clear_staged(&self, app_id: &str) -> Result<bool> {
        let conn = self.conn.lock()?;
        Ok(conn.execute("DELETE FROM app_staged WHERE app_id = ?1", params![app_id])? > 0)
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

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
