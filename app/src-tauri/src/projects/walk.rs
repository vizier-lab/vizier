//! Walking a project's folder the way git sees it: ignored files are left out, links are not
//! followed, and git's own folder and other conversations' worktrees never appear.

use std::path::{Path, PathBuf};

use ignore::WalkBuilder;

/// The most entries one walk looks at.
pub const MAX_ENTRIES: usize = 50_000;

pub struct Entry {
    pub path: PathBuf,
    /// From the working folder, with `/`.
    pub rel: String,
    pub folder: bool,
}

pub fn builder(from: &Path, ignored: bool) -> WalkBuilder {
    let mut walk = WalkBuilder::new(from);
    walk.hidden(false).git_ignore(!ignored).git_exclude(!ignored).git_global(!ignored).ignore(!ignored).require_git(false).follow_links(false);
    walk.sort_by_file_name(Ord::cmp);
    walk.filter_entry(|entry| {
        let name = entry.file_name();
        name != ".git" && !(name == "worktrees" && entry.path().parent().and_then(Path::file_name).is_some_and(|p| p == ".vizier"))
    });
    walk
}

/// Files and folders under `from`, named from `cwd`.
pub fn entries<'a>(walk: &WalkBuilder, cwd: &'a Path) -> impl Iterator<Item = Entry> + 'a {
    walk.build().flatten().take(MAX_ENTRIES).filter_map(move |entry| {
        let kind = entry.file_type()?;
        // A link may lead out of the folder.
        if entry.depth() == 0 || !(kind.is_dir() || kind.is_file()) {
            return None;
        }
        let rel = entry.path().strip_prefix(cwd).ok()?.to_string_lossy().replace('\\', "/");
        Some(Entry { rel, folder: kind.is_dir(), path: entry.into_path() })
    })
}

pub fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8192).any(|b| *b == 0)
}
