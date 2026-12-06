//! The driver's staged change and the files of a version. Small tools stage one change each
//! into the app's one staged change (`app_staged`); `app_save` turns it into one version
//! through [`Apps::save`]. Bytes are written to the blob store when they are staged, by hash,
//! so a save only records which blobs the version holds.

use std::collections::BTreeMap;

use anyhow::{Context, Result, anyhow};
use bytes::Bytes;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    Apps, Change,
    assets::{AssetRef, PAGE_PATH, digest, media_type},
    manifest::Manifest,
    service::{app_prefix, page_key},
};
use crate::storage::{
    app::{AppDetails, AppRecord, AppStorage, StagedRecord},
    blob::{BlobKey, BlobRef},
};

/// Where a file's bytes live; equal bytes are stored once per app.
pub fn asset_key(app_id: &str, sha256: &str) -> Result<BlobKey> {
    app_prefix(app_id)?.join("assets")?.join(sha256)
}

/// What a version, or a staged change, is made of: its page and its manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// `None` only for a draft with no page yet.
    pub page_sha256: Option<String>,
    pub manifest: Manifest,
}

/// The name, icon and description the driver staged.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StagedDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl StagedDetails {
    fn is_empty(&self) -> bool {
        self.name.is_none() && self.icon.is_none() && self.description.is_none()
    }
}

/// The app's one staged change.
#[derive(Debug, Clone, PartialEq)]
pub struct Staged {
    /// The latest version when staging began; 0 for a draft.
    pub base_version: u32,
    pub snapshot: Snapshot,
    pub details: StagedDetails,
}

/// One file of a version as the driver sees it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileEntry {
    pub path: String,
    pub media_type: String,
    pub size: u64,
}

/// A file's bytes and where they came from.
pub struct FileBytes {
    pub media_type: String,
    pub bytes: Bytes,
}

impl Apps {
    /// The page and manifest of saved `version`; the draft's for 0.
    pub async fn version_files(&self, app: &AppRecord, version: u32) -> Result<Option<Snapshot>> {
        if version == 0 {
            return Ok(self.manifest(app, 0).await?.map(|manifest| Snapshot {
                page_sha256: None,
                manifest,
            }));
        }
        let Some(record) = self.storage().get_app_version(&app.id, version).await? else {
            return Ok(None);
        };
        let manifest = serde_json::from_str(&record.manifest)
            .with_context(|| format!("app {} v{version} has an unreadable manifest", app.id))?;
        Ok(Some(Snapshot {
            page_sha256: Some(record.page_sha256),
            manifest,
        }))
    }

    /// The app's staged change, if there is one.
    pub async fn staged(&self, app: &AppRecord) -> Result<Option<Staged>> {
        let Some(record) = self.storage().get_staged(&app.id).await? else {
            return Ok(None);
        };
        Ok(Some(Staged {
            base_version: record.base_version,
            snapshot: Snapshot {
                page_sha256: record.page_sha256,
                manifest: serde_json::from_str(&record.manifest)
                    .with_context(|| format!("app {} has an unreadable staged manifest", app.id))?,
            },
            details: serde_json::from_str(&record.details).unwrap_or_default(),
        }))
    }

    /// The staged change, or a new one that starts as a copy of the latest version.
    pub async fn stage_base(&self, app: &AppRecord) -> Result<Staged> {
        if let Some(staged) = self.staged(app).await? {
            return Ok(staged);
        }
        let snapshot = self
            .version_files(app, app.latest_version)
            .await?
            .ok_or_else(|| anyhow!("the latest version of app {} is missing", app.id))?;
        Ok(Staged {
            base_version: app.latest_version,
            snapshot,
            details: StagedDetails::default(),
        })
    }

    pub async fn put_staged(&self, app_id: &str, staged: &Staged) -> Result<()> {
        self.storage()
            .put_staged(&StagedRecord {
                app_id: app_id.to_string(),
                base_version: staged.base_version,
                page_sha256: staged.snapshot.page_sha256.clone(),
                manifest: serde_json::to_string(&staged.snapshot.manifest)?,
                details: serde_json::to_string(&staged.details)?,
                updated_at: crate::time::now().timestamp_millis(),
            })
            .await
    }

