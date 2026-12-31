//! Noticing that the files of a linked plugin changed, for authors who work on one.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

/// Folders of tools and libraries. A build or a run writes there without the plugin having changed.
const LEFT_OUT: [&str; 4] = ["node_modules", "__pycache__", "target", "venv"];
/// More than this many files are not looked at.
const MOST: usize = 20_000;

/// A number for the files in `dir` as they are: another one once a file was written, added or
/// taken away. Names that start with a dot and logs don't count.
pub fn stamp(dir: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut folders = vec![dir.to_path_buf()];
    let mut seen = 0;
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name();
            let text = name.to_string_lossy();
            let Ok(facts) = entry.metadata() else { continue };
            if text.starts_with('.') || text.ends_with(".log") || LEFT_OUT.contains(&text.as_ref()) {
                continue;
            }
            seen += 1;
            if seen > MOST {
                return hasher.finish();
            }
            if facts.is_dir() {
                folders.push(entry.path());
            } else {
                (entry.path(), facts.len(), facts.modified().ok()).hash(&mut hasher);
            }
        }
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_of_the_plugins_own_files_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        std::fs::create_dir_all(path("lib")).unwrap();
        std::fs::create_dir_all(path("__pycache__")).unwrap();
        std::fs::write(path("lib/a.py"), "1").unwrap();
        let first = stamp(dir.path());
        assert_eq!(stamp(dir.path()), first);
        for quiet in ["__pycache__/a.pyc", "server.log", ".state"] {
            std::fs::write(path(quiet), "x").unwrap();
        }
        assert_eq!(stamp(dir.path()), first);
        std::fs::write(path("lib/a.py"), "12").unwrap();
        let second = stamp(dir.path());
        assert_ne!(second, first);
        std::fs::write(path("b.py"), "").unwrap();
        let third = stamp(dir.path());
        assert_ne!(third, second);
        std::fs::remove_file(path("b.py")).unwrap();
        assert_eq!(stamp(dir.path()), second);
    }
}
