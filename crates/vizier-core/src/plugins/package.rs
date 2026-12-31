//! A plugin's files, wherever they came from: taken into a folder under guard, named by a
//! fingerprint of their content, and packed for the blob store so every node builds the same ones.

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

use crate::{agent_file::archive::check_name, storage::blob::BlobKey};

pub const MAX_FILES: usize = 20_000;
pub const MAX_BYTES: u64 = 500 << 20;

/// Why a package can't be taken in.
#[derive(Debug)]
pub enum PackageError {
    /// It holds something that could reach outside its folder, or too much. The text says what.
    Unsafe(String),
    /// Reading or writing failed.
    Io(String),
}

impl std::fmt::Display for PackageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsafe(what) => write!(f, "the package can't be used: {what}"),
            Self::Io(what) => write!(f, "the package can't be read: {what}"),
        }
    }
}

impl std::error::Error for PackageError {}

impl From<io::Error> for PackageError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

type Result<T, E = PackageError> = std::result::Result<T, E>;

fn not_safe<T>(what: impl Into<String>) -> Result<T> {
    Err(PackageError::Unsafe(what.into()))
}

/// Writes a package's files into a new folder, refusing what a package may not hold.
struct Intake<'a> {
    dir: &'a Path,
    files: usize,
    bytes: u64,
}

impl<'a> Intake<'a> {
    fn new(dir: &'a Path) -> Result<Self> {
        fs::create_dir_all(dir)?;
        Ok(Self { dir, files: 0, bytes: 0 })
    }

    /// Where `name` goes. Windows reads some names as devices or other files, so a package that
    /// has them is refused on every system: it would otherwise differ between nodes.
    fn place(&self, name: &str) -> Result<PathBuf> {
        if check_name(name).is_err() {
            return not_safe(format!("{name:?} leaves its folder"));
        }
        if let Some(why) = name.split('/').find_map(crate::storage::blob::windows_segment_problem) {
            return not_safe(format!("{name:?} {why}"));
        }
        Ok(self.dir.join(name))
    }

    fn file(&mut self, name: &str, executable: bool, content: &mut dyn Read) -> Result<()> {
        let path = self.place(name)?;
        self.files += 1;
        if self.files > MAX_FILES {
            return not_safe(format!("it has more than {MAX_FILES} files"));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        // An existing file is a name given twice, or one that differs only in case.
        let mut out = match File::create_new(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return not_safe(format!("{name:?} is there twice")),
            out => out?,
        };
        // Read one byte past what is left: a size an archive declares is only a claim.
        let left = MAX_BYTES - self.bytes;
        let written = io::copy(&mut content.take(left + 1), &mut out)?;
        if written > left {
            return not_safe(format!("it is larger than {} MB", MAX_BYTES >> 20));
        }
        self.bytes += written;
        set_executable(&path, executable)
    }
}

#[cfg(unix)]
fn set_executable(path: &Path, executable: bool) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::set_permissions(path, fs::Permissions::from_mode(if executable { 0o755 } else { 0o644 }))?)
}

#[cfg(not(unix))]
fn set_executable(_path: &Path, _executable: bool) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn is_executable(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_meta: &fs::Metadata) -> bool {
    false
}

/// What a copy leaves behind: version control, which isn't part of the plugin and differs between
/// two checkouts of the same commit.
fn is_left_out(name: &str) -> bool {
    name == ".git" || name == ".DS_Store"
}

/// Every file under `dir` by its `/`-separated name, sorted. A link is refused.
fn files_of(dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut out = vec![];
    let mut left = vec![(String::new(), dir.to_path_buf())];
    while let Some((prefix, dir)) = left.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else { return not_safe("a name isn't text") };
            if is_left_out(&name) {
                continue;
            }
            let name = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return not_safe(format!("{name:?} is a link"));
            } else if kind.is_dir() {
                left.push((name, entry.path()));
            } else if kind.is_file() {
                out.push((name, entry.path()));
            } else {
                return not_safe(format!("{name:?} isn't a file"));
            }
            if out.len() + left.len() > MAX_FILES {
                return not_safe(format!("it has more than {MAX_FILES} files"));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Copy the package in `from` to `to`, which must not exist yet.
pub fn copy(from: &Path, to: &Path) -> Result<()> {
    let mut intake = Intake::new(to)?;
    for (name, path) in files_of(from)? {
        let mut file = File::open(&path)?;
        let executable = is_executable(&file.metadata()?);
        intake.file(&name, executable, &mut file)?;
    }
    Ok(())
}

/// Unpack the zip or gzipped tar at `archive` into `to`, which must not exist yet. When all of it
/// is in one folder, as archives of a repository are, that folder is the package.
pub fn unpack(archive: &Path, to: &Path) -> Result<()> {
    let mut start = [0u8; 4];
    let read = File::open(archive)?.read(&mut start)?;
    match &start[..read] {
        [b'P', b'K', ..] => unpack_zip(File::open(archive)?, to)?,
        [0x1f, 0x8b, ..] => unpack_tar(File::open(archive)?, to)?,
        _ => return not_safe("it is neither a zip nor a .tar.gz"),
    }
    only_folder_up(to)
}

fn unpack_zip(file: File, to: &Path) -> Result<()> {
    let broken = |e: zip::result::ZipError| PackageError::Unsafe(format!("the zip is damaged: {e}"));
    let mut zip = zip::ZipArchive::new(file).map_err(broken)?;
    let mut intake = Intake::new(to)?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(broken)?;
        let name = entry.name().map_err(broken)?.to_string();
        if entry.is_dir() {
            continue;
        }
        if entry.is_symlink() {
            return not_safe(format!("{name:?} is a link"));
        }
        let executable = entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0);
        intake.file(&name, executable, &mut entry)?;
    }
    Ok(())
}

