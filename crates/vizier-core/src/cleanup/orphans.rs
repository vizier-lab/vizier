//! Uploads nothing uses any more: a file sent and never kept, a recording whose message went.

use std::collections::BTreeMap;

use chrono::Duration;

use crate::dependencies::VizierDependencies;
use crate::storage::blob::BlobKey;
use crate::storage::cleanup::CleanupStorage;
use crate::storage::upload::UploadStorage;
use crate::time::Timestamp;

/// An upload younger than this may still be on its way into a conversation.
pub(crate) const GRACE_HOURS: i64 = 24;

/// One upload: its newest object and its size.
struct Upload {
    modified: Option<Timestamp>,
    size: u64,
}

/// What the sweep found or removed.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Swept {
    pub files: usize,
    pub bytes: u64,
    pub errors: usize,
}

/// Remove (or, with `dry_run`, count) the uploads older than a day that nothing uses. An
/// upload whose age can't be read is kept. Stops at `deadline`, returning `false`.
pub(crate) async fn sweep(
    deps: &VizierDependencies,
    now: Timestamp,
    dry_run: bool,
    deadline: std::time::Instant,
    errors: &mut Vec<String>,
) -> (Swept, bool) {
    let mut swept = Swept::default();
    let prefix = match BlobKey::new("uploads") {
        Ok(prefix) => prefix,
        Err(e) => {
            errors.push(format!("unused uploads: {e}"));
            swept.errors += 1;
            return (swept, true);
        }
    };
    let objects = match deps.blobs.list(&prefix).await {
        Ok(objects) => objects,
        Err(e) => {
            tracing::warn!("cleanup: could not list uploads: {e}");
            errors.push(format!("could not list uploads: {e}"));
            swept.errors += 1;
            return (swept, true);
        }
    };
    let mut uploads: BTreeMap<String, Upload> = BTreeMap::new();
    for object in objects {
        // `uploads/<file_id>/<name>`
        let Some(file_id) = object.key.as_str().split('/').nth(1) else {
            continue;
        };
        let upload = uploads
            .entry(file_id.to_string())
            .or_insert(Upload { modified: object.modified, size: 0 });
        upload.size += object.size;
        upload.modified = match (upload.modified, object.modified) {
            (Some(a), Some(b)) => Some(a.max(b)),
            _ => None,
        };
    }
    let cutoff = now - Duration::hours(GRACE_HOURS);
    for (n, (file_id, upload)) in uploads.into_iter().enumerate() {
        if n % super::candidates::BATCH == 0 {
            tokio::task::yield_now().await;
            if std::time::Instant::now() >= deadline {
                return (swept, false);
            }
        }
        if !upload.modified.is_some_and(|at| at < cutoff) {
            continue;
        }
        match deps.storage.is_upload_referenced(&file_id).await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(e) => {
                tracing::warn!(file_id, "cleanup: could not check whether an upload is used: {e}");
                continue;
            }
        }
        if dry_run {
            swept.files += 1;
            swept.bytes += upload.size;
            continue;
        }
        match deps.file_manager.delete_upload(&file_id).await {
            Ok(()) => {
                tracing::info!(file_id, "cleanup: removed an unused upload");
                if let Err(e) = deps.storage.forget_upload(&file_id).await {
                    tracing::warn!(file_id, "cleanup: could not drop what was known of an upload: {e}");
                }
                swept.files += 1;
                swept.bytes += upload.size;
            }
            Err(e) => {
                tracing::warn!(file_id, "cleanup: could not remove an unused upload: {e}");
                errors.push(format!("upload {file_id}: {e}"));
                swept.errors += 1;
            }
        }
    }
    (swept, true)
}
