//! The one-time notices of the move to Chromium, and the removal of the sign-ins the old
//! engine kept.
//!
//! Which notices were shown is kept in `<workspace>/.runtime/notices.json`: `false` for one
//! still to show, `true` once shown. A file that cannot be read counts as empty.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde_json::{Value, json};

use crate::sandbox::SandboxState;

/// Agents need to sign in to sites again: the old engine's sign-ins were removed.
pub const SIGNINS: &str = "engine-chromium-signins";
/// Chromium runs the agents' pages without a sandbox on this computer.
pub const UNSANDBOXED: &str = "unsandboxed";

pub struct Notices {
    path: PathBuf,
    /// Reads and writes of the file, one at a time.
    lock: Mutex<()>,
}

impl Notices {
    pub fn new(workspace: &Path) -> Self {
        Self { path: workspace.join(".runtime").join("notices.json"), lock: Mutex::default() }
    }

    fn read(&self) -> BTreeMap<String, bool> {
        std::fs::read(&self.path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    fn update(&self, change: impl FnOnce(&mut BTreeMap<String, bool>)) -> std::io::Result<()> {
        let _held = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut notices = self.read();
        change(&mut notices);
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let written = self.path.with_extension("json.tmp");
        std::fs::write(&written, serde_json::to_vec_pretty(&notices).map_err(std::io::Error::other)?)?;
        std::fs::rename(written, &self.path)
    }

    /// The notices the person has not seen, for the WebUI to word.
    pub fn to_show(&self, sandbox: SandboxState) -> Vec<Value> {
        let seen = self.read();
        let mut out = vec![];
        if seen.get(SIGNINS) == Some(&false) {
            out.push(json!({ "key": SIGNINS }));
        }
        if let SandboxState::Unsandboxed(reason) = sandbox
            && seen.get(UNSANDBOXED) != Some(&true)
        {
            out.push(json!({ "key": UNSANDBOXED, "reason": reason.id() }));
        }
        out
    }

    pub fn seen(&self, key: &str) -> std::io::Result<()> {
        if ![SIGNINS, UNSANDBOXED].contains(&key) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("no notice {key}")));
        }
        self.update(|notices| {
            notices.insert(key.to_string(), true);
        })
    }

    /// Old sign-ins were removed: the sign-in notice is due, unless it was shown already.
    fn signins_removed(&self) -> std::io::Result<()> {
        self.update(|notices| {
            notices.entry(SIGNINS.to_string()).or_insert(false);
        })
    }

    /// Remove the sign-ins the WebKit and WebView2 builds kept, and make the notice due when
    /// there were any. `webkit_stores` is macOS's folder of per-agent data stores; a store is
    /// named for its agent, so only this workspace's agents' stores go.
    ///
    /// A temporary migration (#82): what fails is logged and tried again at the next start.
    pub fn remove_old_signins(&self, workspace: &Path, agents: &[String], webkit_stores: Option<&Path>) {
        let mut removed = false;
        let mut remove = |dir: PathBuf| {
            if !dir.exists() {
                return;
            }
            match std::fs::remove_dir_all(&dir) {
                Ok(()) => removed = true,
                Err(e) => tracing::warn!("could not remove the old browser's sign-ins at {}: {e}", dir.display()),
            }
        };
        remove(workspace.join(".runtime").join("browser"));
        if let Some(stores) = webkit_stores {
            for agent in agents {
                remove(stores.join(webkit_store(agent)));
            }
        }
        if removed && let Err(e) = self.signins_removed() {
            tracing::warn!("could not note that agents need to sign in again: {e}");
        }
    }
}

/// The folder name of an agent's data store in the WebKit build: the store's id, as WebKit
/// writes it.
fn webkit_store(agent_id: &str) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, agent_id.as_bytes());
    let b = &digest.as_ref()[..16];
    let hex = |range: std::ops::Range<usize>| b[range].iter().map(|x| format!("{x:02x}")).collect::<String>();
    format!("{}-{}-{}-{}-{}", hex(0..4), hex(4..6), hex(6..8), hex(8..10), hex(10..16))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::Reason;

    fn keys(shown: &[Value]) -> Vec<&str> {
        shown.iter().filter_map(|n| n["key"].as_str()).collect()
    }

    #[test]
    fn a_webkit_store_is_named_as_webkit_wrote_it() {
        // Read from a macOS profile the WebKit build made for the agent `oz`.
        assert_eq!(webkit_store("oz"), "7daee164-462c-855a-b2bf-9935076388d5");
    }

    #[test]
    fn old_signins_are_removed_once_and_the_notice_shown_once() {
        let workspace = tempfile::tempdir().unwrap();
        let stores = tempfile::tempdir().unwrap();
        let notices = Notices::new(workspace.path());
        assert!(notices.to_show(SandboxState::Sandboxed).is_empty(), "a new workspace has nothing to say");

        std::fs::create_dir_all(workspace.path().join(".runtime/browser/oz")).unwrap();
        std::fs::create_dir_all(stores.path().join(webkit_store("oz"))).unwrap();
        let other = stores.path().join(webkit_store("someone-elses-agent"));
        std::fs::create_dir_all(&other).unwrap();
        notices.remove_old_signins(workspace.path(), &["oz".into()], Some(stores.path()));

        assert!(!workspace.path().join(".runtime/browser").exists());
        assert!(!stores.path().join(webkit_store("oz")).exists());
        assert!(other.exists(), "another workspace's agent keeps its store");
        assert_eq!(keys(&notices.to_show(SandboxState::Sandboxed)), [SIGNINS]);

        notices.seen(SIGNINS).unwrap();
        assert!(notices.to_show(SandboxState::Sandboxed).is_empty());
        // Nothing left to remove: the notice stays seen.
        notices.remove_old_signins(workspace.path(), &["oz".into()], Some(stores.path()));
        assert!(notices.to_show(SandboxState::Sandboxed).is_empty());
    }

    #[test]
    fn the_sandbox_notice_shows_until_seen_and_says_why() {
        let workspace = tempfile::tempdir().unwrap();
        let notices = Notices::new(workspace.path());
        let off = SandboxState::Unsandboxed(Reason::LinuxNamespaces);
        let shown = notices.to_show(off);
        assert_eq!((keys(&shown), shown[0]["reason"].as_str()), (vec![UNSANDBOXED], Some("linux-namespaces")));
        notices.seen(UNSANDBOXED).unwrap();
        assert!(notices.to_show(off).is_empty());
        assert!(notices.seen("anything else").is_err());
    }

    #[test]
    fn an_unreadable_file_counts_as_empty() {
        let workspace = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(workspace.path().join(".runtime")).unwrap();
        std::fs::write(workspace.path().join(".runtime/notices.json"), "not json").unwrap();
        let notices = Notices::new(workspace.path());
        assert!(notices.to_show(SandboxState::Sandboxed).is_empty());
        notices.seen(UNSANDBOXED).unwrap();
        assert_eq!(notices.read().get(UNSANDBOXED), Some(&true));
    }
}
