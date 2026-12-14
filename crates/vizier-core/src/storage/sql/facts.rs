//! Small read-only facts about a database that a node checks before it joins a cluster: which
//! schema the database is at, and whether rows of removed features are still in use.

use anyhow::Context;

use super::{Backend, SqlStore};

/// The newest migration applied to the database, e.g. `0023_agent_change`.
///
/// `None` on SQLite, whose schema is created in place rather than by numbered migrations, and on
/// a PostgreSQL database no migration has touched yet.
pub fn applied_schema(store: &SqlStore) -> anyhow::Result<Option<String>> {
    match store.backend() {
        Backend::Sqlite => Ok(None),
        Backend::Postgres => super::postgres::newest_applied(&store.lock()?),
    }
}

/// How many agents still have a live project. Projects are a folder on one machine, so a
/// database carrying them cannot be served by a cluster; the table outlives the feature in
/// databases created before it was removed, and is absent from newer SQLite ones.
pub fn agents_with_projects(store: &SqlStore) -> anyhow::Result<u64> {
    let conn = store.lock()?;
    let exists = match conn.backend() {
        Backend::Sqlite => "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'project'",
        Backend::Postgres => {
            "SELECT COUNT(*) FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_name = 'project'"
        }
    };
    let tables: i64 = conn
        .query_row(exists, [], |row| row.get(0))
        .context("storage: cannot look for the project table")?;
    if tables == 0 {
        return Ok(0);
    }
    let agents: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT agent_id) FROM project WHERE removed_at IS NULL",
            [],
            |row| row.get(0),
        )
        .context("storage: cannot count projects")?;
    Ok(u64::try_from(agents).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_has_no_numbered_schema_and_counts_live_projects_per_agent() {
        let store = SqlStore::sqlite_in_memory().unwrap();
        assert_eq!(applied_schema(&store).unwrap(), None);
        assert_eq!(agents_with_projects(&store).unwrap(), 0, "no table, no projects");

        store
            .lock()
            .unwrap()
            .execute_batch(
                "CREATE TABLE project (id TEXT PRIMARY KEY, agent_id TEXT NOT NULL, removed_at INTEGER);
                 INSERT INTO project VALUES ('p1', 'a', NULL), ('p2', 'a', NULL), ('p3', 'b', 5),
                                            ('p4', 'c', NULL);",
            )
            .unwrap();
        assert_eq!(agents_with_projects(&store).unwrap(), 2);
    }

    #[test]
    fn postgres_reports_its_newest_migration_and_no_projects() {
        let Some(store) = crate::tests_support::postgres_store() else {
            return;
        };
        assert_eq!(
            applied_schema(&store).unwrap().as_deref(),
            Some(super::super::postgres::newest_known())
        );
        assert_eq!(agents_with_projects(&store).unwrap(), 0);
    }
}
