//! An app as one file (`.vzapp`): a zip of its description, the blobs of the version it runs and,
//! when asked for, its data and kept files.
//!
//! ```text
//! vizier-app.json    blobs/<sha256>    data.sqlite    files/<id>
//! ```
//!
//! A file from somewhere else is taken in whole or not at all: it is built beside the apps and
//! given its name only once everything in it has passed.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, anyhow};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use vizier_core::ui_pages::limits::MAX_VERSION_BYTES;
use zip::{CompressionMethod, ZipArchive, ZipWriter, result::ZipError, write::SimpleFileOptions};

use super::{
    APP_ID_PREFIX,
    assets::digest,
    database::{AppDatabase, AppFile},
    epoch_millis,
    limits::*,
    manifest::{self, MANIFEST_VERSION, Manifest},
    store::{AppRecord, AppStore, AppVersion, write_atomic, write_json},
};

/// The shape of file this build writes and reads.
const FORMAT: u32 = 1;
const HEADER: &str = "vizier-app.json";
const DATABASE: &str = "data.sqlite";
/// What a folder an app is being built in is named with; never an app id.
pub const BUILDING: &str = ".import-";

/// Why an app file was not written or taken in.
#[derive(Debug)]
pub enum BundleError {
    /// In words for the person; nothing was changed.
    Refused(String),
    Other(anyhow::Error),
}

impl std::fmt::Display for BundleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(why) => f.write_str(why),
            Self::Other(e) => write!(f, "{e:#}"),
        }
    }
}

// Not an `Error` itself, so that every other error converts into it.
impl<E: Into<anyhow::Error>> From<E> for BundleError {
    fn from(error: E) -> Self {
        Self::Other(error.into())
    }
}

type Result<T> = std::result::Result<T, BundleError>;

fn refused<T>(why: impl Into<String>) -> Result<T> {
    Err(BundleError::Refused(why.into()))
}

const DAMAGED: &str = "the file is damaged, or was changed after it was exported";

/// A zip that cannot be read says nothing useful to the person.
fn damaged<E>(_: E) -> BundleError {
    BundleError::Refused(DAMAGED.into())
}

fn entry_names<R: std::io::Read + std::io::Seek>(zip: &ZipArchive<R>) -> Result<Vec<String>> {
    zip.file_names()
        .map(|name| name.map(|n| n.into_owned()).map_err(damaged))
        .collect()
}

/// What the data in a file comes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataSize {
    pub rows: u64,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct Header {
    format: u32,
    vizier_version: String,
    exported_at: i64,
    name: String,
    #[serde(default)]
    description: String,
    icon: Option<String>,
    /// The blob of the app's picture.
    picture: Option<String>,
    page_sha256: String,
    manifest: Manifest,
    data: Option<DataSize>,
}

/// What an export would hold.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub filename: String,
    pub rows: u64,
    pub files: u64,
    pub bytes_without_data: u64,
    pub bytes_with_data: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PreviewTool {
    pub name: String,
    pub description: String,
}

/// What a file holds, shown before anything of it is run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preview {
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    /// A `data:` URL.
    pub picture: Option<String>,
    pub tools: Vec<PreviewTool>,
    pub data: Option<DataSize>,
    pub vizier_version: String,
}

/// The name an app's file is saved under.
pub fn filename(name: &str) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    format!("{}.vzapp", if slug.is_empty() { "app" } else { slug })
}

