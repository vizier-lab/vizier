//! The running apps feature: each account's store, and what the `vizier-app` scheme answers
//! from them.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use anyhow::Result;

use super::{
    frame::{AppFrames, Served},
    routes::{Agents, Answer, Routes},
    store::AppStore,
};
use crate::{
    backend::Backend,
    ipc::{APP_FRAME_ORIGIN, AssetReply, IpcError, app_frame_ticket},
};

pub struct AppsHost {
    /// The app's data folder.
    base: PathBuf,
    pub frames: AppFrames,
    /// One store per account, so its lock covers every writer.
    stores: Mutex<HashMap<String, Arc<AppStore>>>,
}

impl AppsHost {
    pub fn new(base: PathBuf) -> Self {
        Self {
            base,
            frames: AppFrames::default(),
            stores: Mutex::default(),
        }
    }

    pub fn store(&self, account_key: &str) -> Result<Arc<AppStore>> {
        let mut stores = self.stores.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(store) = stores.get(account_key) {
            return Ok(store.clone());
        }
        let store = Arc::new(AppStore::open(&self.base, account_key)?);
        stores.insert(account_key.to_string(), store.clone());
        Ok(store)
    }

    /// The names of an account's apps, to say what removing it deletes.
    pub fn app_names(&self, account_key: &str) -> Result<Vec<String>> {
        Ok(self.store(account_key)?.list()?.into_iter().map(|app| app.name).collect())
    }

    /// Delete everything an account's apps hold on this machine.
    pub fn forget(&self, account_key: &str) -> Result<()> {
        self.stores.lock().unwrap_or_else(|e| e.into_inner()).remove(account_key);
        super::store::remove_account(&self.base, account_key)
    }

    /// One `/apps` request of the window, for the account `backend` serves.
    pub async fn api(
        self: &Arc<Self>,
        backend: &dyn Backend,
        method: &str,
        path: &str,
        body: Vec<u8>,
    ) -> Result<Answer, IpcError> {
        let agents = agents(backend).await;
        let (host, key) = (self.clone(), backend.browser_profile_key());
        let (method, path) = (method.to_string(), path.to_string());
        tokio::task::spawn_blocking(move || {
            let store = host.store(&key)?;
            let routes = Routes {
                store: &store,
                frames: &host.frames,
                agents: agents.as_ref(),
            };
            Ok::<_, anyhow::Error>(routes.handle(&method, &path, &body))
        })
        .await
        .map_err(|e| IpcError::other(e.to_string()))?
        .map_err(|e| IpcError::other(e.to_string()))
    }

    /// Save the whole database of the app a `/apps/{id}/db/download` path names; `None` for any
    /// other path. Blocks.
    pub fn download(&self, account_key: &str, path: &str, dest: &std::path::Path) -> Option<Result<()>> {
        let id = path.strip_prefix("/apps/")?.strip_suffix("/db/download")?;
        Some((|| {
            let store = self.store(account_key)?;
            anyhow::ensure!(store.get(id)?.is_some(), "app not found");
            // The save dialog already asked about replacing the file.
            if dest.exists() {
                std::fs::remove_file(dest)?;
            }
            store.database(id)?.snapshot_to(dest)
        })())
    }

    /// A GET of an app frame's document or file from this account's apps; `None` when the
    /// ticket is not one of theirs. Blocks.
    pub fn frame(&self, account_key: &str, path: &str, range: Option<&str>) -> Option<AssetReply> {
        let ticket = app_frame_ticket(path)?;
        let file = percent_decode(&path[ticket.len() + 2..])?;
        let served = self
            .store(account_key)
            .and_then(|store| self.frames.serve(&store, APP_FRAME_ORIGIN, ticket, &file));
        match served {
            Ok(served) => Some(reply(served?, range)),
            Err(e) => {
                tracing::warn!("an app frame could not be served: {e:#}");
                Some(AssetReply { status: 500, headers: vec![], body: vec![] })
            }
        }
    }
}

/// The agents the account's person may chat with, by name; `None` when it can't be asked.
async fn agents(backend: &dyn Backend) -> Option<Agents> {
    let listed = backend.api("GET", "/agents", None, vec![]).await.ok()?;
    if listed.status != 200 {
        return None;
    }
    let data = &listed.body["data"];
    let rows = data.as_array().or_else(|| data["items"].as_array())?;
    let mut agents: Agents = rows
        .iter()
        .filter_map(|row| {
            let id = row["agent_id"].as_str()?;
            Some((id.to_string(), row["name"].as_str().unwrap_or(id).to_string()))
        })
        .collect();
    agents.sort_by(|a, b| a.1.cmp(&b.1));
    Some(agents)
}

