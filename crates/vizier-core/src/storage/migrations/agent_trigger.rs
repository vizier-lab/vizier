//! `agent_trigger` becomes columns. `settings` stays as it is, sealed. The reader of the old
//! layout is tracked in #82.

use anyhow::Result;

use super::{quarantine::quarantine, replace_table};
use crate::{
    schema::Trigger,
    storage::sql::{Backend, Connection},
};

/// PostgreSQL creates the same table in `0031_agent_trigger.sql`.
const SQLITE: &str = "
    CREATE TABLE agent_trigger_new (
        id                TEXT PRIMARY KEY,
        agent_id          TEXT NOT NULL,
        slug              TEXT NOT NULL,
        kind              TEXT NOT NULL,
        title             TEXT NOT NULL,
        instruction       TEXT NOT NULL,
        settings          TEXT NOT NULL,
        requester_kind    TEXT NOT NULL CHECK (requester_kind IN ('user', 'agent')),
        requester_id      TEXT NOT NULL,
        delivers_to       TEXT,
        is_active         INTEGER NOT NULL,
        awaiting_approval INTEGER NOT NULL,
        needs_attention   TEXT,
        secret_held       INTEGER NOT NULL,
        overlap           TEXT NOT NULL,
        hourly_limit      INTEGER,
        cooldown_secs     INTEGER NOT NULL,
        triage            TEXT,
        summary_hours     INTEGER,
        last_summary_at   TEXT,
        last_fired_at     TEXT,
        created_at        TEXT NOT NULL
    );
";

pub(crate) fn up(conn: &Connection<'_>) -> Result<()> {
    if conn.backend() == Backend::Sqlite {
        conn.execute_batch(SQLITE)?;
    }
    convert(conn)
}

pub(crate) fn convert(conn: &Connection<'_>) -> Result<()> {
    for row in conn.query_all("SELECT id, settings, data FROM agent_trigger", ())? {
        let (id, settings, data): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        match serde_json::from_str::<Trigger>(&data) {
            Ok(mut trigger) => {
                trigger.id = id;
                crate::storage::sqlite::trigger::insert_row(conn, "agent_trigger_new", &trigger, &settings)?;
            }
            Err(e) => quarantine(conn, "agent_trigger", &id, &data, &e.to_string())?,
        }
    }
    replace_table(conn, "agent_trigger")?;
    conn.execute_batch(
        "CREATE UNIQUE INDEX idx_agent_trigger_slug ON agent_trigger(agent_id, slug);
         CREATE INDEX idx_agent_trigger_kind ON agent_trigger(kind, is_active);",
    )?;
    Ok(())
}
