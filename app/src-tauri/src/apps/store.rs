//! One account's apps on disk, a folder each: the record, the saved versions, the blobs they
//! share, the kept files and the data.
//!
//! ```text
//! <base>/apps/<account key>/<app id>/{app.json, staged.json, versions/, blobs/, files/, data.sqlite}
//! ```
//!
//! Everything here blocks; callers on the async runtime use `spawn_blocking`.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use vizier_core::ui_pages::limits::MAX_VERSION_BYTES;

use super::{
    APP_ID_PREFIX,
    assets::digest,
    database::{AppDatabase, AppFile, MigrationError},
    epoch_millis,
    limits::{MAX_APP_FILE_BYTES, MAX_FILES_BYTES},
    manifest::{Manifest, Migration},
};

/// A conversation of the app and the agent it is with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppTopic {
    pub agent_id: String,
    pub topic_id: String,
}

/// An app, without its versions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppRecord {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    /// The blob of a picture shown instead of the icon.
    #[serde(default)]
    pub picture: Option<String>,
    /// Whether the person chose the name, so the driver does not replace it on its own. A record
    /// that doesn't say is treated as chosen.
    #[serde(default = "yes")]
    pub name_by_person: bool,
    /// The same for the icon and the picture.
    #[serde(default = "yes")]
    pub icon_by_person: bool,
    pub description: String,
    /// The version the app runs; 0 while it is a draft.
    pub current_version: u32,
    /// The newest version saved; rolling back leaves it.
    pub latest_version: u32,
    /// The agent driving the app, or `None` when it has no driver.
    pub driver: Option<String>,
    /// Its conversations, the one it reopens on first.
    pub topics: Vec<AppTopic>,
    /// The count on the app's rail tile.
    pub badge: Option<i64>,
    /// Whether the driver may change the app's definition.
    pub locked: bool,
    pub locked_at: Option<i64>,
    /// Epoch milliseconds.
    pub created_at: i64,
    pub updated_at: i64,
}

/// One saved version, never edited once written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppVersion {
    pub version: u32,
    pub base_version: Option<u32>,
    /// Hex sha256 of the page HTML, which names its blob.
    pub page_sha256: String,
    pub page_size: u64,
    pub manifest: Manifest,
    /// What the version changed, in the driver's words.
    #[serde(default)]
    pub summary: Option<String>,
    pub saved_at: i64,
}

/// One change to save as a new version.
#[derive(Debug, Clone)]
pub struct Change {
    /// The latest version, which the change was made from; 0 for a draft.
    pub expected_latest: u32,
    /// The page's blob, already stored.
    pub page_sha256: String,
    /// Carries the app's name, icon and description, which the record takes.
    pub manifest: Manifest,
    /// Refuse when the app is locked: true for the driver, false for the owner.
    pub refuse_if_locked: bool,
    pub summary: Option<String>,
}

/// What saving a version did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    Added { version: u32, migrations: Vec<u32> },
    Stale { current: u32, latest: u32 },
    Locked,
    NotFound,
    /// A migration failed or changed an applied one; nothing was saved.
    MigrationFailed(String),
    TooLarge { size: usize, limit: usize },
}

/// One account's apps.
pub struct AppStore {
    root: PathBuf,
    /// Held over every read-then-write, so two writers cannot lose each other's change.
    lock: Mutex<()>,
    /// Held over a whole staging step, which reads and writes through `lock` several times.
    staging: Mutex<()>,
}

fn yes() -> bool {
    true
}

/// What a draft is called until it is named.
pub const UNTITLED: &str = "Untitled app";

/// Whether `id` is a plain app id, so no id can name a path outside the account's folder.
pub fn is_app_id(id: &str) -> bool {
    id.starts_with(APP_ID_PREFIX) && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_plain(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn account_folder(base: &Path, account_key: &str) -> Result<PathBuf> {
    if !is_plain(account_key) {
        bail!("{account_key:?} is not an account key");
    }
    Ok(base.join("apps").join(account_key))
}

/// Delete every app of an account.
pub fn remove_account(base: &Path, account_key: &str) -> Result<()> {
    remove_folder(&account_folder(base, account_key)?)
}

fn remove_folder(folder: &Path) -> Result<()> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e).with_context(|| format!("could not remove {}", folder.display())),
        _ => Ok(()),
    }
}

/// Write beside the target and rename over it, so a stopped process leaves the old file whole.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or_else(|| anyhow!("{} has no folder", path.display()))?;
    fs::create_dir_all(parent).with_context(|| format!("could not create {}", parent.display()))?;
    let temporary = parent.join(format!(".{}.tmp", uuid::Uuid::new_v4().simple()));
    fs::write(&temporary, bytes).with_context(|| format!("could not write {}", temporary.display()))?;
    fs::rename(&temporary, path).with_context(|| format!("could not replace {}", path.display()))
}

pub(super) fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("could not read {}", path.display())),
    }
}