fn unpack_tar(file: File, to: &Path) -> Result<()> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    let mut intake = Intake::new(to)?;
    for entry in tar.entries()? {
        let mut entry = entry?;
        let Ok(name) = String::from_utf8(entry.path_bytes().into_owned()) else {
            return not_safe("a name isn't text");
        };
        let name = name.strip_prefix("./").unwrap_or(&name).to_string();
        let kind = entry.header().entry_type();
        if kind.is_dir() || kind.is_pax_global_extensions() {
            continue;
        }
        if !kind.is_file() {
            return not_safe(format!("{name:?} isn't a plain file"));
        }
        let executable = entry.header().mode().is_ok_and(|mode| mode & 0o111 != 0);
        intake.file(&name, executable, &mut entry)?;
    }
    Ok(())
}

fn only_folder_up(dir: &Path) -> Result<()> {
    let entries: Vec<_> = fs::read_dir(dir)?.collect::<io::Result<_>>()?;
    let [only] = entries.as_slice() else { return Ok(()) };
    if !only.file_type()?.is_dir() {
        return Ok(());
    }
    // Moved out under a name of its own first: it may hold a folder with its own name.
    let aside = dir.with_extension("inner");
    fs::rename(only.path(), &aside)?;
    fs::remove_dir(dir)?;
    Ok(fs::rename(aside, dir)?)
}

