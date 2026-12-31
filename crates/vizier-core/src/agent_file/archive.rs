//! Writing and reading the archive, as a zip or as the same tree in a folder, and a Vizierfile on
//! its own. Reading checks everything before anything is trusted: names, sizes, checksums and
//! part counts.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};

use super::manifest::{HashingSink, MANIFEST, Manifest, VIZIERFILE, sha256};
use super::vizierfile::{ReadError, Vizierfile};
use super::{FORMAT, FileFacts, FileForm, Part, PartSize, VIZIER_VERSION};

/// At most this many files in an archive.
pub const MAX_ENTRIES: usize = 100_000;
/// At most this many bytes in one file, unpacked.
pub const MAX_ENTRY_BYTES: u64 = 2 << 30;
/// At most this many bytes in all, unpacked.
pub const MAX_TOTAL_BYTES: u64 = 8 << 30;
/// An entry unpacking to more than this many times its packed size is refused (a zip bomb).
pub const MAX_RATIO: u64 = 200;
/// A Vizierfile on its own is small; anything larger isn't one.
pub const MAX_VIZIERFILE_BYTES: u64 = 32 << 20;

/// Why a file can't be imported. Nothing was written when one of these is returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    /// Not a `.vz`, a Vizierfile or an unpacked folder.
    NotVizier(String),
    /// A checksum, a count or a limit failed; the text names the file.
    Damaged(String),
    /// Written in a newer format.
    NewerFormat(u32),
    /// A name that would land outside the archive.
    UnsafePath(String),
}

impl FileError {
    /// The machine-readable reason, as the HTTP error carries it.
    pub fn reason(&self) -> &'static str {
        match self {
            FileError::NotVizier(_) => "not_vizier",
            FileError::Damaged(_) => "damaged",
            FileError::NewerFormat(_) => "newer_format",
            FileError::UnsafePath(_) => "unsafe_path",
        }
    }
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileError::NotVizier(why) => write!(f, "this isn't a file exported from Vizier ({why})"),
            FileError::Damaged(why) => write!(f, "the file is damaged or was changed by hand: {why}"),
            FileError::NewerFormat(found) => write!(
                f,
                "the file was made by a newer Vizier (format {found}); update Vizier to import it"
            ),
            FileError::UnsafePath(name) => write!(f, "the file holds an unsafe name: {name}"),
        }
    }
}

impl From<ReadError> for FileError {
    fn from(error: ReadError) -> Self {
        match error {
            ReadError::NotVizier(why) => FileError::NotVizier(why),
            ReadError::NewerFormat(found) => FileError::NewerFormat(found),
        }
    }
}

/// A name that stays inside the archive: relative, `/`-separated, with no `..`.
pub fn check_name(name: &str) -> std::result::Result<(), FileError> {
    let unsafe_name = name.is_empty()
        || name.starts_with('/')
        || name.contains('\\')
        || name.contains('\0')
        || name.as_bytes().get(1) == Some(&b':')
        || name.split('/').any(|part| part == ".." || part == "." || part.is_empty());
    if unsafe_name { Err(FileError::UnsafePath(name.to_string())) } else { Ok(()) }
}

/// An export with more in it than an import reads. No file is made.
#[derive(Debug)]
pub struct TooLarge;

impl std::fmt::Display for TooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "what you picked is too large to export: a file can hold at most {} GB and {MAX_ENTRIES} files, and each file in it at most {} GB",
            MAX_TOTAL_BYTES >> 30,
            MAX_ENTRY_BYTES >> 30
        )
    }
}

impl std::error::Error for TooLarge {}

enum Sink {
    Zip(Box<zip::ZipWriter<File>>),
    Folder(PathBuf),
}

/// Writes an archive, hashing every file as it goes. The manifest is written last.
pub struct ArchiveWriter {
    sink: Sink,
    files: BTreeMap<String, String>,
    parts: BTreeMap<Part, PartSize>,
    total: u64,
}

impl ArchiveWriter {
    /// A zip written to `file`.
    pub fn zip(file: File) -> Self {
        Self::with(Sink::Zip(Box::new(zip::ZipWriter::new(file))))
    }

