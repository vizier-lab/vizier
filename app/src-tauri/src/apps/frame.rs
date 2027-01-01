//! An app's page in a frame, served by this install from the app's folder: the same document and
//! kit as a page in a reply, with the app's own abilities and files.

use anyhow::{Result, anyhow};
use serde_json::json;
use vizier_core::ui_pages::ticket::TicketKey;

use super::{assets::PAGE_PATH, epoch_millis, store::AppStore, testrun::TEST_VERSION};

/// What an app page may use through `window.vizier`.
pub const ABILITIES: &[&str] = &[
    "state",
    "send",
    "files",
    "worker",
    "db",
    "chat",
    "conversation",
    "tools",
    "sidebar",
];

/// One response of the frame's address.
#[derive(Debug)]
pub struct Served {
    pub content_type: String,
    /// The document's policy; `None` for a file it loads.
    pub policy: Option<String>,
    pub body: Vec<u8>,
}

/// The tickets that open frames. The key lasts as long as the process.
pub struct AppFrames {
    key: TicketKey,
}

impl Default for AppFrames {
    fn default() -> Self {
        Self {
            key: TicketKey::generate(),
        }
    }
}

/// The page loads files of its own from `prefix`, the folder its document is served from. The
/// policy adds that folder and WebAssembly from it, and nothing else; `sandbox allow-scripts`
/// gives the document an opaque origin.
fn policy(prefix: &str) -> String {
    format!(
        "default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval' blob: {prefix}; \
         style-src 'unsafe-inline' {prefix}; img-src data: blob: https: {prefix}; \
         media-src data: blob: https: {prefix}; font-src data: {prefix}; connect-src {prefix}; \
         worker-src blob: {prefix}; frame-src 'none'; form-action 'none'; base-uri 'none'; \
         sandbox allow-scripts"
    )
}

impl AppFrames {
    /// A ticket that opens the app's page at `version`, and when it expires.
    pub fn mint(&self, app_id: &str, version: u32) -> (String, i64) {
        self.key.mint(app_id, version, epoch_millis())
    }

    /// What `{origin}/{ticket}/{path}` serves; `path` is empty for the document. `None` for a
    /// forged or expired ticket, another account's app, or a file the version does not have.
    pub fn serve(&self, store: &AppStore, origin: &str, ticket: &str, path: &str) -> Result<Option<Served>> {
        // A frame's files are read long after its document loaded, so only the document
        // honours the expiry.
        let opened = if path.is_empty() {
            self.key.verify(ticket, epoch_millis())
        } else {
            self.key.verify_ignoring_expiry(ticket)
        };
        let Some(opened) = opened else {
            return Ok(None);
        };
        let Some(app) = store.get(&opened.page_id)? else {
            return Ok(None);
        };
        // Only a saved version, or the test run the person can see and stop.
        let test = opened.version == TEST_VERSION;
        let (number, page_sha256, manifest) = if test {
            let Some(run) = store.test_run(&app.id)? else {
                return Ok(None);
            };
            (run.version, run.page_sha256, run.manifest)
        } else {
            let Some(version) = store.version(&app.id, opened.version)? else {
                return Ok(None);
            };
            (version.version, version.page_sha256, version.manifest)
        };
        let file = |sha256: &str| {
            store
                .blob(&app.id, sha256)?
                .ok_or_else(|| anyhow!("a file of app {} is missing", app.id))
        };
        if !path.is_empty() {
            let (sha256, content_type) = if path == PAGE_PATH {
                (page_sha256.as_str(), "text/html; charset=utf-8".to_string())
            } else {
                let Some(asset) = manifest.assets.get(path) else {
                    return Ok(None);
                };
                (asset.sha256.as_str(), asset.media_type.clone())
            };
            return Ok(Some(Served {
                content_type,
                policy: None,
                body: file(sha256)?,
            }));
        }
        let page = String::from_utf8(file(&page_sha256)?).map_err(|_| anyhow!("a page of app {} is not UTF-8", app.id))?;
        let database = match test {
            true => store.test_database(&app.id)?.ok_or_else(|| anyhow!("the test run is gone"))?,
            false => store.database(&app.id)?,
        };
        let boot = json!({
            "pageId": app.id,
            "version": number,
            "state": database.state()?.value,
            "app": {
                "id": app.id,
                "abilities": ABILITIES,
                // A test run's frame takes its input from the window.
                "test": test,
                // The host sends a `conversation` message when the person switches.
                "conversation": app.topics.first().map(|t| t.topic_id.as_str()).unwrap_or_default(),
            },
        });
        Ok(Some(Served {
            content_type: "text/html; charset=utf-8".into(),
            policy: Some(policy(&format!("{origin}/{ticket}/"))),
            body: vizier_http::frame_document(&page, &boot).into_bytes(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::staged::StagedSave;

    #[test]
    fn a_ticket_serves_its_saved_version_and_nothing_staged() {
        let dir = tempfile::tempdir().unwrap();
        let store = AppStore::open(dir.path(), "acct").unwrap();
        let app = store.create("Habits", None, None).unwrap();
        let mut staged = store.stage_base(&app).unwrap();
        staged.page_sha256 = Some(store.put_blob(&app.id, b"<h1>saved</h1>").unwrap());
        store.put_staged(&app.id, &staged).unwrap();
        assert!(matches!(store.save_staged(&app.id, None).unwrap(), StagedSave::Done(_)));

        let frames = AppFrames::default();
        let (ticket, _) = frames.mint(&app.id, 1);
        let origin = "http://vizier-app.localhost";
        let document = frames.serve(&store, origin, &ticket, "").unwrap().unwrap();
        assert!(String::from_utf8(document.body).unwrap().contains("<h1>saved</h1>"));
        let policy = document.policy.unwrap();
        assert!(policy.contains(&format!("connect-src {origin}/{ticket}/;")), "{policy}");
        assert!(!policy.contains("allow-same-origin") && !policy.contains("  "), "{policy}");

        assert!(frames.serve(&store, origin, &ticket, "nope.js").unwrap().is_none());
        assert!(AppFrames::default().serve(&store, origin, &ticket, "").unwrap().is_none(), "another key");
        let other = AppStore::open(dir.path(), "someone").unwrap();
        assert!(frames.serve(&other, origin, &ticket, "").unwrap().is_none(), "another account");
    }
}