/// Names the content: the same files give the same one, whether they came from Git, an archive
/// or a folder. Whether a file can be executed counts, since that changes what a build does.
pub fn fingerprint(dir: &Path) -> Result<String> {
    let mut all = Sha256::new();
    for (name, path) in files_of(dir)? {
        let mut file = File::open(&path)?;
        let executable = is_executable(&file.metadata()?);
        let mut one = Sha256::new();
        let mut buffer = vec![0u8; 64 << 10];
        loop {
            match file.read(&mut buffer)? {
                0 => break,
                read => one.update(&buffer[..read]),
            }
        }
        all.update((name.len() as u64).to_be_bytes());
        all.update(name.as_bytes());
        all.update([executable as u8]);
        all.update(one.finalize());
    }
    Ok(hex(&all.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Pack the package in `dir` for the blob store.
pub fn pack(dir: &Path, to: &Path) -> Result<()> {
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(File::create(to)?, flate2::Compression::default()));
    for (name, path) in files_of(dir)? {
        let mut file = File::open(&path)?;
        let meta = file.metadata()?;
        let mut header = tar::Header::new_gnu();
        header.set_size(meta.len());
        header.set_mode(if is_executable(&meta) { 0o755 } else { 0o644 });
        header.set_mtime(0);
        tar.append_data(&mut header, &name, &mut file)?;
    }
    Ok(tar.into_inner()?.finish()?.flush()?)
}

/// Unpack what [`pack`] wrote into `to` and check that it is the package approved.
pub fn unpack_approved(archive: &Path, to: &Path, approved: &str) -> Result<()> {
    unpack_tar(File::open(archive)?, to)?;
    match fingerprint(to)? == approved {
        true => Ok(()),
        false => not_safe("the stored package isn't the one that was approved"),
    }
}

/// Where the blob store keeps a plugin's package.
pub fn blob_key(plugin: &str, fingerprint: &str) -> crate::Result<BlobKey> {
    BlobKey::new(&format!("plugins/{plugin}/{fingerprint}.tar.gz"))
        .map_err(|e| crate::VizierError(format!("a plugin's package has no valid name: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    const FILES: &[(&str, &str)] = &[("vizier-plugin.yaml", "id: x"), ("src/a.txt", "a"), ("src/deep/b.txt", "b")];

    fn zip_of(path: &Path, entries: &[(&str, &str)], options: zip::write::SimpleFileOptions) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, text) in entries {
            zip.start_file(*name, options).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    /// One file under a name no writer would give it.
    fn tar_of(path: &Path, name: &str, kind: tar::EntryType) {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(File::create(path).unwrap(), Default::default()));
        let mut header = tar::Header::new_gnu();
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_entry_type(kind);
        header.set_size(0);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append(&header, io::empty()).unwrap();
        tar.into_inner().unwrap().finish().unwrap();
    }

    #[test]
    fn the_same_files_have_one_fingerprint_whatever_brought_them() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        write(&at("from"), FILES);
        write(&at("from"), &[(".git/HEAD", "ref")]);
        copy(&at("from"), &at("copied")).unwrap();
        assert!(!at("copied/.git").exists());
        let print = fingerprint(&at("copied")).unwrap();

        pack(&at("copied"), &at("packed.tar.gz")).unwrap();
        unpack(&at("packed.tar.gz"), &at("untarred")).unwrap();
        let inside: Vec<(String, &str)> = FILES.iter().map(|(name, text)| (format!("repo-1.0/{name}"), *text)).collect();
        let inside: Vec<(&str, &str)> = inside.iter().map(|(name, text)| (name.as_str(), *text)).collect();
        zip_of(&at("packed.zip"), &inside, Default::default());
        unpack(&at("packed.zip"), &at("unzipped")).unwrap();
        for one in ["from", "untarred", "unzipped"] {
            assert_eq!(fingerprint(&at(one)).unwrap(), print, "{one}");
        }

        unpack_approved(&at("packed.tar.gz"), &at("approved"), &print).unwrap();
        assert!(unpack_approved(&at("packed.tar.gz"), &at("other"), "0000").is_err());
        fs::write(at("copied/src/a.txt"), "changed").unwrap();
        assert_ne!(fingerprint(&at("copied")).unwrap(), print);
    }

    #[test]
    fn a_name_and_its_content_cannot_be_traded() {
        let dir = tempfile::tempdir().unwrap();
        let (one, two) = (dir.path().join("1"), dir.path().join("2"));
        write(&one, &[("ab", "c")]);
        write(&two, &[("a", "bc")]);
        assert_ne!(fingerprint(&one).unwrap(), fingerprint(&two).unwrap());
    }

    #[test]
    fn an_archive_that_reaches_outside_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("bad");
        let refused = |what: &str| {
            let to = dir.path().join("to");
            let result = unpack(&archive, &to);
            assert!(matches!(result, Err(PackageError::Unsafe(_))), "{what}: {result:?}");
            let _ = fs::remove_dir_all(to);
            assert!(!dir.path().join("evil").exists(), "{what} wrote outside");
        };
        for name in ["../evil", "/evil", "a/../../evil", "aux", "a:b"] {
            zip_of(&archive, &[(name, "x")], Default::default());
            refused(name);
            tar_of(&archive, name, tar::EntryType::Regular);
            refused(name);
        }
        for kind in [tar::EntryType::Symlink, tar::EntryType::Link, tar::EntryType::Fifo] {
            tar_of(&archive, "link", kind);
            refused("a tar with something that isn't a file");
        }
        let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
        zip.add_symlink("link", "/etc/passwd", zip::write::SimpleFileOptions::default()).unwrap();
        zip.finish().unwrap();
        refused("a zip with a link");
        fs::write(&archive, "not an archive").unwrap();
        refused("no archive");
    }

    #[test]
    fn a_small_archive_that_unpacks_to_too_much_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("bomb.tar.gz");
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(File::create(&archive).unwrap(), Default::default()));
        let mut header = tar::Header::new_gnu();
        header.set_size(MAX_BYTES + 1);
        header.set_mode(0o644);
        tar.append_data(&mut header, "zeros", io::repeat(0).take(MAX_BYTES + 1)).unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        let result = unpack(&archive, &dir.path().join("to"));
        assert!(matches!(&result, Err(PackageError::Unsafe(what)) if what.contains("larger")), "{result:?}");
    }

    #[test]
    fn too_many_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut intake = Intake::new(dir.path()).unwrap();
        intake.files = MAX_FILES;
        assert!(matches!(intake.file("one-more", false, &mut io::empty()), Err(PackageError::Unsafe(_))));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_with_a_link_is_refused_and_a_script_stays_executable() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        write(&from, &[("install.sh", "true"), ("readme", "x")]);
        let plain = fingerprint(&from).unwrap();
        set_executable(&from.join("install.sh"), true).unwrap();
        assert_ne!(fingerprint(&from).unwrap(), plain);
        copy(&from, &to).unwrap();
        assert!(is_executable(&fs::metadata(to.join("install.sh")).unwrap()));
        assert!(!is_executable(&fs::metadata(to.join("readme")).unwrap()));
        std::os::unix::fs::symlink("/etc", from.join("etc")).unwrap();
        assert!(matches!(copy(&from, &dir.path().join("again")), Err(PackageError::Unsafe(_))));
    }
}
