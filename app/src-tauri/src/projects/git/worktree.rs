//! A conversation's own checkout, inside the project's folder and out of git's sight.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::Git;
use crate::projects::SETTINGS_LOCAL;

pub const FOLDER: &str = ".vizier/worktrees";

/// Keeps what is this person's alone out of `git status`, in the repository's own exclude file
/// rather than the project's `.gitignore`.
pub fn exclude(git: &Git<'_>) -> Result<()> {
    let file = PathBuf::from(git.run(&["rev-parse", "--path-format=absolute", "--git-path", "info/exclude"])?.trim());
    let mut text = std::fs::read_to_string(&file).unwrap_or_default();
    let mut added = false;
    for line in [format!("**/{FOLDER}/"), format!("**/{SETTINGS_LOCAL}")] {
        if !text.lines().any(|l| l.trim() == line) {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&line);
            text.push('\n');
            added = true;
        }
    }
    if added {
        std::fs::create_dir_all(file.parent().context("no info folder")?)?;
        std::fs::write(&file, text)?;
    }
    Ok(())
}

/// A folder's name for a branch: `feat/x` is `feat-x`, and another number when that is taken.
fn name_for(folder: &Path, branch: &str) -> String {
    let plain: String = branch.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' }).collect();
    let plain = plain.trim_matches(['.', '-']).to_string();
    let plain = if plain.is_empty() { "branch".into() } else { plain };
    (1..)
        .map(|n| if n == 1 { plain.clone() } else { format!("{plain}-{n}") })
        .find(|name| !folder.join(name).exists())
        .unwrap_or(plain)
}

pub struct Made {
    pub name: String,
    /// The project's folder in it, which is deeper where the project is a part of its repository.
    pub path: PathBuf,
}

/// Checks `branch` out in a folder of its own, made from the last commit when it is new.
pub fn add(root: &Path, branch: &str, create: bool) -> Result<Made> {
    let git = Git::new(root);
    git.checked_name(branch)?;
    let prefix = git.prefix().context("the project is not a git repository")?;
    exclude(&git)?;
    let folder = root.join(FOLDER);
    let name = name_for(&folder, branch);
    let checkout = folder.join(&name);
    let at = checkout.to_string_lossy();
    if create {
        git.checkout(&["worktree", "add", "-b", branch, "--", &at])?;
    } else {
        git.checkout(&["worktree", "add", "--", &at, branch])?;
    }
    Ok(Made { name, path: checkout.join(prefix) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::git::tests::repo;

    #[test]
    fn a_checkout_of_its_own() {
        let dir = repo();
        std::fs::write(dir.path().join("notes.txt"), "not committed\n").unwrap();
        let made = add(dir.path(), "feat/x", true).unwrap();
        assert_eq!(made.name, "feat-x");
        assert_eq!(std::fs::read_to_string(made.path.join("notes.txt")).unwrap(), "one\ntwo\n");
        assert_eq!(Git::new(&made.path).status().unwrap().branch.as_deref(), Some("feat/x"));
        let git = Git::new(dir.path());
        assert_eq!(git.status().unwrap().files.len(), 1, "the worktree is not a change");
        // A branch is only ever in one place.
        assert!(add(dir.path(), "feat/x", false).is_err());
        let exclude = std::fs::read_to_string(dir.path().join(".git/info/exclude")).unwrap();
        super::exclude(&git).unwrap();
        assert_eq!(std::fs::read_to_string(dir.path().join(".git/info/exclude")).unwrap(), exclude);
    }

    #[test]
    fn names() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("a-b")).unwrap();
        assert_eq!(name_for(dir.path(), "a/b"), "a-b-2");
        assert_eq!(name_for(dir.path(), "../.."), "branch");
    }
}