    /// The same tree written into `dir`, which must be missing or empty.
    pub fn folder(dir: &Path) -> Result<Self> {
        if dir.exists() && std::fs::read_dir(dir)?.next().is_some() {
            return Err(anyhow!("{} exists and isn't empty", dir.display()));
        }
        std::fs::create_dir_all(dir)?;
        Ok(Self::with(Sink::Folder(dir.to_path_buf())))
    }

    fn with(sink: Sink) -> Self {
        Self { sink, files: BTreeMap::new(), parts: BTreeMap::new(), total: 0 }
    }

    /// Adds one file. `part` counts it toward a part; the journal counts its lines instead.
    pub fn add(&mut self, name: &str, bytes: &[u8], part: Option<Part>) -> Result<()> {
        self.put(name, bytes, zip::CompressionMethod::Deflated)?;
        if let Some(part) = part {
            let size = self.parts.entry(part).or_default();
            size.bytes += bytes.len() as u64;
            if part != Part::Journal && part != Part::Artifacts {
                size.count += 1;
            }
        }
        Ok(())
    }

    /// Adds a file a conversation holds, counted in the history's bytes but not as a
    /// conversation. Stored as it is: most are compressed already, and one that packs very well
    /// would be refused as a zip bomb on import.
    pub fn add_chat_file(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        self.put(name, bytes, zip::CompressionMethod::Stored)?;
        self.parts.entry(Part::History).or_default().bytes += bytes.len() as u64;
        Ok(())
    }

    fn put(&mut self, name: &str, bytes: &[u8], method: zip::CompressionMethod) -> Result<()> {
        check_name(name).map_err(|e| anyhow!("{e}"))?;
        if self.files.contains_key(name) {
            return Err(anyhow!("'{name}' was written twice"));
        }
        let size = bytes.len() as u64;
        // The manifest is one more entry.
        if size > MAX_ENTRY_BYTES || self.total + size > MAX_TOTAL_BYTES || self.files.len() + 1 >= MAX_ENTRIES {
            return Err(TooLarge.into());
        }
        self.write(name, bytes, method)?;
        self.total += size;
        self.files.insert(name.to_string(), sha256(bytes));
        Ok(())
    }

    /// Counts items of a part whose count isn't one per file (journal lines, artifact folders).
    pub fn count(&mut self, part: Part, items: u64) {
        self.parts.entry(part).or_default().count += items;
    }

    fn write(&mut self, name: &str, bytes: &[u8], method: zip::CompressionMethod) -> Result<()> {
        match &mut self.sink {
            Sink::Zip(zip) => {
                let options = zip::write::SimpleFileOptions::default()
                    .compression_method(method)
                    .large_file(bytes.len() as u64 >= u32::MAX as u64);
                zip.start_file(name, options)?;
                zip.write_all(bytes)?;
            }
            Sink::Folder(dir) => {
                let path = dir.join(name);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(path, bytes)?;
            }
        }
        Ok(())
    }

    /// Writes the manifest and closes the archive.
    pub fn finish(mut self, agent_name: &str) -> Result<Manifest> {
        let manifest = Manifest {
            format: FORMAT,
            vizier_version: VIZIER_VERSION.to_string(),
            written_at: crate::time::now().to_rfc3339(),
            agent_name: agent_name.to_string(),
            parts: std::mem::take(&mut self.parts),
            files: std::mem::take(&mut self.files),
        };
        let bytes = serde_json::to_vec_pretty(&manifest)?;
        self.write(MANIFEST, &bytes, zip::CompressionMethod::Deflated)?;
        if let Sink::Zip(zip) = self.sink {
            zip.finish()?;
        }
        Ok(manifest)
    }
}

enum Source {
    Zip(Box<zip::ZipArchive<File>>),
    Folder(PathBuf),
    Alone,
}

/// A file that passed every check, ready to be read from.
pub struct AgentFile {
    pub facts: FileFacts,
    pub vizierfile: Vizierfile,
    /// Keys the Vizierfile holds that this build doesn't know.
    pub unknown_keys: Vec<String>,
    /// Absent for a Vizierfile alone, and for a folder without one.
    pub manifest: Option<Manifest>,
    /// Every file in the archive but the manifest and the Vizierfile.
    names: BTreeSet<String>,
    source: Source,
}

