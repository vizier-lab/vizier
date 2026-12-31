//! PostgreSQL schema migrations (spec 045, data-model.md `vizier_schema_migrations`).
//!
//! Every file under `migrations/` is embedded and applied once, in version order, inside one
//! transaction that holds a database-wide advisory lock, so two servers starting against the same
//! database cannot both apply a file. A database already migrated past what this binary knows is
//! refused rather than written with an older schema's assumptions.

use anyhow::Context;

use crate::storage::sql::{Backend, Connection, OptionalExtension, params};

/// One embedded migration file: `NNNN_<name>.sql`.
struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
    /// Moves stored rows after `sql` has run, in the same transaction. The SQLite steps run the
    /// same code.
    convert: Option<fn(&Connection<'_>) -> anyhow::Result<()>>,
}

/// In version order. A new file is appended here; an applied file is never edited.
const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_initial",
        sql: include_str!("migrations/0001_initial.sql"),
        convert: None,
    },
    Migration {
        version: 2,
        name: "0002_client_call_claim",
        sql: include_str!("migrations/0002_client_call_claim.sql"),
        convert: None,
    },
    Migration {
        version: 3,
        name: "0003_notification_source",
        sql: include_str!("migrations/0003_notification_source.sql"),
        convert: None,
    },
    Migration {
        version: 4,
        name: "0004_workspaces",
        sql: include_str!("migrations/0004_workspaces.sql"),
        convert: None,
    },
    Migration {
        version: 5,
        name: "0005_project_lsp",
        sql: include_str!("migrations/0005_project_lsp.sql"),
        convert: None,
    },
    Migration {
        version: 6,
        name: "0006_workspace_shown",
        sql: include_str!("migrations/0006_workspace_shown.sql"),
        convert: None,
    },
    Migration {
        version: 7,
        name: "0007_row_ownership",
        sql: include_str!("migrations/0007_row_ownership.sql"),
        convert: None,
    },
    Migration {
        version: 8,
        name: "0008_detached_scripts",
        sql: include_str!("migrations/0008_detached_scripts.sql"),
        convert: None,
    },
    Migration {
        version: 9,
        name: "0009_subagents",
        sql: include_str!("migrations/0009_subagents.sql"),
        convert: None,
    },
    Migration {
        version: 10,
        name: "0010_custom_tools",
        sql: include_str!("migrations/0010_custom_tools.sql"),
        convert: None,
    },
    Migration {
        version: 11,
        name: "0011_ui_pages",
        sql: include_str!("migrations/0011_ui_pages.sql"),
        convert: None,
    },
    Migration {
        version: 12,
        name: "0012_consultations",
        sql: include_str!("migrations/0012_consultations.sql"),
        convert: None,
    },
    Migration {
        version: 13,
        name: "0013_drop_workspaces",
        sql: include_str!("migrations/0013_drop_workspaces.sql"),
        convert: None,
    },
    Migration {
        version: 14,
        name: "0014_reply_audio",
        sql: include_str!("migrations/0014_reply_audio.sql"),
        convert: None,
    },
    Migration {
        version: 15,
        name: "0015_shared_snapshot",
        sql: include_str!("migrations/0015_shared_snapshot.sql"),
        convert: None,
    },
    Migration {
        version: 16,
        name: "0016_media_usage",
        sql: include_str!("migrations/0016_media_usage.sql"),
        convert: None,
    },
    Migration {
        version: 17,
        name: "0017_catalogue_sources",
        sql: include_str!("migrations/0017_catalogue_sources.sql"),
        convert: None,
    },
    Migration {
        version: 18,
        name: "0018_platform_links",
        sql: include_str!("migrations/0018_platform_links.sql"),
        convert: None,
    },
    Migration {
        version: 19,
        name: "0019_memory_content",
        sql: include_str!("migrations/0019_memory_content.sql"),
        convert: None,
    },
    Migration {
        version: 20,
        name: "0020_triggers",
        sql: include_str!("migrations/0020_triggers.sql"),
        convert: None,
    },
    Migration {
        version: 21,
        name: "0021_whatsapp_store",
        sql: include_str!("migrations/0021_whatsapp_store.sql"),
        convert: None,
    },
    Migration {
        version: 22,
        name: "0022_rail_arrangement",
        sql: include_str!("migrations/0022_rail_arrangement.sql"),
        convert: None,
    },
    Migration {
        version: 23,
        name: "0023_agent_change",
        sql: include_str!("migrations/0023_agent_change.sql"),
        convert: None,
    },
    Migration {
        version: 24,
        name: "0024_install_integrations",
        sql: include_str!("migrations/0024_install_integrations.sql"),
        convert: None,
    },
    Migration {
        version: 25,
        name: "0025_learning_journal",
        sql: include_str!("migrations/0025_learning_journal.sql"),
        convert: None,
    },
    Migration {
        version: 26,
        name: "0026_conversation_pin",
        sql: include_str!("migrations/0026_conversation_pin.sql"),
        convert: None,
    },
    Migration {
        version: 27,
        name: "0027_storage_quarantine",
        sql: include_str!("migrations/0027_storage_quarantine.sql"),
        convert: None,
    },
    Migration {
        version: 28,
        name: "0028_history_text",
        sql: include_str!("migrations/0028_history_text.sql"),
        convert: None,
    },
    Migration {
        version: 29,
        name: "0029_session_detail",
        sql: include_str!("migrations/0029_session_detail.sql"),
        convert: Some(crate::storage::migrations::session_detail::convert),
    },
    Migration {
        version: 30,
        name: "0030_task",
        sql: include_str!("migrations/0030_task.sql"),
        convert: Some(crate::storage::migrations::task::convert),
    },
    Migration {
        version: 31,
        name: "0031_agent_trigger",
        sql: include_str!("migrations/0031_agent_trigger.sql"),
        convert: Some(crate::storage::migrations::agent_trigger::convert),
    },
    Migration {
        version: 32,
        name: "0032_agent_config",
        sql: include_str!("migrations/0032_agent_config.sql"),
        convert: Some(crate::storage::migrations::agent_config::convert),
    },
    Migration {
        version: 33,
        name: "0033_subagent_run_choice",
        sql: include_str!("migrations/0033_subagent_run_choice.sql"),
        convert: None,
    },
    Migration {
        version: 34,
        name: "0034_global_secret",
        sql: include_str!("migrations/0034_global_secret.sql"),
        convert: None,
    },
    Migration {
        version: 35,
        name: "0035_subagent_files",
        sql: include_str!("migrations/0035_subagent_files.sql"),
        convert: None,
    },
    Migration {
        version: 36,
        name: "0036_upload_access",
        sql: include_str!("migrations/0036_upload_access.sql"),
        convert: None,
    },
    Migration {
        version: 37,
        name: "0037_model_collections",
        sql: include_str!("migrations/0037_model_collections.sql"),
        convert: None,
    },
    Migration {
        version: 38,
        name: "0038_connection_policy",
        sql: include_str!("migrations/0038_connection_policy.sql"),
        convert: None,
    },
    Migration {
        version: 39,
        name: "0039_plugin",
        sql: include_str!("migrations/0039_plugin.sql"),
        convert: None,
    },
];