fn percent_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        if byte == b'%' {
            let hex = std::str::from_utf8(after.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            rest = &after[2..];
        } else {
            bytes.push(byte);
            rest = after;
        }
    }
    String::from_utf8(bytes).ok()
}

/// The one range a `Range` header asks of `len` bytes, ends included. `Ok(None)` sends the whole
/// body (no header, or one this does not read); `Err` is a range with nothing in it.
fn byte_range(header: Option<&str>, len: usize) -> Result<Option<(usize, usize)>, ()> {
    let Some((from, to)) = header
        .and_then(|h| h.strip_prefix("bytes="))
        .filter(|spec| !spec.contains(','))
        .and_then(|spec| spec.split_once('-'))
    else {
        return Ok(None);
    };
    let last = len.checked_sub(1).ok_or(())?;
    let (start, end) = match (from.parse::<usize>(), to.parse::<usize>()) {
        (Ok(start), Ok(end)) => (start, end.min(last)),
        (Ok(start), Err(_)) if to.is_empty() => (start, last),
        // The last `n` bytes.
        (Err(_), Ok(n)) if from.is_empty() && n > 0 => (len.saturating_sub(n), last),
        _ => return Ok(None),
    };
    if start > end { Err(()) } else { Ok(Some((start, end))) }
}

/// The headers the engine's frame route sends, so a page behaves the same from either.
fn reply(served: Served, range: Option<&str>) -> AssetReply {
    let mut headers: Vec<(String, String)> = vec![
        ("content-type".into(), served.content_type),
        ("referrer-policy".into(), "no-referrer".into()),
    ];
    let mut push = |name: &str, value: String| headers.push((name.into(), value));
    if let Some(policy) = served.policy {
        push("content-security-policy", policy);
        push("cache-control", "no-store".into());
        return AssetReply { status: 200, headers, body: served.body };
    }
    push("x-content-type-options", "nosniff".into());
    push("access-control-allow-origin", "*".into());
    push("cross-origin-resource-policy", "cross-origin".into());
    // A ticket names one saved version, whose files never change.
    push("cache-control", "private, max-age=31536000, immutable".into());
    push("accept-ranges", "bytes".into());
    let len = served.body.len();
    let (status, body) = match byte_range(range, len) {
        Ok(None) => (200, served.body),
        Ok(Some((start, end))) => {
            push("content-range", format!("bytes {start}-{end}/{len}"));
            (206, served.body[start..=end].to_vec())
        }
        Err(()) => {
            push("content-range", format!("bytes */{len}"));
            (416, vec![])
        }
    };
    push("content-length", body.len().to_string());
    AssetReply { status, headers, body }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(byte_range(None, 10), Ok(None));
        assert_eq!(byte_range(Some("bytes=2-4"), 10), Ok(Some((2, 4))));
        assert_eq!(byte_range(Some("bytes=8-"), 10), Ok(Some((8, 9))));
        assert_eq!(byte_range(Some("bytes=-3"), 10), Ok(Some((7, 9))));
        assert_eq!(byte_range(Some("bytes=0-99"), 10), Ok(Some((0, 9))));
        assert_eq!(byte_range(Some("bytes=10-"), 10), Err(()));
        assert_eq!(byte_range(Some("bytes=0-"), 0), Err(()));
        assert_eq!(byte_range(Some("bytes=0-1,3-4"), 10), Ok(None));
    }

    #[test]
    fn a_saved_app_is_served_and_anything_else_is_not_ours() {
        let dir = tempfile::tempdir().unwrap();
        let host = AppsHost::new(dir.path().into());
        let store = host.store("acct").unwrap();
        let app = store.create("Habits", None, None).unwrap();
        let mut staged = store.stage_base(&app).unwrap();
        staged.page_sha256 = Some(store.put_blob(&app.id, b"<h1>hi</h1>").unwrap());
        let song = store.put_blob(&app.id, b"0123456789").unwrap();
        staged.manifest.assets.insert(
            "my song.mp3".into(),
            crate::apps::assets::AssetRef { sha256: song, media_type: "audio/mpeg".into(), size: 10 },
        );
        store.put_staged(&app.id, &staged).unwrap();
        store.save_staged(&app.id).unwrap();

        let (ticket, _) = host.frames.mint(&app.id, 1);
        let document = host.frame("acct", &format!("/{ticket}/"), None).unwrap();
        assert_eq!(document.status, 200);
        assert!(document.headers.iter().any(|(n, v)| n == "content-security-policy" && v.contains(&ticket)));

        let part = host.frame("acct", &format!("/{ticket}/my%20song.mp3"), Some("bytes=2-3")).unwrap();
        assert_eq!((part.status, part.body.as_slice()), (206, b"23".as_slice()));

        assert!(host.frame("other", &format!("/{ticket}/"), None).is_none());
        assert!(host.frame("acct", "/pg_x.1.2.sig/", None).is_none());
    }
}
