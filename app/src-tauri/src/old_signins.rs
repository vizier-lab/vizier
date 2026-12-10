//! Removes the sign-ins the WebKit and WebView2 builds kept: Chromium cannot read them.
//!
//! A temporary migration (#82): what fails is logged and tried again at the next sweep.

use std::path::{Path, PathBuf};

/// Remove `<workspace>/.runtime/browser/` and, given macOS's folder of per-agent WebKit data
/// stores, the stores of this workspace's agents. A store is named for its agent, so another
/// workspace's agents keep theirs.
pub fn remove(workspace: &Path, agents: &[String], webkit_stores: Option<&Path>) {
    let remove = |dir: PathBuf| {
        if dir.exists()
            && let Err(e) = std::fs::remove_dir_all(&dir)
        {
            tracing::warn!("could not remove the old browser's sign-ins at {}: {e}", dir.display());
        }
    };
    remove(workspace.join(".runtime").join("browser"));
    if let Some(stores) = webkit_stores {
        for agent in agents {
            remove(stores.join(webkit_store(agent)));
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

    #[test]
    fn a_webkit_store_is_named_as_webkit_wrote_it() {
        // Read from a macOS profile the WebKit build made for the agent `oz`.
        assert_eq!(webkit_store("oz"), "7daee164-462c-855a-b2bf-9935076388d5");
    }

    #[test]
    fn only_this_workspaces_old_signins_are_removed() {
        let workspace = tempfile::tempdir().unwrap();
        let stores = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(workspace.path().join(".runtime/browser/oz")).unwrap();
        std::fs::create_dir_all(stores.path().join(webkit_store("oz"))).unwrap();
        let other = stores.path().join(webkit_store("someone-elses-agent"));
        std::fs::create_dir_all(&other).unwrap();

        remove(workspace.path(), &["oz".into()], Some(stores.path()));
        assert!(!workspace.path().join(".runtime/browser").exists());
        assert!(!stores.path().join(webkit_store("oz")).exists());
        assert!(other.exists(), "another workspace's agent keeps its store");
        // Nothing left: a second sweep does nothing.
        remove(workspace.path(), &["oz".into()], Some(stores.path()));
    }
}