/// The newest migration this binary carries, e.g. `0023_agent_change`: the schema a node of this
/// build expects to find once migrations have run.
pub fn newest_known() -> &'static str {
    MIGRATIONS.last().map_or("", |m| m.name)
}

/// The newest migration applied to the database `conn` sees, `None` before the first one.
pub fn newest_applied(conn: &Connection<'_>) -> anyhow::Result<Option<String>> {
    anyhow::ensure!(
        conn.backend() == Backend::Postgres,
        "storage: PostgreSQL migrations run on a PostgreSQL connection only"
    );
    let has_table: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_name = 'vizier_schema_migrations'",
            [],
            |row| row.get(0),
        )
        .context("storage: cannot read the schema version")?;
    if has_table == 0 {
        return Ok(None);
    }
    conn.query_row(
        "SELECT name FROM vizier_schema_migrations ORDER BY version DESC LIMIT 1",
        [],
        |row| row.get(0),
    )
    .optional()
    .context("storage: cannot read the schema version")
}

/// Bring the schema `conn` sees (its `search_path`) up to the newest embedded migration.
///
/// The `vector` extension is an operator prerequisite (creating it needs more privilege than the
/// application should hold), so it is only checked for here.
pub fn migrate(conn: &Connection<'_>) -> anyhow::Result<()> {
    migrate_through(conn, i64::MAX)
}