    pub async fn discard_staged(&self, app_id: &str) -> Result<bool> {
        self.storage().clear_staged(app_id).await
    }

    /// The page's text by its blob.
    pub async fn page_text(&self, app_id: &str, sha256: &str) -> Result<Option<String>> {
        match self.blobs().get(&page_key(app_id, sha256)?).await? {
            Some(bytes) => Ok(Some(
                String::from_utf8(bytes.to_vec()).map_err(|_| anyhow!("a page of app {app_id} is not UTF-8"))?,
            )),
            None => Ok(None),
        }
    }

    /// Store `text` as a page; its blob's hash.
    pub async fn put_page(&self, app_id: &str, text: &str) -> Result<String> {
        let sha256 = digest(text.as_bytes());
        let key = page_key(app_id, &sha256)?;
        if self.blobs().head(&key).await?.is_none() {
            self.blobs().put(&key, Bytes::copy_from_slice(text.as_bytes())).await?;
        }
        Ok(sha256)
    }

    /// Store `bytes` as the file at `path`.
    pub async fn put_asset(&self, app_id: &str, path: &str, bytes: Bytes) -> Result<AssetRef> {
        let sha256 = digest(&bytes);
        let key = asset_key(app_id, &sha256)?;
        let size = bytes.len() as u64;
        if self.blobs().head(&key).await?.is_none() {
            self.blobs().put(&key, bytes).await?;
        }
        Ok(AssetRef {
            sha256,
            media_type: media_type(path),
            size,
        })
    }

    /// Copy `source` to the file at `path`, streaming it twice (to hash it, then to store it)
    /// so a large file never sits in memory.
    pub async fn copy_asset(&self, app_id: &str, path: &str, source: &BlobRef) -> Result<AssetRef> {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        let mut size = 0u64;
        if source.meta.size > 0 {
            let mut stream = source
                .open(None)
                .await?
                .ok_or_else(|| anyhow!("the file to copy is gone"))?;
            while let Some(chunk) = stream.next().await {
                let chunk = chunk?;
                size += chunk.len() as u64;
                hasher.update(&chunk);
            }
        }
        let sha256: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let key = asset_key(app_id, &sha256)?;
        if self.blobs().head(&key).await?.is_none() {
            if size == 0 {
                self.blobs().put(&key, Bytes::new()).await?;
            } else {
                let stream = source
                    .open(None)
                    .await?
                    .ok_or_else(|| anyhow!("the file to copy is gone"))?;
                self.blobs().put_stream(&key, stream, Some(size)).await?;
            }
        }
        Ok(AssetRef {
            sha256,
            media_type: media_type(path),
            size,
        })
    }

    /// Every file of `snapshot`, the page first.
    pub async fn list_files(&self, app_id: &str, snapshot: &Snapshot) -> Result<Vec<FileEntry>> {
        let mut files = vec![];
        if let Some(sha) = &snapshot.page_sha256 {
            let size = self
                .blobs()
                .head(&page_key(app_id, sha)?)
                .await?
                .map_or(0, |meta| meta.size);
            files.push(FileEntry {
                path: PAGE_PATH.into(),
                media_type: media_type(PAGE_PATH),
                size,
            });
        }
        files.extend(snapshot.manifest.assets.iter().map(|(path, file)| FileEntry {
            path: path.clone(),
            media_type: file.media_type.clone(),
            size: file.size,
        }));
        Ok(files)
    }

    /// The blob of one file of `snapshot`, for streaming.
    pub async fn file_blob(&self, app_id: &str, snapshot: &Snapshot, path: &str) -> Result<Option<(BlobRef, String)>> {
        let (key, media) = if path == PAGE_PATH {
            let Some(sha) = &snapshot.page_sha256 else {
                return Ok(None);
            };
            (page_key(app_id, sha)?, media_type(PAGE_PATH))
        } else {
            let Some(file) = snapshot.manifest.assets.get(path) else {
                return Ok(None);
            };
            (asset_key(app_id, &file.sha256)?, file.media_type.clone())
        };
        Ok(self.blobs().head(&key).await?.map(|meta| {
            (
                BlobRef {
                    store: self.blobs().clone(),
                    meta,
                },
                media,
            )
        }))
    }

