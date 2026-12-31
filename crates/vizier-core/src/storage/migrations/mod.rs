//! Numbered, ordered schema migrations.
//!
//! PostgreSQL applies its own from `storage/sql/postgres` when the database is opened. SQLite
//! keeps its idempotent initialization as version 0 and applies the steps here on top of it,
//! each in one transaction, recorded in `schema_migration`. Both backends convert stored rows
//! through the same Rust functions, so a row reads back the same on either.

pub mod agent_config;
pub mod agent_trigger;
pub mod history_text;
pub mod history_text_fill;
pub mod upload_link_fill;
pub mod quarantine;
pub mod session_detail;
pub mod task;

#[cfg(test)]
mod conversion_tests;
#[cfg(test)]
mod tests;

use anyhow::{Context, Result};

use crate::storage::sql::{Backend, Connection, params};

/// One SQLite step. `run` is called inside the step's transaction.
pub struct Step {
    pub version: i64,
    pub name: &'static str,
    run: fn(&Connection<'_>) -> Result<()>,
}

/// In version order. A new step is appended here; an applied one is never edited.
pub const STEPS: &[Step] = &[
    Step { version: 1, name: "storage_quarantine", run: quarantine::create },
    Step { version: HISTORY_TEXT, name: "history_text", run: history_text::up },
    Step { version: 3, name: "session_detail", run: session_detail::up },
    Step { version: 4, name: "task", run: task::up },
    Step { version: 5, name: "agent_trigger", run: agent_trigger::up },
    Step { version: 6, name: "agent_config", run: agent_config::up },
];

/// The last step the legacy startup imports need before they can write through the storage
/// traits: the history columns are added to rows they are about to save.
pub const HISTORY_TEXT: i64 = 2;

/// Apply every SQLite step up to and including `through` that has not run. Does nothing on
/// PostgreSQL.
pub fn apply(conn: &Connection<'_>, through: i64) -> Result<()> {
    if conn.backend() != Backend::Sqlite {
        return Ok(());
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migration (
            version    INTEGER PRIMARY KEY,
            name       TEXT    NOT NULL,
            applied_at INTEGER NOT NULL
        )",
    )
    .context("storage: cannot create schema_migration")?;
    record(conn, 0, "baseline")?;

    let newest: i64 = conn.query_row("SELECT MAX(version) FROM schema_migration", [], |r| r.get(0))?;
    let known = STEPS.last().map_or(0, |s| s.version);
    anyhow::ensure!(
        newest <= known,
        "storage: database schema version {newest} is newer than this binary ({known})"
    );

    for step in STEPS.iter().filter(|s| s.version <= through) {
        run_step(conn, step).with_context(|| {
            format!(
                "storage: migration {:04}_{} failed and changed nothing. Fix the database, or \
                 restore it from a backup, and start again",
                step.version, step.name
            )
        })?;
    }
    Ok(())
}

/// Whether the steps that turn the stored documents into columns are still to come, so the
/// one-time rewrites of those documents have something to read. `false` on PostgreSQL.
pub(crate) fn documents_unconverted(conn: &Connection<'_>) -> Result<bool> {
    if conn.backend() != Backend::Sqlite {
        return Ok(false);
    }
    let columns: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('agent_config') WHERE name = 'data'",
        [],
        |r| r.get(0),
    )?;
    Ok(columns > 0)
}

/// Apply every step.
pub fn apply_all(conn: &Connection<'_>) -> Result<()> {
    apply(conn, i64::MAX)
}

/// Put `<table>_new`, holding the converted rows, in `table`'s place.
fn replace_table(conn: &Connection<'_>, table: &str) -> Result<()> {
    conn.execute_batch(&format!("DROP TABLE {table}; ALTER TABLE {table}_new RENAME TO {table};"))
        .with_context(|| format!("storage: cannot replace the table {table}"))?;
    Ok(())
}

fn run_step(conn: &Connection<'_>, step: &Step) -> Result<()> {
    let tx = conn.transaction()?;
    let applied: i64 = tx.query_row(
        "SELECT COUNT(*) FROM schema_migration WHERE version = ?1",
        params![step.version],
        |r| r.get(0),
    )?;
    if applied > 0 {
        return Ok(());
    }
    (step.run)(&tx)?;
    record(&tx, step.version, step.name)?;
    tx.commit()?;
    tracing::info!(version = step.version, name = step.name, "applied storage migration");
    Ok(())
}

fn record(conn: &Connection<'_>, version: i64, name: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO schema_migration (version, name, applied_at) VALUES (?1, ?2, ?3) \
         ON CONFLICT (version) DO NOTHING",
        params![version, name, crate::time::now().timestamp_millis()],
    )?;
    Ok(())
}