/// [`migrate`] stopped after version `last`, so a test can write rows the way that layout held
/// them and convert the rest.
pub(crate) fn migrate_through(conn: &Connection<'_>, last: i64) -> anyhow::Result<()> {
    anyhow::ensure!(
        conn.backend() == Backend::Postgres,
        "storage: PostgreSQL migrations run on a PostgreSQL connection only"
    );

    let has_vector = conn
        .query_row(
            "SELECT 1 FROM pg_extension WHERE extname = 'vector'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .context("storage: cannot read PostgreSQL extensions")?
        .is_some();
    anyhow::ensure!(
        has_vector,
        "storage: PostgreSQL is missing the \"vector\" extension (CREATE EXTENSION vector)"
    );

    let tx = conn.transaction()?;
    tx.execute_batch("SELECT pg_advisory_xact_lock(hashtext('vizier_schema'))")
        .context("storage: cannot take the schema migration lock")?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS vizier_schema_migrations (
            version    BIGINT PRIMARY KEY,
            name       TEXT   NOT NULL,
            applied_at BIGINT NOT NULL
        )",
    )
    .context("storage: cannot create vizier_schema_migrations")?;

    let applied: Vec<i64> = tx
        .prepare("SELECT version FROM vizier_schema_migrations ORDER BY version")?
        .query_map([], |row| row.get(0))?
        .collect::<crate::storage::sql::Result<_>>()?;
    let known = MIGRATIONS.last().map_or(0, |m| m.version);
    if let Some(&newest) = applied.last()
        && newest > known
    {
        anyhow::bail!(
            "storage: database schema version {newest} is newer than this binary ({known})"
        );
    }

    for migration in MIGRATIONS.iter().filter(|m| m.version <= last) {
        if applied.contains(&migration.version) {
            continue;
        }
        tx.execute_batch(migration.sql)
            .with_context(|| format!("storage: migration {} failed", migration.name))?;
        if let Some(convert) = migration.convert {
            convert(&tx).with_context(|| format!("storage: migration {} failed", migration.name))?;
        }
        tx.execute(
            "INSERT INTO vizier_schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
            params![
                migration.version,
                migration.name,
                crate::time::now().timestamp_millis()
            ],
        )?;
        tracing::info!(
            version = migration.version,
            name = migration.name,
            "applied PostgreSQL migration"
        );
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file saved with a UTF-8 BOM starts with U+FEFF, which PostgreSQL takes as part of the
    /// first token and refuses (`syntax error at or near "\u{feff}"`). It needs no database to
    /// catch, and it is invisible in an editor, so it is checked here for every embedded file.
    #[test]
    fn no_migration_carries_a_byte_order_mark() {
        for migration in MIGRATIONS {
            assert!(
                !migration.sql.contains('\u{feff}'),
                "{} carries a UTF-8 BOM: save it as plain UTF-8",
                migration.name
            );
        }
    }

    #[test]
    fn the_newest_known_migration_is_the_last_file() {
        assert_eq!(newest_known(), MIGRATIONS.last().unwrap().name);
        let Some(store) = crate::tests_support::postgres_store() else {
            return;
        };
        let conn = store.lock().unwrap();
        migrate(&conn).unwrap();
        assert_eq!(newest_applied(&conn).unwrap().as_deref(), Some(newest_known()));
    }

    #[test]
    fn migrating_twice_is_a_no_op_and_a_newer_schema_is_refused() {
        let Some(store) = crate::tests_support::postgres_store() else {
            return;
        };
        let conn = store.lock().unwrap();
        migrate(&conn).unwrap();
        let applied: i64 = conn
            .query_row("SELECT COUNT(*) FROM vizier_schema_migrations", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(applied, MIGRATIONS.len() as i64);

        conn.execute(
            "INSERT INTO vizier_schema_migrations (version, name, applied_at) VALUES (999, 'future', 0)",
            [],
        )
        .unwrap();
        let err = migrate(&conn).unwrap_err().to_string();
        assert_eq!(
            err,
            format!(
                "storage: database schema version 999 is newer than this binary ({})",
                MIGRATIONS.len()
            )
        );
    }
}
