//! `upload_owner` and `upload_link`: who an upload belongs to, over SQLite and PostgreSQL.

use anyhow::Result;

use crate::file_manager::UPLOAD_URL;
use crate::schema::{SessionHistoryContent, VizierAttachment, VizierAttachmentContent, VizierRequestContent, VizierSession};
use crate::storage::sql::{Connection, OptionalExtension, params};
use crate::storage::sqlite::SqlStorage;
use crate::storage::upload::{UploadAccess, UploadStorage};

pub(crate) fn init_upload_schema(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS upload_owner (
            file_id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS upload_link (
            file_id      TEXT NOT NULL,
            session_slug TEXT NOT NULL,
            agent_id     TEXT NOT NULL,
            session      TEXT NOT NULL,
            PRIMARY KEY (file_id, session_slug)
        );
        CREATE INDEX IF NOT EXISTS idx_upload_link_agent ON upload_link(agent_id);
        ",
    )?;
    Ok(())
}

/// Record that `session` holds the upload, on the caller's connection or transaction.
pub(crate) fn link_upload(conn: &Connection, session: &VizierSession, file_id: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO upload_link (file_id, session_slug, agent_id, session) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT (file_id, session_slug) DO NOTHING",
        params![file_id, session.to_slug(), session.0, serde_json::to_string(session)?],
    )?;
    Ok(())
}

/// Whether the upload is somebody's profile photo.
pub(super) fn is_person_photo(conn: &Connection, file_id: &str) -> Result<bool> {
    let photos: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM user_profile WHERE {} = ?1", conn.dialect().json_text("data", &["photo"])),
        params![file_id],
        |row| row.get(0),
    )?;
    Ok(photos > 0)
}

pub(crate) fn link_attachment(
    conn: &Connection,
    session: &VizierSession,
    attachment: &VizierAttachment,
) -> Result<()> {
    match &attachment.content {
        VizierAttachmentContent::Local(url) => match url.strip_prefix(UPLOAD_URL) {
            Some(id) if !id.is_empty() => link_upload(conn, session, id),
            _ => Ok(()),
        },
        _ => Ok(()),
    }
}

/// Record the uploads an entry attaches. Only attachments count: an id written in a message's
/// text proves nothing about who may read the file.
pub(super) fn link_content(
    conn: &Connection,
    session: &VizierSession,
    content: &SessionHistoryContent,
) -> Result<()> {
    for attachment in content.attachments() {
        link_attachment(conn, session, attachment)?;
    }
    if let SessionHistoryContent::Request(request) = content
        && let VizierRequestContent::AudioChat(recording, _) | VizierRequestContent::AudioPrompt(recording, _) =
            &request.content
    {
        link_attachment(conn, session, recording)?;
    }
    Ok(())
}

#[async_trait::async_trait]
impl UploadStorage for SqlStorage {
    async fn set_upload_owner(&self, file_id: &str, user_id: &str) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "INSERT INTO upload_owner (file_id, user_id) VALUES (?1, ?2) \
             ON CONFLICT (file_id) DO UPDATE SET user_id = excluded.user_id",
            params![file_id, user_id],
        )?;
        Ok(())
    }

    async fn upload_access(&self, file_id: &str) -> Result<UploadAccess> {
        let conn = self.conn.lock()?;
        let owner = conn
            .query_row("SELECT user_id FROM upload_owner WHERE file_id = ?1", params![file_id], |row| {
                row.get::<_, String>(0)
            })
            .optional()?;
        let mut sessions = vec![];
        for row in conn.query_all("SELECT session FROM upload_link WHERE file_id = ?1", params![file_id])? {
            match serde_json::from_str(&row.get::<_, String>(0)?) {
                Ok(session) => sessions.push(session),
                Err(e) => tracing::warn!(file_id, "an upload's conversation can't be read: {e}"),
            }
        }
        let mut faces = vec![];
        for row in conn.query_all(
            "SELECT agent_id FROM agent_config WHERE avatar_url IN (?1, ?2)",
            params![format!("{UPLOAD_URL}{file_id}"), format!("/files/{file_id}")],
        )? {
            faces.push(row.get(0)?);
        }
        let person_photo = is_person_photo(&conn, file_id)?;
        Ok(UploadAccess { owner, sessions, faces, person_photo })
    }

    async fn forget_upload(&self, file_id: &str) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM upload_owner WHERE file_id = ?1", params![file_id])?;
        tx.execute("DELETE FROM upload_link WHERE file_id = ?1", params![file_id])?;
        tx.commit()?;
        Ok(())
    }
}
