use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use base64::Engine;
use bytes::Bytes;
use chrono::Local;
use parking_lot::RwLock;

use crate::{
    previews::{PreviewSource, Previews},
    schema::{AttachmentResolver, FileRecord, ModelImage, VizierAttachment, VizierAttachmentContent},
    storage::blob::{BlobKey, BlobMeta, BlobRef, BlobStore, ByteStream},
};

/// Where local copies handed to shell tools live (`get_session_file_path`), under the workspace.
const MATERIALIZED_DIR: &str = "tmp/session-files";

/// The address of an upload, before its id.
pub(crate) const UPLOAD_URL: &str = "/api/v1/files/";

/// The upload a stored address names: `/api/v1/files/<id>`, or `/files/<id>` as older settings
/// hold it.
pub(crate) fn upload_id_of(url: &str) -> Option<&str> {
    let rest = url.strip_prefix(UPLOAD_URL).or_else(|| url.strip_prefix("/files/"))?;
    rest.split(['/', '?', '#']).next().filter(|id| !id.is_empty())
}

fn file_record(id: String, filename: &str, size: u64) -> FileRecord {
    FileRecord {
        url: format!("{UPLOAD_URL}{id}"),
        id,
        filename: filename.to_string(),
        mime_type: mime_guess::from_path(filename).first_or_octet_stream().to_string(),
        size,
        created_at: crate::time::now(),
    }
}

fn upload_dir(file_id: &str) -> Result<BlobKey> {
    BlobKey::new("uploads")?.join(file_id)
}

/// The one object inside `uploads/<file_id>/`.
async fn find_upload(blobs: &dyn BlobStore, file_id: &str) -> Result<BlobMeta> {
    let dir = upload_dir(file_id)?;
    let mut found = blobs.list(&dir).await?;
    // One object per upload; the oldest wins should a stray second one appear.
    found.sort_by(|a, b| a.modified.cmp(&b.modified).then_with(|| a.key.cmp(&b.key)));
    found
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("no file found for upload {file_id}"))
}

/// Read the one file inside `uploads/<file_id>/` and return its name and bytes. Free so both
/// the `FileManager` and the artifact service (which cannot own each other) can use it.
pub async fn read_upload(blobs: &dyn BlobStore, file_id: &str) -> Result<(String, Vec<u8>)> {
    let meta = find_upload(blobs, file_id).await?;
    let bytes = blobs
        .get(&meta.key)
        .await?
        .ok_or_else(|| anyhow!("upload {file_id} vanished while being read"))?;
    Ok((meta.key.file_name().to_string(), bytes.to_vec()))
}

#[derive(Clone)]
pub struct FileManager {
    /// Local directory for materialized copies (shell tools need a real path).
    workspace: PathBuf,
    blobs: Arc<dyn BlobStore>,
    previews: Previews,
    /// Installed by `VizierDependencies` after construction, because `Artifacts` and
    /// `FileManager` cannot own each other. Every clone shares the handle.
    artifact_resolver: Arc<RwLock<Option<Arc<dyn AttachmentResolver>>>>,
}

impl FileManager {
    pub fn new(workspace: impl Into<PathBuf>, blobs: Arc<dyn BlobStore>) -> Self {
        Self {
            workspace: workspace.into(),
            previews: Previews::new(blobs.clone()),
            blobs,
            artifact_resolver: Arc::new(RwLock::new(None)),
        }
    }

    pub fn blobs(&self) -> &Arc<dyn BlobStore> {
        &self.blobs
    }

    /// Small copies of stored images.
    pub fn previews(&self) -> &Previews {
        &self.previews
    }

    /// Install the artifact resolver used by `resolve`.
    pub fn install_artifact_resolver(&self, resolver: Arc<dyn AttachmentResolver>) {
        *self.artifact_resolver.write() = Some(resolver);
    }

