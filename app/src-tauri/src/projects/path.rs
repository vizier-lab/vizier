//! Where a project's conversation works, and what a path in it is: an ordinary file, or one that
//! is never touched without asking.

use std::{
    ffi::OsString,
    path::{Component, Path, PathBuf},
};

use anyhow::Result;

use super::{SETTINGS_LOCAL, refuse};

/// Why a path asks under every preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guard {
    /// Outside the folder once links are followed.
    Outside,
    /// Credentials and keys.
    Secret,
    /// The project's own permission settings.
    Settings,
    /// Git's own files: a hook or a config line there runs programs.
    Git,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    /// From the working folder with `/`; the whole path when it is outside.
    pub rel: String,
    pub guard: Option<Guard>,
}

/// Folders outside a project that hold credentials.
const KEY_FOLDERS: &[&str] = &[".ssh", ".gnupg", ".aws", ".azure", ".kube", ".docker", ".config/gh", ".config/gcloud", "keychains"];

impl Found {
    /// Credentials, the settings or git's own files: nobody but the person lets an agent there.
    pub fn is_private(&self) -> bool {
        match self.guard {
            None => false,
            Some(Guard::Secret | Guard::Settings | Guard::Git) => true,
            Some(Guard::Outside) => {
                let path = format!("{}/", slashed(&self.path).to_lowercase());
                self.path.file_name().is_some_and(|name| is_secret(&name.to_string_lossy())) || KEY_FOLDERS.iter().any(|folder| path.contains(&format!("/{folder}/")))
            }
        }
    }
}

/// The folder a conversation works in, and the project's own. Both canonical; the same one unless
/// the conversation has a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub root: PathBuf,
    pub cwd: PathBuf,
}

pub fn shown(path: &Path) -> String {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Whether a file of this name holds credentials.
pub fn is_secret(name: &str) -> bool {
    let name = name.to_lowercase();
    let ends = |ext: &str| name.ends_with(ext);
    if name.starts_with(".env") {
        return name != ".env.example";
    }
    ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", ".netrc", "_netrc", ".npmrc", ".pypirc", ".pgpass", ".git-credentials", "credentials", "credentials.json", "credentials.toml", "credentials.yaml", "credentials.yml"].contains(&name.as_str())
        || [".pem", ".key", ".p12", ".pfx", ".jks", ".keystore", ".ppk"].into_iter().any(ends)
        || (name.starts_with("service-account") && ends(".json"))
}

fn guard_of(rel: &Path) -> Option<Guard> {
    // Compared without case: on macOS and Windows another case is the same file.
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
    if parts.iter().any(|p| p == ".git") {
        return Some(Guard::Git);
    }
    if parts.windows(2).any(|w| w[0] == ".vizier" && w[1].starts_with("settings") && w[1].ends_with(".json")) {
        return Some(Guard::Settings);
    }
    parts.last().is_some_and(|name| is_secret(name)).then_some(Guard::Secret)
}

impl Place {
    pub fn new(root: &Path, cwd: &Path) -> Result<Self> {
        let canonical = |path: &Path| std::fs::canonicalize(path).map_err(|_| refuse("folder_missing", format!("The folder {} is not there any more.", shown(path))));
        Ok(Self { root: canonical(root)?, cwd: canonical(cwd)? })
    }

    /// What `text` names. Never fails for being outside: that is for the policy to say.
    pub fn find(&self, text: &str) -> Found {
        let text = text.trim();
        // The personal settings are the project's: a worktree has no copy.
        if text == SETTINGS_LOCAL {
            return Found { path: self.root.join(SETTINGS_LOCAL), rel: text.into(), guard: Some(Guard::Settings) };
        }
        let outside = |path: PathBuf| Found { rel: shown(&path), path, guard: Some(Guard::Outside) };
        if text.starts_with('~') {
            return outside(PathBuf::from(text));
        }
        let asked = self.cwd.join(text);
        let mut existing = asked.as_path();
        let mut missing: Vec<OsString> = vec![];
        // The deepest part that is there, so a link on the way out is followed even for a new file.
        while existing.symlink_metadata().is_err() {
            match (existing.components().next_back(), existing.parent()) {
                (Some(Component::Normal(name)), Some(parent)) => {
                    missing.push(name.to_os_string());
                    existing = parent;
                }
                _ => return outside(asked),
            }
        }
        // A link that leads nowhere cannot be followed, and writing through it would create its target.
        let Ok(mut path) = std::fs::canonicalize(existing) else { return outside(asked) };
        path.extend(missing.iter().rev());
        match path.strip_prefix(&self.cwd) {
            Ok(rel) => Found { rel: slashed(rel), guard: guard_of(rel), path: path.clone() },
            Err(_) => outside(path),
        }
    }

    /// A path the window asks for: only what is in the folder, and only what is there.
    pub fn existing(&self, text: &str) -> Result<Found> {
        let found = self.inside(text)?;
        if !found.path.exists() {
            return Err(refuse("not_found", format!("{} is not there.", found.rel)));
        }
        Ok(found)
    }

    pub fn inside(&self, text: &str) -> Result<Found> {
        let found = self.find(text);
        if found.guard == Some(Guard::Outside) {
            return Err(refuse("outside_project", format!("{text} is outside the project's folder.")));
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> (tempfile::TempDir, Place) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), "x").unwrap();
        let place = Place::new(dir.path(), dir.path()).unwrap();
        (dir, place)
    }

    #[test]
    fn what_a_path_is() {
        let (dir, place) = place();
        for (text, rel, guard) in [
            ("src/lib.rs", "src/lib.rs", None),
            ("", "", None),
            ("src/new/deep.rs", "src/new/deep.rs", None),
            ("src/../src/lib.rs", "src/lib.rs", None),
            (".env", ".env", Some(Guard::Secret)),
            ("src/.ENV.local", "src/.ENV.local", Some(Guard::Secret)),
            (".env.example", ".env.example", None),
            ("certs/server.key", "certs/server.key", Some(Guard::Secret)),
            (".vizier/settings.json", ".vizier/settings.json", Some(Guard::Settings)),
            (".vizier/Settings.local.json", ".vizier/Settings.local.json", Some(Guard::Settings)),
            (".git/hooks/pre-commit", ".git/hooks/pre-commit", Some(Guard::Git)),
        ] {
            let found = place.find(text);
            assert_eq!((found.rel.as_str(), found.guard), (rel, guard), "{text}");
        }
        let whole = dir.path().canonicalize().unwrap().join("src/lib.rs");
        assert_eq!(place.find(&whole.to_string_lossy()).guard, None);
        for text in ["../x", "/etc/passwd", "~/.ssh/config", "src/no/../../../x", "nope/../../x"] {
            assert_eq!(place.find(text).guard, Some(Guard::Outside), "{text}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_is_outside() {
        let (dir, place) = place();
        let other = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(other.path(), dir.path().join("out")).unwrap();
        std::os::unix::fs::symlink(other.path().join("absent"), dir.path().join("dangling")).unwrap();
        for text in ["out", "out/new.txt", "dangling"] {
            assert_eq!(place.find(text).guard, Some(Guard::Outside), "{text}");
        }
    }

    #[test]
    fn personal_settings_are_the_projects() {
        let (dir, place) = place();
        let tree = tempfile::tempdir().unwrap();
        let there = Place::new(dir.path(), tree.path()).unwrap();
        assert_eq!(there.find(SETTINGS_LOCAL).path, place.root.join(SETTINGS_LOCAL));
    }
}