impl AgentFile {
    /// Opens and checks a `.vz`, an unpacked folder or a Vizierfile.
    pub fn open(path: &Path) -> std::result::Result<AgentFile, FileError> {
        if path.is_dir() {
            return Self::open_folder(path);
        }
        let mut file = File::open(path).map_err(|e| FileError::NotVizier(e.to_string()))?;
        let bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
        let mut magic = [0u8; 4];
        let read = file.read(&mut magic).unwrap_or(0);
        file.rewind().map_err(|e| FileError::NotVizier(e.to_string()))?;
        if read == 4 && (magic == *b"PK\x03\x04" || magic == *b"PK\x05\x06") {
            Self::open_zip(file, bytes)
        } else {
            Self::open_alone(file, bytes)
        }
    }

    fn open_alone(file: File, bytes: u64) -> std::result::Result<AgentFile, FileError> {
        if bytes > MAX_VIZIERFILE_BYTES {
            return Err(FileError::NotVizier("too large for a Vizierfile".into()));
        }
        let mut text = String::new();
        file.take(MAX_VIZIERFILE_BYTES)
            .read_to_string(&mut text)
            .map_err(|_| FileError::NotVizier("not text".into()))?;
        let (vizierfile, unknown_keys) = Vizierfile::from_yaml(&text)?;
        Ok(AgentFile {
            facts: FileFacts {
                form: FileForm::Vizierfile,
                bytes,
                vizier_version: vizierfile.vizier_version.clone(),
                written_at: None,
            },
            vizierfile,
            unknown_keys,
            manifest: None,
            names: BTreeSet::new(),
            source: Source::Alone,
        })
    }

