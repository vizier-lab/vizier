//! `session_history` gains the entry's plain text as a column, indexed in place.

use anyhow::Result;

use crate::storage::sql::{Backend, Connection};

/// External-content FTS5: the index holds no copy of the text. It is keyed by `text_id` rather
/// than the implicit rowid, which `VACUUM` may renumber. Old rows are filled later, which the
/// `OF text` trigger indexes; reaction updates touch `data` only and fire nothing.
const SQLITE: &str = "
    ALTER TABLE session_history ADD COLUMN author TEXT;
    ALTER TABLE session_history ADD COLUMN text TEXT;
    ALTER TABLE session_history ADD COLUMN text_id INTEGER;
    CREATE UNIQUE INDEX idx_sh_text_id ON session_history(text_id);
    CREATE VIRTUAL TABLE session_history_fts USING fts5(
        text,
        content='session_history',
        content_rowid='text_id',
        tokenize='unicode61 remove_diacritics 2'
    );
    CREATE TRIGGER session_history_fts_ai AFTER INSERT ON session_history
    WHEN new.text IS NOT NULL BEGIN
        UPDATE session_history
        SET text_id = (SELECT IFNULL(MAX(text_id), 0) + 1 FROM session_history)
        WHERE rowid = new.rowid;
        INSERT INTO session_history_fts(rowid, text)
        SELECT text_id, text FROM session_history WHERE rowid = new.rowid;
    END;
    CREATE TRIGGER session_history_fts_ad AFTER DELETE ON session_history
    WHEN old.text_id IS NOT NULL AND old.text IS NOT NULL BEGIN
        INSERT INTO session_history_fts(session_history_fts, rowid, text)
        VALUES ('delete', old.text_id, old.text);
    END;
    CREATE TRIGGER session_history_fts_au AFTER UPDATE OF text ON session_history BEGIN
        INSERT INTO session_history_fts(session_history_fts, rowid, text)
        SELECT 'delete', old.text_id, old.text
        WHERE old.text_id IS NOT NULL AND old.text IS NOT NULL;
        UPDATE session_history
        SET text_id = (SELECT IFNULL(MAX(text_id), 0) + 1 FROM session_history)
        WHERE rowid = new.rowid AND text_id IS NULL AND new.text IS NOT NULL;
        INSERT INTO session_history_fts(rowid, text)
        SELECT text_id, text FROM session_history WHERE rowid = new.rowid AND text IS NOT NULL;
    END;
";

/// PostgreSQL does the same in `0028_history_text.sql`.
pub(crate) fn up(conn: &Connection<'_>) -> Result<()> {
    if conn.backend() == Backend::Sqlite {
        conn.execute_batch(SQLITE)?;
    }
    Ok(())
}
