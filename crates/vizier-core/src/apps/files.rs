//! An app's files (`specs/071-agent-apps` FR-021): bytes in the blob store under
//! `apps/{app_id}/files/{file id}`, listed in the app database. A file moves between the app and
//! a conversation by being copied, so each survives without the other.

use anyhow::{Context, Result, anyhow};
use bytes::Bytes;
use rand::RngExt;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Apps, limits::MAX_APP_FILE_BYTES, limits::MAX_FILES_BYTES};
use crate::{
    schema::{SessionFileRecord, VizierSession},
    storage::{app::AppStorage, blob::BlobKey, session_file::SessionFileStorage},
};

/// The prefix of an app file's id; a conversation's upload keeps its own.
pub const FILE_ID_PREFIX: &str = "af_";
/// The longest file name kept, in characters.
const MAX_FILE_NAME_CHARS: usize = 200;

/// A file the app keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppFile {
    pub id: String,
    pub name: String,
    pub media_type: String,
    pub size: u64,
    /// `upload` (added from the page), or `conversation` (kept from a chat).
    pub origin: String,
    /// Epoch milliseconds.
    pub created_at: i64,
}

/// Why a file was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileRefusal {
    TooLarge { size: u64, limit: u64 },
    /// The app's files would pass their limit.
    Full { used: u64, limit: u64 },
    Empty,
}

impl FileRefusal {
    pub fn status(&self) -> &'static str {
        match self {
            Self::TooLarge { .. } | Self::Full { .. } => "too_large",
            Self::Empty => "empty",
        }
    }

    pub fn reason(&self) -> String {
        let mib = |bytes: u64| bytes / (1024 * 1024);
        match self {
            Self::TooLarge { limit, .. } => format!("a file may be at most {} MiB", mib(*limit)),
            Self::Full { used, limit } => format!(
                "the app's files would pass {} MiB ({} MiB are used)",
                mib(*limit),
                mib(*used)
            ),
            Self::Empty => "the file is empty".into(),
        }
    }
}

/// A name fit to be a file's: its last part, without control characters.
pub fn clean_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let kept: String = last
        .chars()
        .filter(|c| !c.is_control() && !['<', '>', ':', '"', '|', '?', '*'].contains(c))
        .take(MAX_FILE_NAME_CHARS)
        .collect();
    let kept = kept.trim().trim_end_matches('.').trim();
    if kept.is_empty() {
        "file".into()
    } else {
        kept.to_string()
    }
}

fn media_type(name: &str) -> String {
    mime_guess::from_path(name)
        .first_or_octet_stream()
        .to_string()
}

fn new_file_id() -> String {
    const ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let mut rng = rand::rng();
    let tail: String = (0..22)
        .map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())] as char)
        .collect();
    format!("{FILE_ID_PREFIX}{tail}")
}

fn file_key(app_id: &str, file_id: &str) -> Result<BlobKey> {
    BlobKey::new("apps")?.join(app_id)?.join("files")?.join(file_id)
}

impl Apps {
    /// The app's own files, oldest first.
    pub async fn files(&self, app_id: &str) -> Result<Vec<AppFile>> {
        let database = self.database(app_id)?;
        tokio::task::spawn_blocking(move || database.files())
            .await
            .context("the file list stopped")?
    }

    /// One of the app's files with its bytes; `None` when it has no such file.
    pub async fn file(&self, app_id: &str, file_id: &str) -> Result<Option<(AppFile, Bytes)>> {
        let Some(file) = self
            .files(app_id)
            .await?
            .into_iter()
            .find(|file| file.id == file_id)
        else {
            return Ok(None);
        };
        let bytes = self
            .blobs()
            .get(&file_key(app_id, file_id)?)
            .await?
            .ok_or_else(|| anyhow!("the bytes of app file {file_id} are missing"))?;
        Ok(Some((file, bytes)))
    }

