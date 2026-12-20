//! `agent_config` becomes columns and `settings`, and who an agent is shared with becomes
//! `agent_share`. Encrypted values move as they are: they stay in `settings`. The reader of the
//! old layout is tracked in #82.

use anyhow::Result;

use super::{quarantine::quarantine, replace_table};
use crate::{
    schema::AgentConfig,
    storage::sql::{Backend, Connection},
};

/// PostgreSQL creates the same table in `0032_agent_config.sql`.
const SQLITE: &str = "
    CREATE TABLE agent_config_new (
        agent_id    TEXT PRIMARY KEY,
        name        TEXT NOT NULL,
        description TEXT,
        owner_id    TEXT,
        avatar_url  TEXT,
        provider    TEXT NOT NULL,
        model       TEXT NOT NULL,
        settings    TEXT NOT NULL
    );
";

/// `agent_share`, created once `agent_config` has its final name, which the foreign key refers
/// to. PostgreSQL's text columns take the collation the rest of its schema uses.
fn shares_schema(backend: Backend) -> String {
    let text = match backend {
        Backend::Sqlite => "TEXT",
        Backend::Postgres => "TEXT COLLATE \"C\"",
    };
    format!(
        "CREATE INDEX idx_agent_config_owner ON agent_config(owner_id);
         CREATE TABLE agent_share (
             agent_id   {text} NOT NULL REFERENCES agent_config(agent_id) ON DELETE CASCADE,
             user_id    {text} NOT NULL,
             grant_name {text} NOT NULL,
             position   BIGINT NOT NULL,
             PRIMARY KEY (agent_id, user_id, grant_name)
         );
         CREATE INDEX idx_agent_share_user ON agent_share(user_id);"
    )
}

pub(crate) fn up(conn: &Connection<'_>) -> Result<()> {
    if conn.backend() == Backend::Sqlite {
        conn.execute_batch(SQLITE)?;
    }
    convert(conn)
}

pub(crate) fn convert(conn: &Connection<'_>) -> Result<()> {
    let mut shares = Vec::new();
    for row in conn.query_all("SELECT agent_id, data FROM agent_config", ())? {
        let (agent_id, data): (String, String) = (row.get(0)?, row.get(1)?);
        match serde_json::from_str::<AgentConfig>(&data) {
            Ok(config) => {
                crate::storage::sqlite::agent::insert_row(conn, "agent_config_new", &agent_id, &config)?;
                shares.push((agent_id, config.shared_to));
            }
            Err(e) => quarantine(conn, "agent_config", &agent_id, &data, &e.to_string())?,
        }
    }
    replace_table(conn, "agent_config")?;
    conn.execute_batch(&shares_schema(conn.backend()))?;
    for (agent_id, shared_to) in shares {
        crate::storage::sqlite::agent::insert_shares(conn, &agent_id, &shared_to)?;
    }
    Ok(())
}