    /// One file of `snapshot` with its bytes.
    pub async fn read_file(&self, app_id: &str, snapshot: &Snapshot, path: &str) -> Result<Option<FileBytes>> {
        let Some((blob, media_type)) = self.file_blob(app_id, snapshot, path).await? else {
            return Ok(None);
        };
        Ok(self.blobs().get(&blob.meta.key).await?.map(|bytes| FileBytes { media_type, bytes }))
    }

    /// What saving `staged` would change, against the version it builds on.
    pub async fn staged_summary(&self, app: &AppRecord, staged: &Staged) -> Result<Value> {
        let base = self
            .version_files(app, staged.base_version)
            .await?
            .unwrap_or(Snapshot {
                page_sha256: None,
                manifest: Manifest::draft(),
            });
        Ok(summary(&base, staged))
    }

    /// The version `staged` saves as, with `origin` recorded; `None` for a draft with no page.
    pub async fn staged_change(&self, app: &AppRecord, staged: &Staged, origin: String) -> Result<Option<Change>> {
        let Some(sha) = &staged.snapshot.page_sha256 else {
            return Ok(None);
        };
        let page = self
            .page_text(&app.id, sha)
            .await?
            .ok_or_else(|| anyhow!("the staged page of app {} is missing", app.id))?;
        Ok(Some(Change {
            expected_latest: staged.base_version,
            page,
            manifest: effective_manifest(app, staged),
            details: AppDetails {
                name: staged.details.name.clone(),
                icon: staged.details.icon.clone(),
                description: staged.details.description.clone(),
            },
            origin,
            refuse_if_locked: true,
            from_staged: true,
        }))
    }
}

/// The staged manifest with the name, icon and description the version will carry. The app's
/// row holds them, so a rename by the person is not undone by a change staged before it.
pub fn effective_manifest(app: &AppRecord, staged: &Staged) -> Manifest {
    let mut manifest = staged.snapshot.manifest.clone();
    manifest.name = staged.details.name.clone().unwrap_or_else(|| app.name.clone());
    manifest.icon = staged.details.icon.clone().or_else(|| app.icon.clone());
    manifest.description = staged
        .details
        .description
        .clone()
        .unwrap_or_else(|| app.description.clone());
    manifest
}

/// The files of `snapshot` by path, each with what names its bytes.
fn file_map(snapshot: &Snapshot) -> BTreeMap<String, String> {
    let mut files: BTreeMap<String, String> = snapshot
        .manifest
        .assets
        .iter()
        .map(|(path, file)| (path.clone(), file.sha256.clone()))
        .collect();
    if let Some(sha) = &snapshot.page_sha256 {
        files.insert(PAGE_PATH.into(), sha.clone());
    }
    files
}

/// Which files differ from `base` to `next`.
pub fn files_changed(base: &Snapshot, next: &Snapshot) -> Value {
    let (before, after) = (file_map(base), file_map(next));
    let added: Vec<&String> = after.keys().filter(|p| !before.contains_key(*p)).collect();
    let removed: Vec<&String> = before.keys().filter(|p| !after.contains_key(*p)).collect();
    let changed: Vec<&String> = after
        .iter()
        .filter(|(p, sha)| before.get(*p).is_some_and(|old| old != *sha))
        .map(|(p, _)| p)
        .collect();
    json!({ "added": added, "changed": changed, "removed": removed })
}

/// What a staged change would do to `base`.
pub fn summary(base: &Snapshot, staged: &Staged) -> Value {
    let (old, new) = (&base.manifest, &staged.snapshot.manifest);
    let differs = |a: Value, b: Value| a != b;
    let mut parts = vec![];
    if differs(json!(old.functions), json!(new.functions)) {
        parts.push("functions");
    }
    if old.page_callable != new.page_callable {
        parts.push("page_callable");
    }
    if differs(json!(old.schedules), json!(new.schedules)) {
        parts.push("schedules");
    }
    if differs(json!(old.tools), json!(new.tools)) {
        parts.push("tools");
    }
    if differs(json!(old.requires), json!(new.requires)) {
        parts.push("requires");
    }
    let mut details = vec![];
    if staged.details.name.is_some() {
        details.push("name");
    }
    if staged.details.icon.is_some() {
        details.push("icon");
    }
    if staged.details.description.is_some() {
        details.push("description");
    }
    json!({
        "files": files_changed(base, &staged.snapshot),
        "manifest": parts,
        "migrations": new.migrations.len().saturating_sub(old.migrations.len()),
        "details": details,
    })
}