    /// Remove one upload (`uploads/<file_id>/`), its previews and its materialized copy, best
    /// effort.
    pub async fn delete_upload(&self, file_id: &str) -> Result<()> {
        self.blobs.delete_prefix(&upload_dir(file_id)?).await?;
        self.previews.delete(&PreviewSource::Upload { file_id: file_id.to_string() }).await?;
        let copy = self.workspace.join(MATERIALIZED_DIR).join(file_id);
        match tokio::fs::remove_dir_all(&copy).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(anyhow!(
                "failed to remove the local copy of upload {file_id}: {e}"
            )),
        }
    }

    pub async fn upload(&self, filename: &str, content: Vec<u8>) -> Result<FileRecord> {
        let file_id = uuid::Uuid::new_v4().to_string();
        let key = upload_dir(&file_id)?.join(filename)?;
        let size = content.len() as u64;
        self.blobs.put(&key, Bytes::from(content)).await?;

        Ok(file_record(file_id, filename, size))
    }

    /// [`FileManager::upload`] from a stream. Nothing is kept of one that ends in an error.
    pub async fn upload_stream(&self, filename: &str, body: ByteStream) -> Result<FileRecord> {
        let file_id = uuid::Uuid::new_v4().to_string();
        let key = upload_dir(&file_id)?.join(filename)?;
        match self.blobs.put_stream(&key, body, None).await {
            Ok(meta) => Ok(file_record(file_id, filename, meta.size)),
            Err(e) => {
                // The store keeps no part of the file; this takes the folder it was to be in.
                let _ = self.blobs.delete_prefix(&upload_dir(&file_id)?).await;
                Err(e)
            }
        }
    }

    /// Keep `attachment` as an upload: one that already is an upload stays the one it is, and
    /// anything else is read and stored.
    pub async fn adopt(&self, attachment: &VizierAttachment) -> Result<FileRecord> {
        if let VizierAttachmentContent::Local(path) = &attachment.content {
            let file_id = path.trim_start_matches(UPLOAD_URL);
            let meta = find_upload(self.blobs.as_ref(), file_id).await?;
            return Ok(file_record(file_id.to_string(), meta.key.file_name(), meta.size));
        }
        let (filename, content) = self.resolve(attachment).await?;
        self.upload(&filename, content).await
    }

    pub async fn get(&self, file_id: &str) -> Result<(String, Vec<u8>)> {
        read_upload(self.blobs.as_ref(), file_id).await
    }

    /// The upload's object, for streaming (`/files/{id}`). `None` when there is none.
    pub async fn locate(&self, file_id: &str) -> Result<Option<BlobRef>> {
        match find_upload(self.blobs.as_ref(), file_id).await {
            Ok(meta) => Ok(Some(BlobRef {
                store: self.blobs.clone(),
                meta,
            })),
            Err(_) => Ok(None),
        }
    }

    /// A smaller copy of an uploaded image for a model, `None` when the original goes as it is.
    /// Not being able to make one is no reason to fail the turn.
    pub async fn image_for_model(&self, file_id: &str) -> Option<ModelImage> {
        let meta = find_upload(self.blobs.as_ref(), file_id).await.ok()?;
        let source = PreviewSource::Upload { file_id: file_id.to_string() };
        self.previews.model_copy(&source, &meta).await
    }

    /// Whether upload `file_id` still has its bytes.
    pub async fn exists(&self, file_id: &str) -> bool {
        find_upload(self.blobs.as_ref(), file_id).await.is_ok()
    }

    /// A local filesystem path holding the upload's bytes, for tools that hand a path to a
    /// shell. The bytes are copied out of the blob store into `<workspace>/tmp/session-files/`
    /// (reused while the size matches); the copy is read-only by convention.
    pub async fn path_of(&self, file_id: &str) -> Result<PathBuf> {
        let meta = find_upload(self.blobs.as_ref(), file_id).await?;
        let dir = self.workspace.join(MATERIALIZED_DIR).join(file_id);
        let path = dir.join(meta.key.file_name());
        if let Ok(existing) = tokio::fs::metadata(&path).await
            && existing.is_file()
            && existing.len() == meta.size
        {
            return Ok(tokio::fs::canonicalize(&path).await?);
        }
        let bytes = self
            .blobs
            .get(&meta.key)
            .await?
            .ok_or_else(|| anyhow!("upload {file_id} vanished while being read"))?;
        tokio::fs::create_dir_all(&dir).await?;
        let temp = dir.join(format!(
            ".{}.tmp-{}",
            meta.key.file_name(),
            uuid::Uuid::new_v4()
        ));
        tokio::fs::write(&temp, &bytes).await?;
        if let Err(e) = tokio::fs::rename(&temp, &path).await {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(e.into());
        }
        Ok(tokio::fs::canonicalize(&path).await?)
    }

    pub async fn resolve(&self, attachment: &VizierAttachment) -> Result<(String, Vec<u8>)> {
        match &attachment.content {
            VizierAttachmentContent::Local(path) => {
                let file_id = path.trim_start_matches(UPLOAD_URL);
                let (filename, content) = self.get(file_id).await?;
                Ok((filename, content))
            }
            VizierAttachmentContent::Bytes(b) => Ok((attachment.filename.clone(), b.clone())),
            VizierAttachmentContent::Base64(b) => {
                let content = base64::engine::general_purpose::STANDARD
                    .decode(b)
                    .map_err(|e| anyhow!("Invalid base64: {}", e))?;
                Ok((attachment.filename.clone(), content))
            }
            VizierAttachmentContent::Url(url) => {
                let response = reqwest::get(url).await?;
                let content = response.bytes().await?.to_vec();
                Ok((attachment.filename.clone(), content))
            }
            VizierAttachmentContent::Artifact {
                agent_id,
                artifact_id,
                ..
            } => {
                let resolver = self.artifact_resolver.read().clone();
                let unavailable =
                    || anyhow!("artifact '{}' is no longer available", attachment.filename);
                let resolver = resolver.ok_or_else(unavailable)?;
                let content = resolver
                    .artifact_bytes(agent_id, artifact_id)
                    .await
                    .ok()
                    .flatten()
                    .ok_or_else(unavailable)?;
                Ok((attachment.filename.clone(), content))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::blob::LocalBlobStore;

    fn manager() -> (FileManager, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let blobs = Arc::new(LocalBlobStore::new(dir.path()));
        (FileManager::new(dir.path(), blobs), dir)
    }

    async fn uploads(files: &FileManager) -> usize {
        files.blobs().list(&BlobKey::new("uploads").unwrap()).await.unwrap().len()
    }

    fn attachment(content: VizierAttachmentContent) -> VizierAttachment {
        VizierAttachment { filename: "sent.txt".into(), content }
    }

    #[tokio::test]
    async fn adopting_an_upload_keeps_it_and_anything_else_is_stored() {
        let (files, _dir) = manager();
        let sent = files.upload("notes.txt", b"the notes".to_vec()).await.unwrap();
        let kept = files.adopt(&attachment(VizierAttachmentContent::Local(sent.url.clone()))).await.unwrap();
        assert_eq!((&kept.id, &kept.url, kept.size), (&sent.id, &sent.url, 9));
        assert_eq!(uploads(&files).await, 1);

        let loose = files.adopt(&attachment(VizierAttachmentContent::Bytes(b"loose".to_vec()))).await.unwrap();
        assert_eq!((loose.filename.as_str(), loose.size), ("sent.txt", 5));
        assert_eq!(files.get(&loose.id).await.unwrap().1, b"loose");
        assert_eq!(uploads(&files).await, 2);
    }

    #[tokio::test]
    async fn adopting_an_upload_that_is_gone_or_never_was_fails() {
        let (files, _dir) = manager();
        for url in ["/api/v1/files/gone", "/api/v1/files/../artifacts", ""] {
            assert!(files.adopt(&attachment(VizierAttachmentContent::Local(url.into()))).await.is_err(), "{url}");
        }
    }
}
