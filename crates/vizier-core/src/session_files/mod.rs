//! The transient session-file tier's one service.
//!
//! Clear, conversation deletion and agent deletion all share these rules: refuse while a turn is
//! active, delete records before blobs, and remove an upload only when nothing uses its
//! `file_id` any more: a message, a recording and another conversation's record each keep it. Artifacts live elsewhere and are never touched.
//! Cleanup (`crate::cleanup`) calls the same methods on a schedule, so a conversation is deleted
//! and its files cleared one way, by hand or not.

use std::collections::BTreeSet;
use std::sync::Arc;

use anyhow::Result;

use crate::file_manager::{FileManager, UPLOAD_URL};
use crate::schema::{SessionFileRecord, VizierSession};
use crate::storage::VizierStorage;
use crate::storage::history::HistoryStorage;
use crate::storage::session::SessionStorage;
use crate::storage::session_file::SessionFileStorage;
use crate::storage::share::ShareStorage;
use crate::storage::turn::TurnStorage;
use crate::storage::upload::UploadStorage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ClearResult {
    pub removed: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClearError {
    AgentNotFound,
    TurnActive,
    Storage(String),
}

impl std::fmt::Display for ClearError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AgentNotFound => write!(f, "agent not found"),
            Self::TurnActive => write!(
                f,
                "a turn is running or queued in this conversation; wait for it to finish"
            ),
            Self::Storage(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ClearError {}

impl From<anyhow::Error> for ClearError {
    fn from(value: anyhow::Error) -> Self {
        Self::Storage(value.to_string())
    }
}

#[derive(Clone)]
pub struct SessionFiles {
    storage: Arc<VizierStorage>,
    file_manager: FileManager,
}

impl SessionFiles {
    pub fn new(storage: Arc<VizierStorage>, file_manager: FileManager) -> Self {
        Self {
            storage,
            file_manager,
        }
    }

    pub fn storage(&self) -> &Arc<VizierStorage> {
        &self.storage
    }

    /// How many session files the conversation has.
    pub async fn count(&self, session: &VizierSession) -> Result<usize> {
        Ok(self.storage.list_session_files(session).await?.len())
    }

    pub async fn files_for_agent(&self, agent_id: &str) -> Result<Vec<SessionFileRecord>> {
        self.storage.list_agent_files(agent_id).await
    }

    /// Whether the conversation has a running or queued turn. A storage failure is treated as
    /// "not active" for the read-only count path and logged.
    pub async fn has_active_turn(&self, session: &VizierSession) -> bool {
        match self.storage.pending_turns(&session.0).await {
            Ok(turns) => turns.iter().any(|turn| &turn.session == session),
            Err(e) => {
                tracing::warn!("failed to check pending turns: {e}");
                false
            }
        }
    }

    /// Remove one conversation's session-file records, and every upload nothing uses any more:
    /// a file a message still shows stays. Returns the count and the sum of the records' sizes.
    pub async fn clear(&self, session: &VizierSession) -> Result<ClearResult, ClearError> {
        if self.has_active_turn(session).await {
            return Err(ClearError::TurnActive);
        }
        let records = self.storage.list_session_files(session).await?;
        let bytes = records.iter().map(|r| r.size).sum();
        let removed = records.len();
        let file_ids: Vec<String> = records.into_iter().map(|r| r.file_id).collect();

        self.storage.delete_session_files(session).await?;

        self.delete_unused_uploads(&file_ids).await;

        Ok(ClearResult { removed, bytes })
    }

    /// Clear a conversation's files and then delete its session metadata. Artifacts promoted
    /// from it remain.
    pub async fn delete_conversation(
        &self,
        session: &VizierSession,
    ) -> Result<ClearResult, ClearError> {
        if self.has_active_turn(session).await {
            return Err(ClearError::TurnActive);
        }
        // Files a message shows outlive a clear, so the messages say what may go with them.
        let shown = self.shown_uploads(session).await?;
        let result = self.clear(session).await?;
        self.storage
            .delete_session(
                session.0.clone(),
                session.1.clone(),
                session.2.clone().unwrap_or_default(),
            )
            .await?;
        self.delete_unused_uploads(&shown).await;
        Ok(result)
    }

    /// Remove the conversation's files that arrived before `cutoff`, keeping the newer ones and
    /// every upload another record still uses. A running turn doesn't stop it: its files are
    /// newer than any cutoff cleanup uses.
    pub async fn clear_before(
        &self,
        session: &VizierSession,
        cutoff: crate::time::Timestamp,
    ) -> Result<ClearResult, ClearError> {
        let old: Vec<SessionFileRecord> = self
            .storage
            .list_session_files(session)
            .await?
            .into_iter()
            .filter(|r| r.added_at < cutoff)
            .collect();
        for record in &old {
            self.storage.delete_session_file(session, &record.filename).await?;
        }
        self.delete_blobs(&old).await;
        Ok(ClearResult { removed: old.len(), bytes: old.iter().map(|r| r.size).sum() })
    }

    /// Remove uploads by id that no record uses any more, best effort. Returns how many went.
    pub async fn delete_unused_uploads(&self, file_ids: &[String]) -> usize {
        let mut removed = 0;
        for file_id in file_ids.iter().collect::<BTreeSet<_>>() {
            match crate::storage::cleanup::CleanupStorage::is_upload_referenced(self.storage.as_ref(), file_id).await {
                Ok(false) => match self.file_manager.delete_upload(file_id).await {
                    Ok(()) => {
                        removed += 1;
                        if let Err(e) = self.storage.forget_upload(file_id).await {
                            tracing::warn!(file_id, "failed to drop what was known of an upload: {e}");
                        }
                    }
                    Err(e) => tracing::warn!(file_id, "failed to remove an upload: {e}"),
                },
                Ok(true) => {}
                Err(e) => tracing::warn!(file_id, "failed to check whether an upload is used: {e}"),
            }
        }
        removed
    }

    /// Remove the uploads of records collected before an agent's storage delete, unless
    /// something else still uses them. Best effort; returns how many were removed.
    pub async fn delete_blobs(&self, files: &[SessionFileRecord]) -> usize {
        let ids: Vec<String> = files.iter().map(|file| file.file_id.clone()).collect();
        self.delete_unused_uploads(&ids).await
    }

    /// The uploads a conversation's messages show.
    async fn shown_uploads(&self, session: &VizierSession) -> Result<Vec<String>> {
        let history = self.storage.list_session_history(session.clone(), None, None, None).await?;
        let mut ids = BTreeSet::new();
        for entry in history {
            let entry = serde_json::to_string(&entry)?;
            for rest in entry.split(UPLOAD_URL).skip(1) {
                let id: String =
                    rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
                if !id.is_empty() {
                    ids.insert(id);
                }
            }
        }
        Ok(ids.into_iter().collect())
    }
}

/// Delete a conversation and everything hanging off it: its detached scripts, pages, workers
/// and their conversations, files, messages, and the share links to it. The one way a
/// conversation is deleted, by a person or by cleanup.
///
/// `revoked_by` is recorded on the share links it revokes. `notify` limits the reload it asks
/// clients for to one person; `None` asks everyone's.
pub async fn delete_conversation_fully(
    deps: &crate::dependencies::VizierDependencies,
    session: &VizierSession,
    revoked_by: &str,
    notify: Option<String>,
) -> Result<ClearResult, ClearError> {
    let files = &deps.session_files;
    if files.has_active_turn(session).await {
        return Err(ClearError::TurnActive);
    }
    // Its detached scripts stop and go. A script another process runs stops at its next
    // progress write, when it finds its row gone.
    deps.detached.delete_session(session).await;
    // Its interactive pages go, with their HTML.
    deps.ui_pages.delete_session(session).await;
    // Its workers stop and go, with their own conversations.
    let workers = deps.subagents.delete_session(session).await;
    crate::agents::subagents::delete_worker_conversations(files, workers).await;
    let result = files.delete_conversation(session).await?;
    // Its notifications went with it: the clients concerned drop them.
    deps.transport.publish_inbox_event(crate::transport::InboxEvent::Stale {
        user: notify,
        agent_id: None,
    });
    if let Some(topic) = &session.2 {
        let now = crate::time::now().timestamp_millis();
        if let Err(e) = deps.storage.revoke_shares_by_topic(&session.0, topic, revoked_by, now).await {
            tracing::warn!(agent_id = %session.0, topic, "could not revoke a deleted conversation's share links: {e}");
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::schema::VizierChannelId;
    use crate::storage::sqlite::SqlStorage;

    struct Harness {
        session_files: SessionFiles,
        storage: Arc<VizierStorage>,
        dir: tempfile::TempDir,
    }

    fn setup() -> Harness {
        let dir = tempfile::tempdir().unwrap();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        SqlStorage::init_schema(&conn).unwrap();
        let storage = Arc::new(VizierStorage::new(SqlStorage::new(
            crate::storage::sql::SqlStore::sqlite(conn),
        )));
        let fm = FileManager::new(
            dir.path(),
            Arc::new(crate::storage::blob::LocalBlobStore::new(dir.path())),
        );
        Harness {
            session_files: SessionFiles::new(storage.clone(), fm),
            storage,
            dir,
        }
    }

    fn session(topic: &str) -> VizierSession {
        VizierSession(
            "a".into(),
            VizierChannelId::HTTP("ana".into(), "vizier-webui".into()),
            Some(topic.into()),
        )
    }

    async fn add_file(h: &Harness, session: &VizierSession, name: &str, file_id: &str, size: u64) {
        h.storage
            .save_session_file(session, name, "text/plain", size, file_id)
            .await
            .unwrap();
        let file_dir = h.dir.path().join("uploads").join(file_id);
        tokio::fs::create_dir_all(&file_dir).await.unwrap();
        tokio::fs::write(file_dir.join(name), b"x").await.unwrap();
    }

    #[tokio::test]
    async fn count_and_clear_report_the_files_and_bytes() {
        let h = setup();
        let s = session("t");
        add_file(&h, &s, "a.txt", "f1", 10).await;
        add_file(&h, &s, "b.txt", "f2", 20).await;
        assert_eq!(h.session_files.count(&s).await.unwrap(), 2);
        let result = h.session_files.clear(&s).await.unwrap();
        assert_eq!(
            result,
            ClearResult {
                removed: 2,
                bytes: 30
            }
        );
        assert_eq!(h.session_files.count(&s).await.unwrap(), 0);
        assert!(!h.dir.path().join("uploads").join("f1").exists());
    }

    #[tokio::test]
    async fn an_empty_clear_changes_nothing() {
        let h = setup();
        let s = session("t");
        assert_eq!(
            h.session_files.clear(&s).await.unwrap(),
            ClearResult {
                removed: 0,
                bytes: 0
            }
        );
    }

    #[tokio::test]
    async fn a_shared_blob_survives_until_its_last_reference_is_cleared() {
        let h = setup();
        let first = session("a");
        let second = session("b");
        add_file(&h, &first, "shared.txt", "shared", 5).await;
        // A memory read can re-save the same upload into another conversation.
        h.storage
            .save_session_file(&second, "copy.txt", "text/plain", 5, "shared")
            .await
            .unwrap();
        h.session_files.clear(&first).await.unwrap();
        assert!(h.dir.path().join("uploads").join("shared").exists());
        h.session_files.clear(&second).await.unwrap();
        assert!(!h.dir.path().join("uploads").join("shared").exists());
    }

    #[tokio::test]
    async fn an_added_file_keeps_another_of_the_same_name() {
        let h = setup();
        let s = session("t");
        let add = |id: &'static str| {
            let storage = h.storage.clone();
            let s = s.clone();
            async move { storage.add_session_file(&s, "report.pdf", "application/pdf", 1, id).await.unwrap() }
        };
        assert_eq!(add("f1").await.filename, "report.pdf");
        assert_eq!(add("f2").await.filename, "report (2).pdf");
        assert_eq!(add("f3").await.filename, "report (3).pdf");
        // The same upload again stays where it is.
        assert_eq!(add("f2").await.filename, "report (2).pdf");

        let mut files: Vec<_> = h
            .storage
            .list_session_files(&s)
            .await
            .unwrap()
            .into_iter()
            .map(|f| (f.filename, f.file_id))
            .collect();
        files.sort();
        assert_eq!(
            files,
            vec![
                ("report (2).pdf".into(), "f2".into()),
                ("report (3).pdf".into(), "f3".into()),
                ("report.pdf".into(), "f1".into()),
            ]
        );
        let found = h.storage.get_session_file(&s, "report (2).pdf").await.unwrap();
        assert_eq!(found.map(|f| f.file_id), Some("f2".into()));
    }

    #[tokio::test]
    async fn a_saved_file_still_replaces_one_of_the_same_name() {
        let h = setup();
        let s = session("t");
        h.storage.add_session_file(&s, "out.docx", "x", 1, "f1").await.unwrap();
        // A tool writing a file by name replaces it, as its description says.
        h.storage.save_session_file(&s, "out.docx", "x", 1, "f2").await.unwrap();
        let files = h.storage.list_session_files(&s).await.unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].file_id, "f2");
    }

    #[tokio::test]
    async fn names_are_kept_apart_per_conversation() {
        let h = setup();
        let saved = h.storage.add_session_file(&session("a"), "a.txt", "x", 1, "f1").await.unwrap();
        let other = h.storage.add_session_file(&session("b"), "a.txt", "x", 1, "f2").await.unwrap();
        assert_eq!((saved.filename.as_str(), other.filename.as_str()), ("a.txt", "a.txt"));
    }

    #[tokio::test]
    async fn a_running_or_queued_turn_refuses_the_clear() {
        let h = setup();
        let s = session("t");
        add_file(&h, &s, "a.txt", "f1", 1).await;
        let request = crate::schema::VizierRequest {
            content: crate::schema::VizierRequestContent::Chat("hi".into()),
            ..Default::default()
        };
        h.storage.accept_turn(&s, &request).await.unwrap();
        assert!(h.session_files.has_active_turn(&s).await);
        assert_eq!(h.session_files.clear(&s).await, Err(ClearError::TurnActive));
        assert_eq!(h.session_files.count(&s).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn delete_conversation_removes_files_and_metadata_but_not_other_conversations() {
        let h = setup();
        let first = session("a");
        let second = session("b");
        add_file(&h, &first, "a.txt", "f1", 1).await;
        add_file(&h, &second, "b.txt", "f2", 1).await;
        h.session_files.delete_conversation(&first).await.unwrap();
        assert_eq!(h.session_files.count(&first).await.unwrap(), 0);
        assert_eq!(h.session_files.count(&second).await.unwrap(), 1);
        assert!(!h.dir.path().join("uploads").join("f1").exists());
        assert!(h.dir.path().join("uploads").join("f2").exists());
    }

    /// A message keeps the files it shows, until the conversation goes.
    #[tokio::test]
    async fn a_file_a_message_shows_outlives_the_clear_but_not_the_conversation() {
        use crate::schema::{SessionHistoryContent, VizierAttachment, VizierAttachmentContent, VizierRequest};

        let h = setup();
        let (s, other) = (session("t"), session("other"));
        for (session, id) in [(&s, "shown-1"), (&s, "both-2"), (&other, "both-2")] {
            add_file(&h, session, "a.png", id, 1).await;
            let request = VizierRequest {
                attachments: vec![VizierAttachment {
                    filename: "a.png".into(),
                    content: VizierAttachmentContent::Local(format!("/api/v1/files/{id}")),
                }],
                ..Default::default()
            };
            h.storage
                .save_session_history(session.clone(), SessionHistoryContent::Request(request))
                .await
                .unwrap();
        }
        let kept = |id: &str| h.dir.path().join("uploads").join(id).exists();

        h.session_files.clear(&s).await.unwrap();
        assert_eq!(h.session_files.count(&s).await.unwrap(), 0);
        assert!(kept("shown-1") && kept("both-2"));

        h.session_files.delete_conversation(&s).await.unwrap();
        assert!(!kept("shown-1"), "nothing shows it any more");
        assert!(kept("both-2"), "the other conversation still does");
    }
}