/// The `## App state` line for a staged change: what it would do, in a few words.
pub fn staged_line(base_version: u32, summary: &Value) -> String {
    let count = |key: &str| summary["files"][key].as_array().map_or(0, Vec::len);
    let mut parts = vec![];
    let files: Vec<String> = [("added", count("added")), ("changed", count("changed")), ("removed", count("removed"))]
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(what, n)| format!("{n} {what}"))
        .collect();
    if !files.is_empty() {
        let noun = if files.len() == 1 && files[0].starts_with("1 ") { "file" } else { "files" };
        parts.push(format!("{noun} {}", files.join(", ")));
    }
    if let Some(manifest) = summary["manifest"].as_array().filter(|m| !m.is_empty()) {
        parts.push(manifest.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "));
    }
    match summary["migrations"].as_u64().unwrap_or(0) {
        0 => {}
        1 => parts.push("1 migration".into()),
        n => parts.push(format!("{n} migrations")),
    }
    if let Some(details) = summary["details"].as_array().filter(|d| !d.is_empty()) {
        parts.push(details.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "));
    }
    let what = if parts.is_empty() { "nothing yet".to_string() } else { parts.join("; ") };
    format!("staged on v{base_version}: {what}. Nothing is saved until app_save.")
}

/// Whether a staged change changes nothing.
pub fn is_empty(base: &Snapshot, staged: &Staged) -> bool {
    base.page_sha256 == staged.snapshot.page_sha256
        && staged.details.is_empty()
        && json!(base.manifest) == json!(staged.snapshot.manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(page: Option<&str>, files: &[(&str, &str)]) -> Snapshot {
        let mut manifest = Manifest::draft();
        for (path, sha) in files {
            manifest.assets.insert(
                path.to_string(),
                AssetRef {
                    sha256: sha.to_string(),
                    media_type: media_type(path),
                    size: 1,
                },
            );
        }
        Snapshot {
            page_sha256: page.map(str::to_string),
            manifest,
        }
    }

    #[test]
    fn files_changed_names_added_changed_and_removed() {
        let base = snapshot(Some("p1"), &[("a.js", "1"), ("b.js", "2")]);
        let next = snapshot(Some("p2"), &[("a.js", "1"), ("b.js", "3"), ("c.js", "4")]);
        assert_eq!(
            files_changed(&base, &next),
            json!({ "added": ["c.js"], "changed": ["b.js", "index.html"], "removed": [] })
        );
        let fewer = snapshot(Some("p1"), &[("a.js", "1")]);
        assert_eq!(files_changed(&base, &fewer)["removed"], json!(["b.js"]));
    }

    #[test]
    fn a_draft_page_is_added() {
        let base = snapshot(None, &[]);
        let next = snapshot(Some("p"), &[]);
        assert_eq!(files_changed(&base, &next)["added"], json!(["index.html"]));
    }

    #[test]
    fn summary_counts_parts_migrations_and_details() {
        let base = snapshot(Some("p"), &[]);
        let mut next = Staged {
            base_version: 1,
            snapshot: base.clone(),
            details: StagedDetails::default(),
        };
        assert!(is_empty(&base, &next));
        next.snapshot.manifest.page_callable.push("f".into());
        next.snapshot.manifest.migrations.push(crate::apps::manifest::Migration {
            seq: 1,
            sql: "CREATE TABLE t (x)".into(),
        });
        next.details.name = Some("New".into());
        let summary = summary(&base, &next);
        assert_eq!(summary["manifest"], json!(["page_callable"]));
        assert_eq!(summary["migrations"], json!(1));
        assert_eq!(summary["details"], json!(["name"]));
        assert!(!is_empty(&base, &next));
    }
}
