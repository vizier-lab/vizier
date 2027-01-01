//! Git's machine formats, read into what the workspace shows.

use std::{collections::HashMap, path::Path};

use serde::Serialize;

use crate::projects::walk::is_binary;

/// A file larger than this is not read only to count its lines.
const MAX_COUNTED_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// None when a commit is checked out rather than a branch.
    pub branch: Option<String>,
    pub head: Option<String>,
    pub files: Vec<File>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub kind: &'static str,
    pub tracked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Changed {
    pub path: String,
    pub kind: &'static str,
    pub added: u64,
    pub removed: u64,
}

/// `git status --porcelain=v2 -z --branch --no-renames`. Its paths are from the repository's top;
/// `prefix` is where the folder is in it.
pub fn parse(text: &str, prefix: &str) -> Status {
    let mut status = Status::default();
    for line in text.split('\0') {
        let (mark, rest) = line.split_once(' ').unwrap_or((line, ""));
        // Fields before the path, and the pair of letters that says what happened.
        let (path, xy) = match mark {
            "#" => {
                match rest.split_once(' ') {
                    Some(("branch.oid", oid)) if oid != "(initial)" => status.head = Some(oid.into()),
                    Some(("branch.head", head)) if head != "(detached)" => status.branch = Some(head.into()),
                    _ => {}
                }
                continue;
            }
            "?" => (Some(rest), None),
            "1" => (rest.splitn(8, ' ').nth(7), rest.get(..2)),
            "u" => (rest.splitn(10, ' ').nth(9), Some("UU")),
            _ => continue,
        };
        let Some(path) = path.and_then(|p| p.strip_prefix(prefix)) else { continue };
        let kind = match xy {
            None => "add",
            Some("UU") => "mod",
            // Deleted on disk, whatever the index says.
            Some(xy) if xy.ends_with('D') || xy == "D." => "del",
            Some(xy) if xy.starts_with('A') => "add",
            _ => "mod",
        };
        status.files.push(File { path: path.into(), kind, tracked: xy.is_some() });
    }
    status.files.sort_by(|a, b| a.path.cmp(&b.path));
    // Deleted in the index and there again on disk is two entries for one file.
    status.files.dedup_by(|b, a| {
        let same = a.path == b.path;
        if same {
            (a.kind, a.tracked) = ("mod", true);
        }
        same
    });
    status
}

fn count_lines(path: &Path) -> u64 {
    if std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_COUNTED_BYTES)
        && let Ok(bytes) = std::fs::read(path)
        && !is_binary(&bytes)
    {
        return String::from_utf8_lossy(&bytes).lines().count() as u64;
    }
    0
}

/// The files with their line counts, from `git diff --numstat -z --relative`.
pub fn counted(status: &Status, numstat: &str, dir: &Path) -> Vec<Changed> {
    let counts: HashMap<&str, (u64, u64)> = numstat
        .split('\0')
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            // `-` for a binary file.
            let mut number = || parts.next().map(|n| n.parse().unwrap_or(0));
            let counts = (number()?, number()?);
            Some((parts.next()?, counts))
        })
        .collect();
    status
        .files
        .iter()
        .map(|file| {
            let (added, removed) = if file.tracked { counts.get(file.path.as_str()).copied().unwrap_or_default() } else { (count_lines(&dir.join(&file.path)), 0) };
            Changed { path: file.path.clone(), kind: file.kind, added, removed }
        })
        .collect()
}

/// The changed lines of the file as it is now, by number, from a diff with no lines around.
pub fn marks(diff: &str) -> std::collections::BTreeMap<u64, &'static str> {
    let mut marks = std::collections::BTreeMap::new();
    for line in diff.lines().filter_map(|l| l.strip_prefix("@@ -")) {
        let mut numbers = line.split_whitespace().take(2).map(|part| {
            let part = part.trim_start_matches('+');
            let (start, count) = part.split_once(',').unwrap_or((part, "1"));
            (start.parse::<u64>().unwrap_or(0), count.parse::<u64>().unwrap_or(0))
        });
        let (Some((_, removed)), Some((start, added))) = (numbers.next(), numbers.next()) else { continue };
        if added == 0 {
            // Said on the line that now follows what is gone.
            marks.entry(start + 1).or_insert("del");
        }
        for i in 0..added {
            marks.insert(start + i, if i < removed { "mod" } else { "add" });
        }
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_entry() {
        let text = "# branch.oid abc\0# branch.head feat/x\0# branch.ab +1 -2\0\
            1 .M N... 100644 100644 100644 a a app/mod it.rs\0\
            1 A. N... 000000 100644 100644 a a app/new.rs\0\
            1 .D N... 100644 100644 000000 a a app/gone.rs\0\
            1 D. N... 100644 000000 000000 a a app/back.rs\0? app/back.rs\0\
            u UU N... 100644 100644 100644 100644 a a a app/both.rs\0? app/un tracked\0! app/ignored\0";
        let status = parse(text, "app/");
        assert_eq!((status.branch.as_deref(), status.head.as_deref()), (Some("feat/x"), Some("abc")));
        let files: Vec<_> = status.files.iter().map(|f| (f.path.as_str(), f.kind)).collect();
        assert_eq!(files, [("back.rs", "mod"), ("both.rs", "mod"), ("gone.rs", "del"), ("mod it.rs", "mod"), ("new.rs", "add"), ("un tracked", "add")]);
        assert_eq!(parse("# branch.oid (initial)\0# branch.head (detached)\0", ""), Status::default());
    }

    #[test]
    fn marks_by_line() {
        let diff = "@@ -1 +1 @@\n-a\n+b\n@@ -4,2 +4,3 @@\n-x\n-y\n+1\n+2\n+3\n@@ -9,1 +9,0 @@\n-z\n@@ -20,0 +21 @@ fn\n+n";
        assert_eq!(marks(diff).into_iter().collect::<Vec<_>>(), [(1, "mod"), (4, "mod"), (5, "mod"), (6, "add"), (10, "del"), (21, "add")]);
    }
}
