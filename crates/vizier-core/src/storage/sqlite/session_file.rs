use anyhow::Result;


use crate::storage::sql::{Connection, params};

use crate::{
    schema::{VizierSession, session_file::SessionFileRecord},
    storage::{
        session_file::{MAX_NUMBERED_NAMES, SessionFileStorage, numbered_name},
        sqlite::SqlStorage,
        subagent::PreparedFile,
    },
};

/// Record an upload in `session` under `filename`, or under the first free numbered name when
/// another upload has it. Runs in the caller's transaction.
fn insert_under_free_name(
    tx: &Connection,
    session: &VizierSession,
    filename: &str,
    mime_type: &str,
    size: u64,
    file_id: &str,
    sender: &str,
) -> Result<SessionFileRecord> {
    let session_slug = session.to_slug();
    // Choosing a free name is read-then-write: hold the conversation's key so two uploads of the
    // same name cannot both take it.
    lock_conversation(tx, session)?;
    let mut name = filename.to_string();
    let mut n = 1;
    loop {
        let id = format!("{session_slug}/{name}");
        let existing: Option<String> = {
            let mut stmt = tx.prepare("SELECT data FROM session_file WHERE id = ?1")?;
            let mut rows = stmt.query_map(params![id], |row| row.get::<_, String>(0))?;
            rows.next().transpose()?
        };
        let taken = match existing {
            Some(data) => serde_json::from_str::<SessionFileRecord>(&data)
                .map(|r| r.file_id != file_id)
                .unwrap_or(true),
            None => false,
        };
        if !taken {
            break;
        }
        n += 1;
        if n > MAX_NUMBERED_NAMES + 1 {
            anyhow::bail!("too many files named '{filename}' in this conversation");
        }
        name = numbered_name(filename, n);
    }
    let id = format!("{session_slug}/{name}");
    let record = SessionFileRecord {
        id: id.clone(),
        session_slug: session_slug.clone(),
        agent_id: session.0.clone(),
        filename: name,
        mime_type: mime_type.to_string(),
        size,
        file_id: file_id.to_string(),
        added_at: crate::time::now(),
        sender: Some(sender.to_string()),
        history_uid: None,
    };
    let data = serde_json::to_string(&record)?;
    tx.execute(
        "INSERT INTO session_file (id, session_slug, agent_id, data) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT (id) DO UPDATE SET session_slug = excluded.session_slug, \
         agent_id = excluded.agent_id, data = excluded.data",
        params![id, session_slug, session.0, data],
    )?;
    super::upload::link_upload(tx, session, file_id)?;
    Ok(record)
}

fn lock_conversation(tx: &Connection, session: &VizierSession) -> Result<()> {
    Ok(tx.lock_key(&format!("session_file:{}:{}", session.0, session.to_slug()))?)
}

/// Record a file another agent or worker hands to `session`, in the caller's transaction. An
/// upload the conversation already holds is left as it is, so a file returned unchanged keeps
/// its first sender. Returns the record and whether it is new.
pub(super) fn receive_file(
    tx: &Connection,
    session: &VizierSession,
    file: &PreparedFile,
    sender: &str,
) -> Result<(SessionFileRecord, bool)> {
    lock_conversation(tx, session)?;
    let held = tx.query_all(
        &format!(
            "SELECT data FROM session_file WHERE session_slug = ?1 AND agent_id = ?2 AND {} = ?3",
            tx.dialect().json_text("data", &["file_id"])
        ),
        params![session.to_slug(), session.0, file.file_id],
    )?;
    if let Some(row) = held.first() {
        return Ok((serde_json::from_str(&row.get::<_, String>(0)?)?, false));
    }
    let record = insert_under_free_name(
        tx, session, &file.filename, &file.mime_type, file.size, &file.file_id, sender,
    )?;
    Ok((record, true))
}

#[async_trait::async_trait]
impl SessionFileStorage for SqlStorage {
    async fn save_session_file(
        &self,
        session: &VizierSession,
        filename: &str,
        mime_type: &str,
        size: u64,
        file_id: &str,
    ) -> Result<SessionFileRecord> {
        let session_slug = session.to_slug();
        let id = format!("{}/{}", session_slug, filename);

        let record = SessionFileRecord {
            id: id.clone(),
            session_slug: session_slug.clone(),
            agent_id: session.0.clone(),
            filename: filename.to_string(),
            mime_type: mime_type.to_string(),
            size,
            file_id: file_id.to_string(),
            added_at: crate::time::now(),
            sender: Some(session.0.clone()),
            history_uid: None,
        };

        let data = serde_json::to_string(&record)?;
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO session_file (id, session_slug, agent_id, data) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT (id) DO UPDATE SET session_slug = excluded.session_slug, \
             agent_id = excluded.agent_id, data = excluded.data",
            params![id, session_slug, session.0, data],
        )?;
        super::upload::link_upload(&tx, session, file_id)?;
        tx.commit()?;

