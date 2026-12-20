//! `task` becomes columns: schedules are listed by agent and activity and searched by name. The
//! reader of the old layout is tracked in #82.

use anyhow::Result;

use super::{quarantine::quarantine, replace_table};
use crate::{
    schema::Task,
    storage::sql::{Backend, Connection},
};

/// PostgreSQL creates the same table in `0030_task.sql`.
const SQLITE: &str = "
    CREATE TABLE task_new (
        id               TEXT PRIMARY KEY,
        agent_id         TEXT NOT NULL,
        slug             TEXT NOT NULL,
        is_active        INTEGER NOT NULL,
        title            TEXT NOT NULL,
        instruction      TEXT NOT NULL,
        schedule_kind    TEXT NOT NULL CHECK (schedule_kind IN ('cron', 'once')),
        schedule_cron    TEXT,
        schedule_at      TEXT,
        requester_kind   TEXT NOT NULL CHECK (requester_kind IN ('user', 'agent')),
        requester_id     TEXT NOT NULL,
        last_executed_at TEXT,
        created_at       TEXT NOT NULL
    );
";

pub(crate) fn up(conn: &Connection<'_>) -> Result<()> {
    if conn.backend() == Backend::Sqlite {
        conn.execute_batch(SQLITE)?;
    }
    convert(conn)
}

pub(crate) fn convert(conn: &Connection<'_>) -> Result<()> {
    for row in conn.query_all("SELECT id, data FROM task", ())? {
        let (id, data): (String, String) = (row.get(0)?, row.get(1)?);
        match serde_json::from_str::<Task>(&data) {
            Ok(task) => crate::storage::sqlite::task::write_row(conn, "task_new", &id, &task)?,
            Err(e) => quarantine(conn, "task", &id, &data, &e.to_string())?,
        }
    }
    replace_table(conn, "task")?;
    conn.execute_batch(
        "CREATE INDEX idx_task_agent ON task(agent_id);
         CREATE UNIQUE INDEX idx_task_slug ON task(agent_id, slug);",
    )?;
    Ok(())
}