    fn open_zip(file: File, bytes: u64) -> std::result::Result<AgentFile, FileError> {
        let mut zip = zip::ZipArchive::new(file).map_err(|e| FileError::NotVizier(e.to_string()))?;
        if zip.len() > MAX_ENTRIES {
            return Err(FileError::Damaged(format!("more than {MAX_ENTRIES} files")));
        }
        let mut hashes = BTreeMap::new();
        let mut total = 0u64;
        let mut manifest_bytes = None;
        let mut vizierfile_text = None;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| FileError::Damaged(e.to_string()))?;
            let name = entry
                .name()
                .map_err(|e| FileError::Damaged(e.to_string()))?
                .to_string();
            if entry.is_dir() {
                continue;
            }
            check_name(&name)?;
            if entry.is_symlink() {
                return Err(FileError::UnsafePath(name));
            }
            let size = entry.size();
            if size > MAX_ENTRY_BYTES {
                return Err(FileError::Damaged(format!("{name} is too large")));
            }
            if size > (1 << 20) && size / entry.compressed_size().max(1) > MAX_RATIO {
                return Err(FileError::Damaged(format!("{name} unpacks to far more than it holds")));
            }
            total += size;
            if total > MAX_TOTAL_BYTES {
                return Err(FileError::Damaged("the archive unpacks to too much".into()));
            }
            if name == MANIFEST || name == VIZIERFILE {
                let mut bytes = Vec::new();
                (&mut entry)
                    .take(MAX_VIZIERFILE_BYTES + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| FileError::Damaged(format!("{name}: {e}")))?;
                if name == VIZIERFILE {
                    hashes.insert(name, sha256(&bytes));
                    vizierfile_text = Some(
                        String::from_utf8(bytes).map_err(|_| FileError::Damaged("Vizierfile isn't text".into()))?,
                    );
                } else {
                    manifest_bytes = Some(bytes);
                }
                continue;
            }
            // Hashing reads through the whole entry, so a size the header lied about shows here
            // as a failed read rather than a bomb.
            let mut sink = HashingSink::new();
            std::io::copy(&mut (&mut entry).take(MAX_ENTRY_BYTES + 1), &mut sink)
                .map_err(|e| FileError::Damaged(format!("{name}: {e}")))?;
            hashes.insert(name, sink.finish());
        }
        let manifest_bytes = manifest_bytes.ok_or_else(|| FileError::NotVizier("no manifest".into()))?;
        let text = vizierfile_text.ok_or_else(|| FileError::NotVizier("no Vizierfile".into()))?;
        let manifest: Manifest = serde_json::from_slice(&manifest_bytes)
            .map_err(|e| FileError::Damaged(format!("manifest: {e}")))?;
        if manifest.format > FORMAT {
            return Err(FileError::NewerFormat(manifest.format));
        }
        let (vizierfile, unknown_keys) = Vizierfile::from_yaml(&text)?;
        if vizierfile.format != manifest.format {
            return Err(FileError::Damaged("the manifest and the Vizierfile disagree on the format".into()));
        }
        check_files(&manifest, &hashes)?;
        let names: BTreeSet<String> = hashes.into_keys().filter(|n| n != VIZIERFILE).collect();
        let found = PartCounts::of(&names);
        found.check(&manifest, |journal| read_zip_text(&mut zip, journal))?;
        Ok(AgentFile {
            facts: FileFacts {
                form: FileForm::Archive,
                bytes,
                vizier_version: manifest.vizier_version.clone(),
                written_at: Some(manifest.written_at.clone()),
            },
            vizierfile,
            unknown_keys,
            manifest: Some(manifest),
            names,
            source: Source::Zip(Box::new(zip)),
        })
    }

    fn open_folder(dir: &Path) -> std::result::Result<AgentFile, FileError> {
        let mut found = BTreeMap::new();
        let mut total = 0u64;
        walk(dir, dir, &mut found, &mut total)?;
        let text = std::fs::read_to_string(dir.join(VIZIERFILE))
            .map_err(|_| FileError::NotVizier("no Vizierfile in the folder".into()))?;
        let (vizierfile, unknown_keys) = Vizierfile::from_yaml(&text)?;
        // A folder may be kept under version control and edited, so its manifest is optional;
        // without one there is nothing to check the files against.
        let manifest = match std::fs::read(dir.join(MANIFEST)) {
            Ok(bytes) => {
                let manifest: Manifest = serde_json::from_slice(&bytes)
                    .map_err(|e| FileError::Damaged(format!("manifest: {e}")))?;
                if manifest.format > FORMAT {
                    return Err(FileError::NewerFormat(manifest.format));
                }
                let mut hashes = BTreeMap::new();
                for name in found.keys() {
                    let bytes = std::fs::read(dir.join(name))
                        .map_err(|e| FileError::Damaged(format!("{name}: {e}")))?;
                    hashes.insert(name.clone(), sha256(&bytes));
                }
                check_files(&manifest, &hashes)?;
                Some(manifest)
            }
            Err(_) => None,
        };
        let names: BTreeSet<String> = found.into_keys().filter(|n| n != VIZIERFILE).collect();
        if let Some(manifest) = &manifest {
            PartCounts::of(&names).check(manifest, |journal| {
                std::fs::read_to_string(dir.join(journal)).map_err(|e| FileError::Damaged(e.to_string()))
            })?;
        }
        Ok(AgentFile {
            facts: FileFacts {
                form: FileForm::Folder,
                bytes: total,
                vizier_version: manifest
                    .as_ref()
                    .map(|m| m.vizier_version.clone())
                    .unwrap_or_else(|| vizierfile.vizier_version.clone()),
                written_at: manifest.as_ref().map(|m| m.written_at.clone()),
            },
            vizierfile,
            unknown_keys,
            manifest,
            names,
            source: Source::Folder(dir.to_path_buf()),
        })
    }

    /// The names of the files under `dir` (`memory/`), sorted.
    pub fn names_under(&self, dir: &str) -> Vec<String> {
        self.names.iter().filter(|n| n.starts_with(dir)).cloned().collect()
    }

    /// What the file holds of each part, as found (a folder may have no manifest).
    pub fn parts(&self) -> BTreeMap<Part, PartSize> {
        if let Some(manifest) = &self.manifest {
            return manifest.parts.clone();
        }
        let counts = PartCounts::of(&self.names);
        let mut parts = BTreeMap::new();
        for (part, count) in [
            (Part::Memories, counts.memories),
            (Part::Artifacts, counts.artifacts),
            (Part::History, counts.history),
            (Part::Journal, u64::from(counts.journal)),
        ] {
            if count > 0 {
                parts.insert(part, PartSize { count, bytes: 0 });
            }
        }
        parts
    }

    /// One file's bytes.
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>> {
        if !self.names.contains(name) {
            return Err(anyhow!("the file holds no '{name}'"));
        }
        match &mut self.source {
            Source::Zip(zip) => {
                let mut entry = zip.by_name(name)?;
                let mut bytes = Vec::with_capacity(entry.size() as usize);
                entry.read_to_end(&mut bytes)?;
                Ok(bytes)
            }
            Source::Folder(dir) => std::fs::read(dir.join(name)).with_context(|| name.to_string()),
            Source::Alone => Err(anyhow!("a Vizierfile holds no parts")),
        }
    }
}

