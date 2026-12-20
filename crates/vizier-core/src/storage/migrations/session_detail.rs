//! `session_detail` becomes columns: the title is searched and the thinking flag filtered on.
//! The reader of the old layout is tracked in #82.

use anyhow::Result;

use super::{quarantine::quarantine, replace_table};
use crate::{
    schema::VizierSessionDetail,
    storage::sql::{Backend, Connection},
};

/// PostgreSQL creates the same table in `0029_session_detail.sql`.
const SQLITE: &str = "
    CREATE TABLE session_detail_new (
        id           TEXT PRIMARY KEY,
        agent_id     TEXT NOT NULL,
        channel      TEXT NOT NULL,
        channel_json TEXT NOT NULL,
        topic        TEXT,
        title        TEXT NOT NULL,
        is_thinking  INTEGER NOT NULL DEFAULT 0
    );
";

pub(crate) fn up(conn: &Connection<'_>) -> Result<()> {
    if conn.backend() == Backend::Sqlite {
        conn.execute_batch(SQLITE)?;
    }
    convert(conn)
}

/// Move the rows into `session_detail_new`, then put it in the old table's place.
pub(crate) fn convert(conn: &Connection<'_>) -> Result<()> {
    for row in conn.query_all("SELECT id, data FROM session_detail", ())? {
        let (id, data): (String, String) = (row.get(0)?, row.get(1)?);
        match serde_json::from_str::<VizierSessionDetail>(&data) {
            Ok(detail) => crate::storage::sqlite::session::write_row(conn, "session_detail_new", &id, &detail)?,
            Err(e) => quarantine(conn, "session_detail", &id, &data, &e.to_string())?,
        }
    }
    replace_table(conn, "session_detail")?;
    conn.execute_batch("CREATE INDEX idx_sd_agent ON session_detail(agent_id)")?;
    Ok(())
}