    /// Keep a file with the app.
    pub async fn add_file(
        &self,
        app_id: &str,
        name: &str,
        bytes: Vec<u8>,
        origin: &str,
    ) -> Result<Result<AppFile, FileRefusal>> {
        let size = bytes.len() as u64;
        if size == 0 {
            return Ok(Err(FileRefusal::Empty));
        }
        if size > MAX_APP_FILE_BYTES {
            return Ok(Err(FileRefusal::TooLarge {
                size,
                limit: MAX_APP_FILE_BYTES,
            }));
        }
        // One writer at a time, so two files cannot both take the last room.
        let _held = self.file_writes().lock().await;
        let used: u64 = self.files(app_id).await?.iter().map(|f| f.size).sum();
        if used + size > MAX_FILES_BYTES {
            return Ok(Err(FileRefusal::Full {
                used,
                limit: MAX_FILES_BYTES,
            }));
        }
        let name = clean_name(name);
        let file = AppFile {
            id: new_file_id(),
            media_type: media_type(&name),
            name,
            size,
            origin: origin.to_string(),
            created_at: crate::time::now().timestamp_millis(),
        };
        self.blobs()
            .put(&file_key(app_id, &file.id)?, Bytes::from(bytes))
            .await?;
        let database = self.database(app_id)?;
        let row = file.clone();
        tokio::task::spawn_blocking(move || database.insert_file(&row))
            .await
            .context("saving the file stopped")??;
        self.record_file_size(app_id, used + size).await;
        Ok(Ok(file))
    }

    /// Copy an app file into a conversation, as an upload of it; `None` when the app has no
    /// such file.
    pub async fn share_file(
        &self,
        app_id: &str,
        file_id: &str,
        session: &VizierSession,
    ) -> Result<Option<SessionFileRecord>> {
        let Some((file, bytes)) = self.file(app_id, file_id).await? else {
            return Ok(None);
        };
        Ok(Some(
            self.add_upload(session, &file.name, bytes.to_vec()).await?,
        ))
    }

    /// Put a file into a conversation as an upload of it, without keeping it with the app.
    pub async fn add_upload(
        &self,
        session: &VizierSession,
        name: &str,
        bytes: Vec<u8>,
    ) -> Result<SessionFileRecord> {
        let name = clean_name(name);
        let record = self.file_manager().upload(&name, bytes).await?;
        self.storage()
            .add_session_file(session, &name, &record.mime_type, record.size, &record.id)
            .await
    }

    /// Delete one of the app's files; `false` when it has no such file.
    pub async fn delete_file(&self, app_id: &str, file_id: &str) -> Result<bool> {
        let _held = self.file_writes().lock().await;
        let database = self.database(app_id)?;
        let id = file_id.to_string();
        let gone = tokio::task::spawn_blocking(move || database.delete_file(&id))
            .await
            .context("deleting the file stopped")??;
        if gone {
            if let Err(e) = self.blobs().delete(&file_key(app_id, file_id)?).await {
                tracing::warn!(app_id, file_id, "could not remove an app file's bytes: {e}");
            }
            let used = self.files(app_id).await?.iter().map(|f| f.size).sum();
            self.record_file_size(app_id, used).await;
        }
        Ok(gone)
    }

    async fn record_file_size(&self, app_id: &str, files_bytes: u64) {
        let held = match self.storage().get_app(app_id).await {
            Ok(Some(app)) => app,
            _ => return,
        };
        if let Err(e) = self
            .storage()
            .set_app_sizes(app_id, held.db_bytes, files_bytes)
            .await
        {
            tracing::warn!(app_id, "could not record the size of the app's files: {e}");
        }
    }
}

/// The uploads of a conversation, newest last.
pub async fn uploads(
    storage: &crate::storage::VizierStorage,
    session: &VizierSession,
) -> Result<Vec<SessionFileRecord>> {
    let mut files = storage.list_session_files(session).await?;
    files.sort_by_key(|file| file.added_at);
    Ok(files)
}