pub(super) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    read_optional(path)?
        .map(|bytes| serde_json::from_slice(&bytes).with_context(|| format!("{} is unreadable", path.display())))
        .transpose()
}

pub(super) fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(value)?)
}

impl AppStore {
    /// The apps of `account_key` under the app's data folder.
    pub fn open(base: &Path, account_key: &str) -> Result<Self> {
        let root = account_folder(base, account_key)?;
        // What an import left half built when the app was stopped. A store is opened once per
        // account, so none is being built now.
        for entry in fs::read_dir(&root).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(super::bundle::BUILDING)
                && let Err(e) = remove_folder(&entry.path())
            {
                tracing::warn!("a half imported app could not be removed: {e:#}");
            }
        }
        Ok(Self {
            root,
            lock: Mutex::new(()),
            staging: Mutex::new(()),
        })
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub(super) fn guard(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn staging_guard(&self) -> MutexGuard<'_, ()> {
        self.staging.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn folder(&self, app_id: &str) -> Result<PathBuf> {
        if !is_app_id(app_id) {
            bail!("{app_id:?} is not an app id");
        }
        Ok(self.root.join(app_id))
    }

    /// A draft app with nothing built yet. An empty name leaves the driver free to give one.
    pub fn create(&self, name: &str, icon: Option<&str>, driver: Option<&str>) -> Result<AppRecord> {
        let now = epoch_millis();
        let app = AppRecord {
            id: format!("{APP_ID_PREFIX}{}", uuid::Uuid::new_v4().simple()),
            name: if name.is_empty() { UNTITLED } else { name }.to_string(),
            icon: icon.map(str::to_string),
            picture: None,
            name_by_person: !name.is_empty(),
            icon_by_person: icon.is_some(),
            description: String::new(),
            current_version: 0,
            latest_version: 0,
            driver: driver.map(str::to_string),
            topics: vec![],
            badge: None,
            locked: false,
            locked_at: None,
            created_at: now,
            updated_at: now,
        };
        write_json(&self.folder(&app.id)?.join("app.json"), &app)?;
        Ok(app)
    }

    pub fn get(&self, app_id: &str) -> Result<Option<AppRecord>> {
        if !is_app_id(app_id) {
            return Ok(None);
        }
        read_json(&self.folder(app_id)?.join("app.json"))
    }

    /// The account's apps, oldest first. An unreadable one is logged and left out.
    pub fn list(&self) -> Result<Vec<AppRecord>> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e).with_context(|| format!("could not read {}", self.root.display())),
        };
        let mut apps: Vec<AppRecord> = entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter_map(|id| {
                self.get(&id).unwrap_or_else(|e| {
                    tracing::warn!("an app could not be read: {e:#}");
                    None
                })
            })
            .collect();
        apps.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        Ok(apps)
    }

    /// Change the record; `None` when there is no such app.
    pub fn update(&self, app_id: &str, change: impl FnOnce(&mut AppRecord)) -> Result<Option<AppRecord>> {
        let _guard = self.guard();
        let Some(mut app) = self.get(app_id)? else {
            return Ok(None);
        };
        change(&mut app);
        app.updated_at = epoch_millis();
        write_json(&self.folder(app_id)?.join("app.json"), &app)?;
        Ok(Some(app))
    }

    /// Delete the app with its versions, data and files; `false` when there was none.
    pub fn remove(&self, app_id: &str) -> Result<bool> {
        let _guard = self.guard();
        let Some(app) = self.get(app_id)? else {
            return Ok(false);
        };
        // Its name stays for the conversations that outlive it.
        let path = self.root.join("removed.json");
        let mut removed: BTreeMap<String, String> = read_json(&path)?.unwrap_or_default();
        removed.insert(app.id, app.name);
        write_json(&path, &removed)?;
        remove_folder(&self.folder(app_id)?)?;
        Ok(true)
    }

    pub fn rail(&self) -> Result<Option<Value>> {
        read_json(&self.root.join("rail.json"))
    }

    pub fn save_rail(&self, entries: &Value) -> Result<()> {
        let _held = self.guard();
        write_json(&self.root.join("rail.json"), entries)
    }

    /// What a removed app was called.
    pub fn removed_name(&self, app_id: &str) -> Result<Option<String>> {
        let removed: Option<BTreeMap<String, String>> = read_json(&self.root.join("removed.json"))?;
        Ok(removed.and_then(|mut names| names.remove(app_id)))
    }

    pub fn database(&self, app_id: &str) -> Result<AppDatabase> {
        Ok(AppDatabase::at(&self.folder(app_id)?))
    }

    /// Store `bytes` as a page or a file of a version; equal bytes are kept once.
    pub fn put_blob(&self, app_id: &str, bytes: &[u8]) -> Result<String> {
        let sha256 = digest(bytes);
        let path = self.folder(app_id)?.join("blobs").join(&sha256);
        if !path.exists() {
            write_atomic(&path, bytes)?;
        }
        Ok(sha256)
    }

    pub fn blob(&self, app_id: &str, sha256: &str) -> Result<Option<Vec<u8>>> {
        if !is_plain(sha256) {
            return Ok(None);
        }
        read_optional(&self.folder(app_id)?.join("blobs").join(sha256))
    }

    pub fn version(&self, app_id: &str, version: u32) -> Result<Option<AppVersion>> {
        read_json(&self.folder(app_id)?.join("versions").join(format!("{version}.json")))
    }

    /// The migrations the database has run: the latest version's.
    pub fn applied_migrations(&self, app: &AppRecord) -> Result<Vec<Migration>> {
        Ok(self
            .version(&app.id, app.latest_version)?
            .map(|version| version.manifest.migrations)
            .unwrap_or_default())
    }

    /// Run another saved version; `false` when the app or version is missing. The data is never
    /// touched.
    pub fn run_version(&self, app_id: &str, version: u32) -> Result<bool> {
        if self.version(app_id, version)?.is_none() {
            return Ok(false);
        }
        Ok(self.update(app_id, |app| app.current_version = version)?.is_some())
    }

    /// Save `change` as the next version and run it. The new migrations are applied in an open
    /// transaction that is kept only once the version is written, so a failed save leaves the
    /// database as it was.
    pub fn save(&self, app_id: &str, change: Change) -> Result<Saved> {
        let _guard = self.guard();
        let Some(mut app) = self.get(app_id)? else {
            return Ok(Saved::NotFound);
        };
        if change.refuse_if_locked && app.locked {
            return Ok(Saved::Locked);
        }
        if app.latest_version != change.expected_latest {
            return Ok(Saved::Stale {
                current: app.current_version,
                latest: app.latest_version,
            });
        }
        let page = self
            .blob(app_id, &change.page_sha256)?
            .ok_or_else(|| anyhow!("the page of app {app_id} is missing"))?;
        if page.len() > MAX_VERSION_BYTES {
            return Ok(Saved::TooLarge {
                size: page.len(),
                limit: MAX_VERSION_BYTES,
            });
        }
        let version = app.latest_version + 1;
        let pending = match self.database(app_id)?.begin_migration(&change.manifest.migrations, version) {
            Ok(pending) => pending,
            Err(MigrationError::Other(e)) => return Err(e),
            Err(e) => return Ok(Saved::MigrationFailed(e.to_string())),
        };
        let folder = self.folder(app_id)?;
        let now = epoch_millis();
        write_json(
            &folder.join("versions").join(format!("{version}.json")),
            &AppVersion {
                version,
                base_version: (change.expected_latest > 0).then_some(change.expected_latest),
                page_sha256: change.page_sha256,
                page_size: page.len() as u64,
                manifest: change.manifest.clone(),
                summary: change.summary,
                saved_at: now,
            },
        )?;
        app.name = change.manifest.name;
        app.icon = change.manifest.icon;
        if app.icon.is_some() {
            app.picture = None;
        }
        app.description = change.manifest.description;
        app.current_version = version;
        app.latest_version = version;
        app.updated_at = now;
        write_json(&folder.join("app.json"), &app)?;
        let migrations = pending.applied.clone();
        // Should this fail, the next save applies the same migrations: what is applied is read
        // from the database itself.
        pending.commit()?;
        Ok(Saved::Added { version, migrations })
    }

    /// Keep a file with the app; `None` when it, or the app's files together, would be too large.
    pub fn keep_file(&self, app_id: &str, name: &str, media_type: &str, bytes: &[u8], origin: &str) -> Result<Option<AppFile>> {
        let _guard = self.guard();
        let database = self.database(app_id)?;
        let kept: u64 = database.files()?.iter().map(|file| file.size).sum();
        let size = bytes.len() as u64;
        if size > MAX_APP_FILE_BYTES || kept + size > MAX_FILES_BYTES {
            return Ok(None);
        }
        let file = AppFile {
            id: uuid::Uuid::new_v4().simple().to_string(),
            name: name.to_string(),
            media_type: media_type.to_string(),
            size,
            origin: origin.to_string(),
            created_at: epoch_millis(),
        };
        write_atomic(&self.folder(app_id)?.join("files").join(&file.id), bytes)?;
        database.insert_file(&file)?;
        Ok(Some(file))
    }

    pub fn file_bytes(&self, app_id: &str, file_id: &str) -> Result<Option<Vec<u8>>> {
        if !is_plain(file_id) {
            return Ok(None);
        }
        read_optional(&self.folder(app_id)?.join("files").join(file_id))
    }

    pub fn delete_file(&self, app_id: &str, file_id: &str) -> Result<bool> {
        let _guard = self.guard();
        if !is_plain(file_id) || !self.database(app_id)?.delete_file(file_id)? {
            return Ok(false);
        }
        let path = self.folder(app_id)?.join("files").join(file_id);
        if let Err(e) = fs::remove_file(&path) {
            tracing::warn!("could not remove {}: {e}", path.display());
        }
        Ok(true)
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