fn read_zip_text(zip: &mut zip::ZipArchive<File>, name: &str) -> std::result::Result<String, FileError> {
    let mut entry = zip.by_name(name).map_err(|e| FileError::Damaged(e.to_string()))?;
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|e| FileError::Damaged(format!("{name}: {e}")))?;
    Ok(text)
}

fn walk(
    root: &Path,
    dir: &Path,
    found: &mut BTreeMap<String, ()>,
    total: &mut u64,
) -> std::result::Result<(), FileError> {
    let entries = std::fs::read_dir(dir).map_err(|e| FileError::NotVizier(e.to_string()))?;
    for entry in entries {
        let entry = entry.map_err(|e| FileError::Damaged(e.to_string()))?;
        let kind = entry.file_type().map_err(|e| FileError::Damaged(e.to_string()))?;
        let path = entry.path();
        let name = path
            .strip_prefix(root)
            .map_err(|e| FileError::Damaged(e.to_string()))?
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        if kind.is_symlink() {
            return Err(FileError::UnsafePath(name));
        }
        if kind.is_dir() {
            // Version control's own folder isn't part of the agent.
            if name == ".git" {
                continue;
            }
            walk(root, &path, found, total)?;
            continue;
        }
        if name == MANIFEST {
            continue;
        }
        check_name(&name)?;
        *total += entry.metadata().map(|m| m.len()).unwrap_or(0);
        if found.len() >= MAX_ENTRIES || *total > MAX_TOTAL_BYTES {
            return Err(FileError::Damaged("the folder holds too much".into()));
        }
        found.insert(name, ());
    }
    Ok(())
}

/// Every file is listed with its checksum, and nothing else is there.
fn check_files(manifest: &Manifest, hashes: &BTreeMap<String, String>) -> std::result::Result<(), FileError> {
    for (name, hash) in hashes {
        match manifest.files.get(name) {
            Some(listed) if listed == hash => {}
            Some(_) => return Err(FileError::Damaged(format!("{name} doesn't match its checksum"))),
            None => return Err(FileError::Damaged(format!("{name} isn't listed in the manifest"))),
        }
    }
    if let Some(missing) = manifest.files.keys().find(|name| !hashes.contains_key(*name)) {
        return Err(FileError::Damaged(format!("{missing} is missing")));
    }
    Ok(())
}

pub const JOURNAL_FILE: &str = "journal/entries.jsonl";

/// What the files of an archive add up to, per part.
struct PartCounts {
    memories: u64,
    artifacts: u64,
    history: u64,
    /// Whether the journal file is there; its lines are counted on demand.
    journal: bool,
}

impl PartCounts {
    fn of(names: &BTreeSet<String>) -> Self {
        let under = |dir: &'static str| names.iter().filter(move |n| n.starts_with(dir));
        Self {
            memories: under(Part::Memories.dir()).filter(|n| n.ends_with(".md")).count() as u64,
            artifacts: under(Part::Artifacts.dir())
                .filter_map(|n| n[Part::Artifacts.dir().len()..].split('/').next())
                .collect::<BTreeSet<_>>()
                .len() as u64,
            history: under(Part::History.dir()).count() as u64,
            journal: names.contains(JOURNAL_FILE),
        }
    }

