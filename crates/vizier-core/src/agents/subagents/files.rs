//! Files between a conversation and the workers or consultations it started.
//!
//! A handed-over file is a record of the same upload in the receiver's conversation. Uploads are
//! never rewritten and are only deleted once nothing refers to them, so the receiver keeps what
//! it was sent, whatever the sender does with its own record afterwards.

use super::Refusal;
use crate::{
    error::VizierError,
    file_manager::{FileManager, UPLOAD_URL},
    schema::{
        MissingFile, SessionFileRecord, VizierAttachment, VizierAttachmentContent, VizierSession,
        subagent::MAX_DELEGATED_FILES,
    },
    storage::{
        VizierStorage,
        session_file::SessionFileStorage,
        subagent::{PreparedFile, PreparedFiles},
    },
    utils::get_mime_type,
};

impl From<SessionFileRecord> for PreparedFile {
    fn from(record: SessionFileRecord) -> Self {
        Self {
            filename: record.filename,
            mime_type: record.mime_type,
            size: record.size,
            file_id: record.file_id,
        }
    }
}

/// The files of `session` an agent named for one message. A repeated name counts once.
pub async fn resolve(
    storage: &VizierStorage,
    session: &VizierSession,
    names: &[String],
) -> crate::Result<Result<Vec<PreparedFile>, Refusal>> {
    let mut wanted: Vec<&String> = vec![];
    for name in names {
        if !wanted.contains(&name) {
            wanted.push(name);
        }
    }
    if wanted.len() > MAX_DELEGATED_FILES {
        return Ok(Err(Refusal::TooManyFiles(wanted.len())));
    }
    let mut files = vec![];
    let mut unknown = vec![];
    for name in wanted {
        match storage.get_session_file(session, name).await {
            Ok(Some(record)) => files.push(record.into()),
            Ok(None) => unknown.push(name.clone()),
            Err(e) => return Err(VizierError(format!("could not look up '{name}': {e}"))),
        }
    }
    if !unknown.is_empty() {
        return Ok(Err(Refusal::UnknownFiles(unknown)));
    }
    Ok(Ok(files))
}

/// Record `files` in a worker's conversation, and return them as the attachments of the request
/// that tells it about them. The turn finds each already held and stores nothing twice.
pub async fn record(
    storage: &VizierStorage,
    session: &VizierSession,
    files: &[PreparedFile],
) -> crate::Result<Vec<VizierAttachment>> {
    let mut attachments = vec![];
    for file in files {
        let saved = storage
            .add_session_file(session, &file.filename, &file.mime_type, file.size, &file.file_id)
            .await
            .map_err(|e| VizierError(format!("could not hand over '{}': {e}", file.filename)))?;
        attachments.push(VizierAttachment {
            filename: saved.filename,
            content: VizierAttachmentContent::Local(format!("{UPLOAD_URL}{}", file.file_id)),
        });
    }
    Ok(attachments)
}

/// What a worker attached, made ready for the hiring conversation. A session file goes as the
/// upload it is; anything else (an artifact) is copied into an upload of its own. One that
/// cannot be read is reported rather than failing the message it came with.
pub async fn prepare(
    storage: &VizierStorage,
    uploads: &FileManager,
    session: &VizierSession,
    attachments: &[VizierAttachment],
) -> PreparedFiles {
    let mut prepared = PreparedFiles::default();
    if attachments.is_empty() {
        return prepared;
    }
    let held = storage.list_session_files(session).await.unwrap_or_else(|e| {
        tracing::warn!(session = %session.to_slug(), "could not list a worker's files: {e}");
        vec![]
    });
    for attachment in attachments {
        let upload = match &attachment.content {
            VizierAttachmentContent::Local(url) => url.strip_prefix(UPLOAD_URL),
            _ => None,
        };
        if upload.is_some_and(|id| prepared.files.iter().any(|f| f.file_id == id)) {
            continue;
        }
        let missing = |reason: String| MissingFile { filename: attachment.filename.clone(), reason };
        if prepared.files.len() == MAX_DELEGATED_FILES {
            prepared.missing.push(missing(format!(
                "a message carries at most {MAX_DELEGATED_FILES} files"
            )));
            continue;
        }
        if let Some(record) = upload.and_then(|id| held.iter().find(|f| f.file_id == id)) {
            prepared.files.push(record.clone().into());
            continue;
        }
        // No record any more (its name was given to another file), or never one (an artifact).
        match uploads.adopt(attachment).await {
            Ok(file) => prepared.files.push(PreparedFile {
                filename: attachment.filename.clone(),
                mime_type: get_mime_type(&attachment.filename),
                size: file.size,
                file_id: file.id,
            }),
            Err(e) => {
                tracing::warn!(file = %attachment.filename, "could not hand a file back: {e}");
                prepared.missing.push(missing("it could not be read, or no longer exists".into()));
            }
        }
    }
    prepared
}