        drop(conn);
        let _ = self.session_files.send((session.clone(), record.clone()));
        Ok(record)
    }

    async fn add_session_file(
        &self,
        session: &VizierSession,
        filename: &str,
        mime_type: &str,
        size: u64,
        file_id: &str,
    ) -> Result<SessionFileRecord> {
        let record = {
            let conn = self.conn.lock()?;
            let tx = conn.transaction()?;
            let record = insert_under_free_name(
                &tx, session, filename, mime_type, size, file_id, &session.0,
            )?;
            tx.commit()?;
            record
        };
        let _ = self.session_files.send((session.clone(), record.clone()));
        Ok(record)
    }

    async fn import_session_files(&self, session: &VizierSession, records: Vec<SessionFileRecord>) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        for record in records {
            tx.execute(
                "INSERT INTO session_file (id, session_slug, agent_id, data) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (id) DO UPDATE SET session_slug = excluded.session_slug, \
                 agent_id = excluded.agent_id, data = excluded.data",
                params![record.id, record.session_slug, record.agent_id, serde_json::to_string(&record)?],
            )?;
            super::upload::link_upload(&tx, session, &record.file_id)?;
        }
        tx.commit()?;
        Ok(())
    }

    async fn list_session_files(&self, session: &VizierSession) -> Result<Vec<SessionFileRecord>> {
        let session_slug = session.to_slug();
        let conn = self.conn.lock()?;
        let mut stmt = conn
            .prepare("SELECT data FROM session_file WHERE session_slug = ?1 AND agent_id = ?2")?;
        let records = stmt
            .query_map(params![session_slug, session.0], |row| {
                let data: String = row.get(0)?;
                Ok(data)
            })?
            .filter_map(|r| r.ok())
            .filter_map(|data| serde_json::from_str::<SessionFileRecord>(&data).ok())
            .collect();
        Ok(records)
    }

    async fn get_session_file(
        &self,
        session: &VizierSession,
        filename: &str,
    ) -> Result<Option<SessionFileRecord>> {
        let id = format!("{}/{}", session.to_slug(), filename);
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT data FROM session_file WHERE id = ?1")?;
        let mut rows = stmt.query_map(params![id], |row| {
            let data: String = row.get(0)?;
            Ok(data)
        })?;

        match rows.next() {
            Some(Ok(data)) => Ok(Some(serde_json::from_str(&data)?)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    async fn delete_session_file(&self, session: &VizierSession, filename: &str) -> Result<()> {
        let id = format!("{}/{}", session.to_slug(), filename);
        let conn = self.conn.lock()?;
        conn.execute("DELETE FROM session_file WHERE id = ?1", params![id])?;
        Ok(())
    }

    async fn delete_session_files(&self, session: &VizierSession) -> Result<usize> {
        let conn = self.conn.lock()?;
        let deleted = conn.execute(
            "DELETE FROM session_file WHERE session_slug = ?1 AND agent_id = ?2",
            params![session.to_slug(), session.0],
        )?;
        Ok(deleted)
    }

    async fn list_agent_files(&self, agent_id: &str) -> Result<Vec<SessionFileRecord>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT data FROM session_file WHERE agent_id = ?1")?;
        let records = stmt
            .query_map(params![agent_id], |row| {
                let data: String = row.get(0)?;
                Ok(data)
            })?
            .filter_map(|r| r.ok())
            .filter_map(|data| serde_json::from_str::<SessionFileRecord>(&data).ok())
            .collect();
        Ok(records)
    }

    async fn session_file_reference_count(&self, file_id: &str) -> Result<usize> {
        let conn = self.conn.lock()?;
        let count: i64 = conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM session_file WHERE {} = ?1",
                conn.dialect().json_text("data", &["file_id"])
            ),
            params![file_id],
            |row| row.get(0),
        )?;
        Ok(count as usize)
    }

    async fn label_session_file(
        &self,
        session: &VizierSession,
        filename: &str,
        sender: Option<&str>,
        history_uid: Option<&str>,
    ) -> Result<()> {
        let Some(mut record) = self.get_session_file(session, filename).await? else {
            return Ok(());
        };
        if let Some(sender) = sender {
            record.sender = Some(sender.to_string());
        }
        if let Some(uid) = history_uid {
            record.history_uid = Some(uid.to_string());
        }
        let data = serde_json::to_string(&record)?;
        {
            let conn = self.conn.lock()?;
            conn.execute(
                "UPDATE session_file SET data = ?2 WHERE id = ?1",
                params![record.id, data],
            )?;
        }
        let _ = self.session_files.send((session.clone(), record));
        Ok(())
    }

    fn subscribe_session_files(
        &self,
    ) -> Option<tokio::sync::broadcast::Receiver<(VizierSession, SessionFileRecord)>> {
        Some(self.session_files.subscribe())
    }
}