    fn check(
        &self,
        manifest: &Manifest,
        read_journal: impl FnOnce(&str) -> std::result::Result<String, FileError>,
    ) -> std::result::Result<(), FileError> {
        let listed = |part: Part| manifest.parts.get(&part).map(|s| s.count).unwrap_or(0);
        for (part, found) in [
            (Part::Memories, self.memories),
            (Part::Artifacts, self.artifacts),
            (Part::History, self.history),
        ] {
            if found != listed(part) {
                return Err(FileError::Damaged(format!(
                    "the manifest lists {} {}, the archive holds {found}",
                    listed(part),
                    part.as_str()
                )));
            }
        }
        let journal = if self.journal {
            read_journal(JOURNAL_FILE)?.lines().filter(|l| !l.trim().is_empty()).count() as u64
        } else {
            0
        };
        if journal != listed(Part::Journal) {
            return Err(FileError::Damaged(format!(
                "the manifest lists {} journal entries, the archive holds {journal}",
                listed(Part::Journal)
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_file::vizierfile::sample;

    fn write_sample(path: &Path) -> Manifest {
        let mut writer = ArchiveWriter::zip(File::create(path).unwrap());
        writer.add(VIZIERFILE, sample().to_yaml().unwrap().as_bytes(), None).unwrap();
        writer.add("memory/core/soul.md", b"---\ntitle: Soul\n---\nI am Pele.\n", Some(Part::Memories)).unwrap();
        writer.add("memory/notes/lisbon.md", b"---\ntitle: Lisbon\n---\nTrams.\n", Some(Part::Memories)).unwrap();
        writer.add(JOURNAL_FILE, b"{\"a\":1}\n{\"a\":2}\n", Some(Part::Journal)).unwrap();
        writer.count(Part::Journal, 2);
        writer.add("artifacts/map/artifact.json", b"{}", Some(Part::Artifacts)).unwrap();
        writer.add("artifacts/map/content", b"PNG", Some(Part::Artifacts)).unwrap();
        writer.count(Part::Artifacts, 1);
        writer.finish("Pele").unwrap()
    }

    /// Rewrites a zip, letting `change` alter each (name, bytes) or drop it.
    fn rewrite(from: &Path, to: &Path, change: impl Fn(&str, Vec<u8>) -> Option<(String, Vec<u8>)>) {
        let mut zip = zip::ZipArchive::new(File::open(from).unwrap()).unwrap();
        let mut out = zip::ZipWriter::new(File::create(to).unwrap());
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).unwrap();
            let name = entry.name().unwrap().to_string();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            if let Some((name, bytes)) = change(&name, bytes) {
                out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                out.write_all(&bytes).unwrap();
            }
        }
        out.finish().unwrap();
    }

    #[test]
    fn a_written_archive_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pele.vz");
        let manifest = write_sample(&path);
        assert_eq!(manifest.parts[&Part::Memories].count, 2);
        let mut file = AgentFile::open(&path).unwrap();
        assert_eq!(file.facts.form, FileForm::Archive);
        assert_eq!(file.vizierfile.agent.name, "Pele");
        assert_eq!(file.parts()[&Part::Journal].count, 2);
        assert_eq!(file.names_under("memory/").len(), 2);
        assert_eq!(file.read("memory/notes/lisbon.md").unwrap(), b"---\ntitle: Lisbon\n---\nTrams.\n");
    }

    #[test]
    fn every_kind_of_damage_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.vz");
        write_sample(&good);
        let bad = dir.path().join("bad.vz");
        type Change<'a> = &'a dyn Fn(&str, Vec<u8>) -> Option<(String, Vec<u8>)>;
        let refused = |change: Change| {
            rewrite(&good, &bad, change);
            AgentFile::open(&bad).err().expect("refused")
        };

        let flipped = refused(&|name, mut bytes| {
            if name == "memory/notes/lisbon.md" {
                bytes[20] ^= 1;
            }
            Some((name.to_string(), bytes))
        });
        assert_eq!(flipped.reason(), "damaged", "{flipped}");

        let missing = refused(&|name, bytes| (name != "artifacts/map/content").then(|| (name.to_string(), bytes)));
        assert_eq!(missing.reason(), "damaged");

        let extra = refused(&|name, bytes| {
            Some(if name == "artifacts/map/content" { ("artifacts/map/extra".to_string(), bytes) } else { (name.to_string(), bytes) })
        });
        assert_eq!(extra.reason(), "damaged");

        let escape = refused(&|name, bytes| {
            Some(if name == "artifacts/map/content" { ("../evil".to_string(), bytes) } else { (name.to_string(), bytes) })
        });
        assert_eq!(escape.reason(), "unsafe_path");

        let newer = refused(&|name, bytes| {
            if name == MANIFEST {
                let text = String::from_utf8(bytes).unwrap().replace("\"format\": 1", "\"format\": 9");
                Some((name.to_string(), text.into_bytes()))
            } else {
                Some((name.to_string(), bytes))
            }
        });
        assert_eq!(newer, FileError::NewerFormat(9));

        std::fs::write(&bad, b"just some text, not yaml: [").unwrap();
        assert_eq!(AgentFile::open(&bad).err().unwrap().reason(), "not_vizier");
    }

    #[test]
    fn a_count_mismatch_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pele.vz");
        let mut writer = ArchiveWriter::zip(File::create(&path).unwrap());
        writer.add(VIZIERFILE, sample().to_yaml().unwrap().as_bytes(), None).unwrap();
        writer.add(JOURNAL_FILE, b"{}\n{}\n", Some(Part::Journal)).unwrap();
        writer.count(Part::Journal, 5);
        writer.finish("Pele").unwrap();
        assert_eq!(AgentFile::open(&path).err().unwrap().reason(), "damaged");
    }