/// The picture of an app as the window shows it.
pub fn picture_url(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

pub(super) fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

fn is_sha256(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_file_id(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The app's running version, with the record and the latest version's migrations, which are
/// what its database has run.
struct Running {
    app: AppRecord,
    version: AppVersion,
    manifest: Manifest,
}

impl AppStore {
    fn running(&self, app_id: &str) -> Result<Running> {
        let Some(app) = self.get(app_id)? else {
            return refused("the app is gone");
        };
        let Some(version) = self.version(app_id, app.current_version)? else {
            return refused("the app has nothing saved yet");
        };
        let mut manifest = version.manifest.clone();
        manifest.migrations = self.applied_migrations(&app)?;
        manifest.name = app.name.clone();
        manifest.icon = app.icon.clone();
        manifest.description = app.description.clone();
        Ok(Running { app, version, manifest })
    }

    /// The blobs a file of this version carries, each once.
    fn carried(running: &Running) -> BTreeSet<String> {
        let mut blobs: BTreeSet<String> = running.manifest.assets.values().map(|a| a.sha256.clone()).collect();
        blobs.insert(running.version.page_sha256.clone());
        blobs.extend(running.app.picture.clone());
        blobs
    }

    pub fn export_summary(&self, app_id: &str) -> Result<Summary> {
        let running = self.running(app_id)?;
        let mut without = 0;
        for sha256 in Self::carried(&running) {
            without += fs::metadata(self.folder(app_id)?.join("blobs").join(sha256))?.len();
        }
        let database = self.database(app_id)?;
        let files = database.files()?;
        let rows = database.tables()?.iter().map(|t| t.rows).sum();
        let data: u64 = database.size() + files.iter().map(|f| f.size).sum::<u64>();
        Ok(Summary {
            filename: filename(&running.app.name),
            rows,
            files: files.len() as u64,
            bytes_without_data: without,
            bytes_with_data: without + data,
        })
    }

    /// Write the running version of an app to `dest`, replacing what is there only once the file
    /// is whole, and not at all when `cancelled` is set by then.
    pub fn export(&self, app_id: &str, with_data: bool, dest: &Path, cancelled: &AtomicBool) -> Result<()> {
        let running = self.running(app_id)?;
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let partial = dest.with_file_name(format!(".{name}.{}.part", uuid::Uuid::new_v4().simple()));
        let snapshot = self
            .folder(app_id)?
            .join(format!(".export-{}.sqlite", uuid::Uuid::new_v4().simple()));
        let written = self
            .write_bundle(&running, with_data.then_some(&snapshot), &partial)
            .and_then(|()| {
                if cancelled.load(Ordering::Acquire) {
                    return refused("the export was cancelled");
                }
                fs::rename(&partial, dest).map_err(Into::into)
            });
        let _ = fs::remove_file(&snapshot);
        if written.is_err() {
            let _ = fs::remove_file(&partial);
        }
        written
    }

    fn write_bundle(&self, running: &Running, snapshot: Option<&PathBuf>, to: &Path) -> Result<()> {
        let app_id = &running.app.id;
        // Held so that no kept file comes or goes between the list of them and their bytes.
        let _guard = self.guard();
        let mut data = None;
        let mut files: Vec<AppFile> = vec![];
        if let Some(snapshot) = snapshot {
            let database = self.database(app_id)?;
            database.snapshot_to(snapshot)?;
            files = database.files()?;
            data = Some(DataSize {
                rows: database.tables()?.iter().map(|t| t.rows).sum(),
                files: files.len() as u64,
                bytes: fs::metadata(snapshot)?.len() + files.iter().map(|f| f.size).sum::<u64>(),
            });
        }
        let header = Header {
            format: FORMAT,
            vizier_version: env!("CARGO_PKG_VERSION").into(),
            exported_at: epoch_millis(),
            name: running.app.name.clone(),
            description: running.app.description.clone(),
            icon: running.app.icon.clone(),
            picture: running.app.picture.clone(),
            page_sha256: running.version.page_sha256.clone(),
            manifest: running.manifest.clone(),
            data,
        };
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut zip = ZipWriter::new(fs::File::create(to)?);
        zip.start_file(HEADER, options)?;
        zip.write_all(&serde_json::to_vec_pretty(&header)?)?;
        for sha256 in Self::carried(running) {
            let bytes = self
                .blob(app_id, &sha256)?
                .ok_or_else(|| anyhow!("a file of the app is missing"))?;
            zip.start_file(format!("blobs/{sha256}"), options)?;
            zip.write_all(&bytes)?;
        }
        if let Some(snapshot) = snapshot {
            zip.start_file(DATABASE, options)?;
            io::copy(&mut fs::File::open(snapshot)?, &mut zip)?;
            for file in &files {
                let bytes = self
                    .file_bytes(app_id, &file.id)?
                    .ok_or_else(|| anyhow!("the kept file {} is missing", file.name))?;
                zip.start_file(format!("files/{}", file.id), options)?;
                zip.write_all(&bytes)?;
            }
        }
        zip.finish()?.sync_all()?;
        Ok(())
    }

    /// A second app from this one's running version, with the same driver and, if asked, a copy
    /// of its data and kept files. Nothing is shared between the two.
    pub fn duplicate(&self, app_id: &str, name: &str, with_data: bool) -> Result<AppRecord> {
        let running = self.running(app_id)?;
        let mut manifest = running.manifest.clone();
        manifest.name = name.to_string();
        self.add(|folder, id| {
            let _guard = self.guard();
            for sha256 in Self::carried(&running) {
                let bytes = self
                    .blob(app_id, &sha256)?
                    .ok_or_else(|| anyhow!("a file of the app is missing"))?;
                write_atomic(&folder.join("blobs").join(&sha256), &bytes)?;
            }
            let database = AppDatabase::at(folder);
            if with_data {
                let source = self.database(app_id)?;
                source.snapshot_to(database.path())?;
                let kept = folder.join("files");
                fs::create_dir_all(&kept)?;
                for file in source.files()? {
                    let bytes = self
                        .file_bytes(app_id, &file.id)?
                        .ok_or_else(|| anyhow!("the kept file {} is missing", file.name))?;
                    write_atomic(&kept.join(&file.id), &bytes)?;
                }
            } else {
                migrate_empty(&database, &manifest)?;
            }
            let page_size = fs::metadata(folder.join("blobs").join(&running.version.page_sha256))?.len();
            let app = AppRecord {
                name: name.to_string(),
                driver: running.app.driver.clone(),
                ..fresh(id, &running.app)
            };
            first_version(
                folder,
                &app,
                running.version.page_sha256.clone(),
                page_size,
                manifest.clone(),
            )?;
            Ok(app)
        })
    }

    /// Make a new app in a folder of its own, which takes its place only once `build` is done.
    fn add(&self, build: impl FnOnce(&Path, &str) -> Result<AppRecord>) -> Result<AppRecord> {
        let id = format!("{APP_ID_PREFIX}{}", uuid::Uuid::new_v4().simple());
        let building = self.root().join(format!("{BUILDING}{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&building)?;
        let built = build(&building, &id).and_then(|app| {
            let _guard = self.guard();
            fs::rename(&building, self.folder(&id)?).context("the app could not be added")?;
            Ok(app)
        });
        if built.is_err()
            && let Err(e) = fs::remove_dir_all(&building)
        {
            tracing::warn!("a half made app could not be removed: {e}");
        }
        built
    }

    /// Add the app in the file at `path` as a new one, driven by `driver`.
    pub fn add_from(&self, path: &Path, driver: Option<&str>) -> Result<AppRecord> {
        self.add(|folder, id| build(path, folder, id, driver))
    }
}

/// An opened app file that has passed every check that needs nothing run.
struct Checked {
    zip: ZipArchive<fs::File>,
    header: Header,
    /// The kept files in it, by id, with their size.
    files: BTreeMap<String, u64>,
}

/// Counts what has been unpacked, over every entry.
struct Unpacked(u64);

impl Unpacked {
    /// Copy one entry, of at most `limit` bytes, and say how long it was and what it hashes to.
    /// The size the zip claims is not believed.
    fn copy(&mut self, entry: &mut impl Read, limit: u64, what: &str, mut to: impl Write) -> Result<(u64, String)> {
        let mut hash = Sha256::new();
        let mut size = 0u64;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = entry.read(&mut buffer).map_err(damaged)?;
            if read == 0 {
                break;
            }
            size += read as u64;
            self.0 += read as u64;
            if size > limit {
                return refused(format!("{what} is larger than {} MiB", limit / (1024 * 1024)));
            }
            if self.0 > MAX_UNPACKED_BYTES {
                return refused(format!(
                    "the file unpacks to more than {} GiB",
                    MAX_UNPACKED_BYTES / (1024 * 1024 * 1024)
                ));
            }
            hash.update(&buffer[..read]);
            to.write_all(&buffer[..read])?;
        }
        Ok((size, format!("{:x}", hash.finalize())))
    }
}

fn read_header(zip: &mut ZipArchive<fs::File>, unpacked: &mut Unpacked) -> Result<Header> {
    let mut bytes = vec![];
    match zip.by_name(HEADER) {
        Ok(mut entry) => {
            unpacked.copy(&mut entry, MAX_HEADER_BYTES, "the app's description", &mut bytes)?;
        }
        Err(ZipError::FileNotFound) => return refused("it isn't an app file"),
        Err(e) => return Err(damaged(e)),
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(damaged)?;
    // Asked before the rest is read, so a newer file says so rather than looking damaged.
    let newer = value["format"].as_u64().is_some_and(|f| f > u64::from(FORMAT))
        || value["manifest"]["manifest_version"]
            .as_u64()
            .is_some_and(|v| v > u64::from(MANIFEST_VERSION));
    if newer {
        let version = value["vizier_version"].as_str().unwrap_or("newer");
        return refused(format!("it was made by Vizier {version}, which is newer than this one"));
    }
    let header: Header = serde_json::from_value(value).map_err(damaged)?;
    if header.format != FORMAT {
        return refused(DAMAGED);
    }
    Ok(header)
}

/// Checks everything about the file at `path` that can be checked without running any of it.
fn check(path: &Path) -> Result<Checked> {
    let mut zip = ZipArchive::new(fs::File::open(path)?).map_err(damaged)?;
    let mut unpacked = Unpacked(0);
    let mut header = read_header(&mut zip, &mut unpacked)?;
    header.manifest.name = header.name.clone();
    header.manifest.icon = header.icon.clone();
    header.manifest.description = header.description.clone();
    if let Some(problem) = manifest::validate(&header.manifest, &[]).first() {
        return refused(problem.message.clone());
    }

    // Every blob the manifest names, and the size it says each has.
    let mut wanted: BTreeMap<String, Option<u64>> = header
        .manifest
        .assets
        .values()
        .map(|a| (a.sha256.clone(), Some(a.size)))
        .collect();
    wanted.entry(header.page_sha256.clone()).or_insert(None);
    if let Some(picture) = &header.picture {
        wanted.entry(picture.clone()).or_insert(None);
    }

    let names = entry_names(&zip)?;
    let mut files = BTreeMap::new();
    let mut database = false;
    for name in names.iter().filter(|name| *name != HEADER) {
        let mut entry = zip.by_name(name).map_err(damaged)?;
        if let Some(sha256) = name.strip_prefix("blobs/").filter(|n| is_sha256(n)) {
            let Some(size) = wanted.remove(sha256) else {
                return refused("it holds a file the app doesn't use");
            };
            let page = sha256 == header.page_sha256;
            let picture = header.picture.as_deref() == Some(sha256);
            let (limit, what) = if page {
                (MAX_VERSION_BYTES as u64, "the page")
            } else if picture {
                (MAX_PICTURE_BYTES, "the picture")
            } else {
                (MAX_UNPACKED_BYTES, "a file of the app")
            };
            let mut start = Start::default();
            let (read, hash) = unpacked.copy(&mut entry, limit, what, &mut start)?;
            if hash != sha256 || size.is_some_and(|size| size != read) {
                return refused(DAMAGED);
            }
            if picture && !is_png(&start.0) {
                return refused("its picture is not a PNG");
            }
        } else if name == DATABASE && header.data.is_some() {
            unpacked.copy(&mut entry, MAX_DATABASE_BYTES, "the database", io::sink())?;
            database = true;
        } else if let Some(id) = name
            .strip_prefix("files/")
            .filter(|n| header.data.is_some() && is_file_id(n))
        {
            let (size, _) = unpacked.copy(&mut entry, MAX_APP_FILE_BYTES, "a kept file", io::sink())?;
            files.insert(id.to_string(), size);
        } else {
            return refused("it holds something an app file doesn't");
        }
    }
    if !wanted.is_empty() || (header.data.is_some() && !database) {
        return refused(DAMAGED);
    }
    if files.values().sum::<u64>() > MAX_FILES_BYTES {
        return refused(format!(
            "its kept files are larger than {} MiB together",
            MAX_FILES_BYTES / (1024 * 1024)
        ));
    }
    Ok(Checked { zip, header, files })
}

/// The first bytes written, enough to tell a picture by.
#[derive(Default)]
struct Start(Vec<u8>);

impl Write for Start {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let room = 8usize.saturating_sub(self.0.len());
        self.0.extend_from_slice(&bytes[..room.min(bytes.len())]);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// What the file at `path` holds.
pub fn inspect(path: &Path) -> Result<Preview> {
    let mut checked = check(path)?;
    let picture = match &checked.header.picture {
        Some(sha256) => {
            let mut bytes = vec![];
            checked
                .zip
                .by_name(&format!("blobs/{sha256}"))
                .map_err(damaged)?
                .read_to_end(&mut bytes)?;
            Some(picture_url(&bytes))
        }
        None => None,
    };
    let header = checked.header;
    Ok(Preview {
        name: header.name,
        description: header.description,
        icon: header.icon,
        picture,
        tools: header
            .manifest
            .tools
            .iter()
            .map(|t| PreviewTool {
                name: t.name.clone(),
                description: t.description.clone(),
            })
            .collect(),
        data: header.data,
        vizier_version: header.vizier_version,
    })
}

/// Build the app of a checked file in `folder`, and run what of it has to run to be trusted.
fn build(path: &Path, folder: &Path, id: &str, driver: Option<&str>) -> Result<AppRecord> {
    let Checked { mut zip, header, files } = check(path)?;
    let database = AppDatabase::at(folder);
    migrate_empty(&database, &header.manifest)?;
    let names = entry_names(&zip)?;
    let mut page_size = 0;
    for name in names.iter().filter(|name| name.starts_with("blobs/")) {
        let mut bytes = vec![];
        zip.by_name(name).map_err(damaged)?.read_to_end(&mut bytes)?;
        if name.ends_with(&header.page_sha256) {
            page_size = bytes.len() as u64;
        }
        write_atomic(&folder.join("blobs").join(digest(&bytes)), &bytes)?;
    }
    if header.data.is_some() {
        take_data(&mut zip, &database, folder, &files)?;
    }
    let app = AppRecord {
        id: id.to_string(),
        name: header.name,
        icon: header.icon,
        picture: header.picture,
        description: header.description,
        driver: driver.map(str::to_string),
        ..blank()
    };
    first_version(folder, &app, header.page_sha256, page_size, header.manifest)?;
    Ok(app)
}

/// The database of a new app with its tables and no rows. It exists even with no migrations.
fn migrate_empty(database: &AppDatabase, manifest: &Manifest) -> Result<()> {
    match database.begin_migration(&manifest.migrations, 1) {
        Ok(pending) => pending.commit()?,
        Err(super::database::MigrationError::Other(e)) => return Err(e.into()),
        Err(e) => return refused(e.to_string()),
    }
    database.tables()?;
    Ok(())
}

/// The record of an app taken in or copied: version 1, nothing of a conversation, unlocked. Its
/// name and icon count as the person's, who accepted them.
fn blank() -> AppRecord {
    let now = epoch_millis();
    AppRecord {
        id: String::new(),
        name: String::new(),
        icon: None,
        picture: None,
        name_by_person: true,
        icon_by_person: true,
        description: String::new(),
        current_version: 1,
        latest_version: 1,
        driver: None,
        topics: vec![],
        badge: None,
        locked: false,
        locked_at: None,
        created_at: now,
        updated_at: now,
    }
}

fn fresh(id: &str, from: &AppRecord) -> AppRecord {
    AppRecord {
        id: id.to_string(),
        icon: from.icon.clone(),
        picture: from.picture.clone(),
        description: from.description.clone(),
        ..blank()
    }
}

fn first_version(
    folder: &Path,
    app: &AppRecord,
    page_sha256: String,
    page_size: u64,
    manifest: Manifest,
) -> Result<()> {
    write_json(
        &folder.join("versions").join("1.json"),
        &AppVersion {
            version: 1,
            base_version: None,
            page_sha256,
            page_size,
            manifest,
            summary: None,
            saved_at: app.created_at,
        },
    )?;
    write_json(&folder.join("app.json"), app)?;
    Ok(())
}

/// Put the file's database and kept files in place of the empty ones, once they prove to be
/// what the app's own migrations and rows describe.
fn take_data(
    zip: &mut ZipArchive<fs::File>,
    database: &AppDatabase,
    folder: &Path,
    files: &BTreeMap<String, u64>,
) -> Result<()> {
    let incoming = folder.join("incoming.sqlite");
    io::copy(
        &mut zip.by_name(DATABASE).map_err(damaged)?,
        &mut fs::File::create(&incoming)?,
    )?;
    database.checkpoint()?;
    if let Some(why) = database.refusal_of(&incoming)? {
        return refused(why);
    }
    for suffix in ["-wal", "-shm"] {
        let mut beside = database.path().as_os_str().to_owned();
        beside.push(suffix);
        let _ = fs::remove_file(PathBuf::from(beside));
    }
    fs::rename(&incoming, database.path())?;
    let listed: BTreeMap<String, u64> = database.files()?.into_iter().map(|f| (f.id, f.size)).collect();
    if &listed != files {
        return refused("its kept files do not match what the app lists");
    }
    let kept = folder.join("files");
    fs::create_dir_all(&kept)?;
    for file in files.keys() {
        io::copy(
            &mut zip.by_name(&format!("files/{file}")).map_err(damaged)?,
            &mut fs::File::create(kept.join(file))?,
        )?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "bundle_tests.rs"]
mod tests;