    #[test]
    fn a_ratio_bomb_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bomb.vz");
        let mut writer = ArchiveWriter::zip(File::create(&path).unwrap());
        writer.add(VIZIERFILE, sample().to_yaml().unwrap().as_bytes(), None).unwrap();
        writer.add("artifacts/zero/content", &vec![0u8; 64 << 20], Some(Part::Artifacts)).unwrap();
        writer.count(Part::Artifacts, 1);
        writer.finish("Pele").unwrap();
        assert_eq!(AgentFile::open(&path).err().unwrap().reason(), "damaged");
    }

    #[test]
    fn names_that_escape_are_unsafe() {
        for name in ["../x", "/abs", "a/../b", "C:/x", "a\\b", "a//b", "./a"] {
            assert!(check_name(name).is_err(), "{name}");
        }
        assert!(check_name("memory/core/soul.md").is_ok());
    }

    #[test]
    fn a_folder_reads_with_or_without_a_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let tree = dir.path().join("pele");
        let mut writer = ArchiveWriter::folder(&tree).unwrap();
        writer.add(VIZIERFILE, sample().to_yaml().unwrap().as_bytes(), None).unwrap();
        writer.add("memory/core/soul.md", b"---\ntitle: Soul\n---\nI am.\n", Some(Part::Memories)).unwrap();
        writer.finish("Pele").unwrap();
        let file = AgentFile::open(&tree).unwrap();
        assert_eq!(file.facts.form, FileForm::Folder);
        assert!(file.manifest.is_some());

        std::fs::remove_file(tree.join(MANIFEST)).unwrap();
        std::fs::write(tree.join("memory/core/soul.md"), b"---\ntitle: Soul\n---\nEdited.\n").unwrap();
        let file = AgentFile::open(&tree).unwrap();
        assert!(file.manifest.is_none());
        assert_eq!(file.parts()[&Part::Memories].count, 1);
    }

    #[test]
    fn a_lone_vizierfile_reads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Pele.Vizierfile");
        std::fs::write(&path, sample().to_yaml().unwrap()).unwrap();
        let file = AgentFile::open(&path).unwrap();
        assert_eq!(file.facts.form, FileForm::Vizierfile);
        assert!(file.parts().is_empty());
    }
}
