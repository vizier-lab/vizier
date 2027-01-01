//! The desktop conveniences, as plain functions (contracts/ipc-protocol.md §4–§6): deep links,
//! notification navigation, native save/open, and the rule for which URLs stay in the window.

use std::{
    collections::HashMap,
    future::Future,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use tokio::{io::AsyncWriteExt, sync::oneshot};

use crate::{backend::{Backend, ByteStream}, ipc};

/// `vizier://agents/dp-a/chat` -> `/agents/dp-a/chat`. Anything else is not ours.
pub fn deep_link_href(url: &str) -> Option<String> {
    let rest = url.strip_prefix("vizier://")?;
    let rest = rest.trim_start_matches('/');
    if rest.contains("://") || rest.starts_with('\\') {
        return None;
    }
    Some(format!("/{rest}"))
}

/// Which URLs may load in the main window; everything else opens in the default browser.
pub fn navigation_allowed(url: &str, dev_url: Option<&str>) -> bool {
    const APP_ORIGINS: [&str; 6] = [
        "tauri://localhost",
        "http://tauri.localhost",
        "https://tauri.localhost",
        "vizier-asset://localhost",
        "http://vizier-asset.localhost",
        "about:blank",
    ];
    let on_origin = |origin: &str| {
        url == origin
            || url.strip_prefix(origin).is_some_and(|rest| rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('#'))
    };
    // `Url::to_string` ends the dev origin with a `/`; compare on the bare origin.
    let dev_url = dev_url.map(|d| d.trim_end_matches('/'));
    APP_ORIGINS.iter().any(|o| on_origin(o)) || dev_url.is_some_and(on_origin)
}

const NOTIFY_FOCUS_WINDOW: Duration = Duration::from_secs(60);

/// Where the WebUI is sent when a file is opened with the app: it then asks for the file.
pub const IMPORT_HREF: &str = "/import-file";

/// Whether a file opened with the app is an agent to import: a `.vz` archive or a Vizierfile.
pub fn import_target(path: &std::path::Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else { return false };
    let lower = name.to_ascii_lowercase();
    (lower.ends_with(".vz") || lower.ends_with(".vizierfile") || lower == "vizierfile") && path.is_file()
}

/// Where a `desktop://navigate` goes, with the two cases that need care: a link that arrives
/// before the WebUI is listening (cold start via `vizier://`), and a notification whose click
/// the platform does not report.
#[derive(Default)]
pub struct Navigator {
    inner: Mutex<NavState>,
}

#[derive(Default)]
struct NavState {
    listening: bool,
    pending: Option<String>,
    notified_at: Option<Instant>,
}

impl Navigator {
    /// `Some(href)` to emit now, `None` when it was kept until the WebUI is ready.
    pub fn request(&self, href: String) -> Option<String> {
        let mut s = self.inner.lock().unwrap();
        if s.listening {
            Some(href)
        } else {
            s.pending = Some(href);
            None
        }
    }

    /// The WebUI is listening; returns a link that arrived earlier.
    pub fn ready(&self) -> Option<String> {
        let mut s = self.inner.lock().unwrap();
        s.listening = true;
        s.pending.take()
    }

    /// The window is about to reload: hold `href` until the reloaded page is listening again.
    pub fn reload(&self, href: String) {
        let mut s = self.inner.lock().unwrap();
        s.listening = false;
        s.pending = Some(href);
    }

    pub fn note_notification(&self) {
        self.inner.lock().unwrap().notified_at = Some(Instant::now());
    }

    /// On window focus: within a minute of a notification, open the notifications panel.
    pub fn on_focus(&self) -> Option<String> {
        let mut s = self.inner.lock().unwrap();
        match s.notified_at.take() {
            Some(at) if at.elapsed() <= NOTIFY_FOCUS_WINDOW => Some("/notifications".to_string()),
            _ => None,
        }
    }

    /// A notification click the platform did report: no fallback is needed any more.
    pub fn clicked(&self) {
        self.inner.lock().unwrap().notified_at = None;
    }
}

/// A file name that is safe to join to a directory.
pub fn safe_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim_matches('.').trim().to_string();
    if cleaned.is_empty() { "file".to_string() } else { cleaned }
}

/// Posts `json` to `/api/v1{path}` and writes the file it answers with to `dest`. An answer that
/// isn't a file is given back, so the page can say what the server said.
pub async fn save_posted(
    backend: &dyn Backend,
    path: &str,
    json: String,
    dest: &Path,
) -> Result<Option<ipc::ApiReply>, String> {
    let reply = backend
        .post_for_bytes(&api_path(path), json.into_bytes(), &["content-type"])
        .await
        .map_err(|e| e.message)?;
    if !(200..300).contains(&reply.status) {
        let content_type = reply.headers.first().map(|(_, value)| value.as_str());
        return ipc::api_reply(reply.status, content_type, &reply.body).map(Some).map_err(|e| e.message);
    }
    let partial = Partial::beside(dest);
    tokio::fs::write(&partial.path, reply.body).await.map_err(|e| e.to_string())?;
    partial.keep(dest).await.map_err(|e| e.to_string())?;
    Ok(None)
}

/// What the window is told about a save.
#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum Saved {
    Done { status: &'static str, folder: Option<String> },
    Cancelled { status: &'static str },
    /// The server's refusal, whole, so its code reads as it does in a browser.
    Refused(ipc::ApiReply),
}

impl Saved {
    pub fn done(dest: &Path) -> Self {
        let folder = dest.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
        Self::Done { status: "saved", folder }
    }

    pub fn cancelled() -> Self {
        Self::Cancelled { status: "cancelled" }
    }
}

/// The saves the window can still call off, by the ticket it sent with each.
#[derive(Default)]
pub struct Saves(Mutex<HashMap<String, oneshot::Sender<()>>>);

/// Fires when the save is called off; taken before the save dialog opens so an early cancel counts.
pub struct Ticket {
    id: String,
    cancelled: oneshot::Receiver<()>,
}

impl Saves {
    pub fn ticket(&self, id: String) -> Ticket {
        let (cancel, cancelled) = oneshot::channel();
        self.0.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), cancel);
        Ticket { id, cancelled }
    }

    pub fn cancel(&self, id: &str) {
        if let Some(cancel) = self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(id) {
            let _ = cancel.send(());
        }
    }

    /// Runs `work` unless it is called off first, which drops it; `None` then.
    pub async fn run<T>(&self, mut ticket: Ticket, work: impl Future<Output = T>) -> Option<T> {
        let done = tokio::select! {
            biased;
            Ok(()) = &mut ticket.cancelled => None,
            done = work => Some(done),
        };
        self.forget(ticket);
        done
    }

    pub fn forget(&self, ticket: Ticket) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&ticket.id);
    }
}

/// A file written beside its destination, so one that breaks off or is called off never replaces
/// a good file. Removed on drop unless it was kept.
struct Partial {
    path: PathBuf,
    kept: bool,
}

impl Partial {
    fn beside(dest: &Path) -> Self {
        let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let path = dest.with_file_name(format!(".{name}.{}.part", uuid::Uuid::new_v4().simple()));
        Self { path, kept: false }
    }

    async fn keep(mut self, dest: &Path) -> std::io::Result<()> {
        tokio::fs::rename(&self.path, dest).await?;
        self.kept = true;
        Ok(())
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        if !self.kept {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Streams a GET of `/api/v1{path}` to `dest` (the save dialog's choice).
pub async fn save_file(backend: &dyn Backend, path: &str, dest: &Path) -> Result<(), String> {
    // The WebUI's transport sends the path with `/api/v1` already on it; adding it again asked
    // the engine for `/api/v1/api/v1/...`, which is a 404.
    let path = api_path(path);
    let reply = backend.download(&path).await.map_err(|e| e.message)?;
    if !(200..300).contains(&reply.status) {
        return Err(format!("the file could not be read (status {})", reply.status));
    }
    let partial = Partial::beside(dest);
    write_stream(reply.body, &partial.path).await.map_err(|e| e.to_string())?;
    partial.keep(dest).await.map_err(|e| e.to_string())
}

async fn write_stream(mut body: ByteStream, dest: &Path) -> std::io::Result<()> {
    let mut file = tokio::fs::File::create(dest).await?;
    while let Some(chunk) = body.next().await {
        file.write_all(&chunk?).await?;
    }
    file.flush().await
}

/// A file path under the API, whether or not it already starts with `/api/v1`.
fn api_path(path: &str) -> String {
    if path.starts_with("/api/v1/") { path.to_string() } else { format!("/api/v1{path}") }
}

/// Saves to a temp file for the default app to open; returns where it went.
pub async fn open_file_path(backend: &dyn Backend, path: &str, filename: &str) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("vizier");
    tokio::fs::create_dir_all(&dir).await.map_err(|e| e.to_string())?;
    let dest = dir.join(safe_filename(filename));
    save_file(backend, path, &dest).await?;
    Ok(dest)
}

/// Pictures of the WebUI in the desktop window, to compare the three platforms' engines
/// (`scripts/parity-compare.mjs`). Debug builds only.
#[cfg(debug_assertions)]
pub mod parity {
    #[cfg(feature = "shell")]
    pub use capture::capture;

    /// The screens compared. `{agent}` is the agent the capture is given.
    pub const ROUTES: [&str; 20] = [
        "/",
        "/agents/new",
        "/{agent}/chat",
        "/{agent}/memory/",
        "/{agent}/artifacts",
        "/{agent}/tasks",
        "/{agent}/triggers",
        "/{agent}/skills",
        "/{agent}/functions",
        "/{agent}/learning",
        "/{agent}/usage",
        "/{agent}/secrets",
        "/{agent}/config",
        "/{agent}/integrations/channels",
        "/{agent}/integrations/mcp",
        "/settings/profile",
        "/settings/appearance",
        "/settings/desktop",
        "/settings/providers",
        "/settings/users",
    ];
    pub const THEMES: [&str; 2] = ["light", "dark"];

    pub fn platform() -> &'static str {
        if cfg!(target_os = "macos") {
            "macos"
        } else if cfg!(windows) {
            "windows"
        } else {
            "linux"
        }
    }

    /// `/chat` → `chat`, and `/` → `home`: a screen's file name, with its theme.
    pub fn file_name(route: &str, theme: &str) -> String {
        let name = route.trim_matches('/').replace("{agent}/", "").replace('/', "-");
        format!("{}-{theme}.png", if name.is_empty() { "home" } else { &name })
    }

    #[cfg(feature = "shell")]
    mod capture {
        use std::{
            path::{Path, PathBuf},
            time::Duration,
        };

        use base64::Engine as _;
        use serde_json::json;
        use tauri::WebviewWindow;
        use super::{ROUTES, THEMES, file_name, platform};
        use crate::browser::{cdp::Cdp, page::window_session};

        /// Long enough for a screen's first data to come in and its entrance to finish.
        const SETTLE: Duration = Duration::from_millis(2500);

        async fn eval(cdp: &Cdp, expression: &str) -> Result<serde_json::Value, String> {
            let answer = cdp
                .call("Runtime.evaluate", json!({ "expression": expression, "returnByValue": true }), None)
                .await
                .map_err(|e| e.message)?;
            Ok(answer["result"]["value"].clone())
        }

        /// Walk [`ROUTES`] in both themes and save a PNG of each to `<workspace>/.runtime/parity/<platform>/`.
        /// The person's theme is put back afterwards. Returns the folder.
        pub async fn capture(window: &WebviewWindow, workspace: &Path, agent: &str) -> Result<PathBuf, String> {
            let dir = workspace.join(".runtime").join("parity").join(platform());
            tokio::fs::create_dir_all(&dir).await.map_err(|e| e.to_string())?;
            let cdp = window_session(window).map_err(|e| e.message)?;
            let origin = eval(&cdp, "location.origin").await?;
            let origin = origin.as_str().ok_or("the window has no origin")?.to_string();
            let kept = eval(&cdp, "localStorage.getItem('vizier.theme')").await?;
            for theme in THEMES {
                eval(&cdp, &format!("localStorage.setItem('vizier.theme', '{theme}')")).await?;
                for route in ROUTES {
                    let url = format!("{origin}{}", route.replace("{agent}", agent));
                    cdp.call("Page.navigate", json!({ "url": url }), None).await.map_err(|e| e.message)?;
                    tokio::time::sleep(SETTLE).await;
                    let shot = cdp
                        .call("Page.captureScreenshot", json!({ "format": "png" }), None)
                        .await
                        .map_err(|e| e.message)?;
                    let png = base64::engine::general_purpose::STANDARD
                        .decode(shot["data"].as_str().unwrap_or_default())
                        .map_err(|e| e.to_string())?;
                    tokio::fs::write(dir.join(file_name(route, theme)), png).await.map_err(|e| e.to_string())?;
                }
            }
            let restore = match kept.as_str() {
                Some(mode) => format!("localStorage.setItem('vizier.theme', {})", json!(mode)),
                None => "localStorage.removeItem('vizier.theme')".to_string(),
            };
            eval(&cdp, &restore).await?;
            cdp.call("Page.navigate", json!({ "url": format!("{origin}/") }), None).await.map_err(|e| e.message)?;
            Ok(dir)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_cancelled_save_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.vz");
        let saves = Saves::default();
        let ticket = saves.ticket("t".into());
        let (started, has_started) = oneshot::channel();
        let work = async {
            let partial = Partial::beside(&dest);
            tokio::fs::write(&partial.path, b"half").await.unwrap();
            started.send(()).unwrap();
            std::future::pending::<()>().await;
            partial.keep(&dest).await.unwrap();
        };
        let (done, ()) = tokio::join!(saves.run(ticket, work), async {
            has_started.await.unwrap();
            saves.cancel("t");
        });
        assert!(done.is_none());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn a_save_called_off_before_it_starts_does_not_run() {
        let saves = Saves::default();
        let ticket = saves.ticket("t".into());
        saves.cancel("t");
        assert!(saves.run(ticket, async {}).await.is_none());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn each_parity_screen_has_its_own_file() {
        let names: std::collections::BTreeSet<_> =
            parity::ROUTES.iter().flat_map(|r| parity::THEMES.map(|t| parity::file_name(r, t))).collect();
        assert_eq!(names.len(), parity::ROUTES.len() * parity::THEMES.len());
        assert!(names.contains("home-dark.png") && names.contains("integrations-mcp-light.png"));
    }

    #[test]
    fn file_paths_get_the_api_prefix_once() {
        assert_eq!(api_path("/api/v1/files/abc"), "/api/v1/files/abc");
        assert_eq!(api_path("/files/abc"), "/api/v1/files/abc");
    }

    #[test]
    fn import_targets() {
        let dir = std::env::temp_dir().join(format!("vizier-import-target-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["pele.vz", "Pele.Vizierfile", "Vizierfile", "notes.txt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        assert!(import_target(&dir.join("pele.vz")));
        assert!(import_target(&dir.join("Pele.Vizierfile")));
        assert!(import_target(&dir.join("Vizierfile")));
        assert!(!import_target(&dir.join("notes.txt")));
        assert!(!import_target(&dir.join("missing.vz")), "only a file that is there");
        assert!(!import_target(&dir), "never a folder");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn deep_links() {
        assert_eq!(deep_link_href("vizier://agents/dp-a/chat").as_deref(), Some("/agents/dp-a/chat"));
        assert_eq!(deep_link_href("vizier:///x").as_deref(), Some("/x"));
        assert_eq!(deep_link_href("https://evil.example"), None);
        assert_eq!(deep_link_href("vizier://http://evil"), None);
    }

    #[test]
    fn navigation_guard() {
        assert!(navigation_allowed("tauri://localhost/agents", None));
        assert!(navigation_allowed("http://tauri.localhost/", None));
        assert!(!navigation_allowed("https://example.com", None));
        assert!(!navigation_allowed("tauri://localhost.evil.com/", None));
        assert!(navigation_allowed("http://localhost:5173/x", Some("http://localhost:5173")));
        assert!(!navigation_allowed("http://localhost:5173/x", None));
        // The configured dev URL arrives with a trailing slash.
        assert!(navigation_allowed("http://localhost:5173/agents/a", Some("http://localhost:5173/")));
        assert!(navigation_allowed("http://localhost:5173/", Some("http://localhost:5173/")));
    }

    #[test]
    fn links_wait_for_the_webui() {
        let nav = Navigator::default();
        assert_eq!(nav.request("/a".into()), None);
        assert_eq!(nav.ready().as_deref(), Some("/a"));
        assert_eq!(nav.request("/b".into()).as_deref(), Some("/b"));
    }

    #[test]
    fn focus_after_a_notification_opens_the_panel_once() {
        let nav = Navigator::default();
        assert_eq!(nav.on_focus(), None);
        nav.note_notification();
        assert_eq!(nav.on_focus().as_deref(), Some("/notifications"));
        assert_eq!(nav.on_focus(), None);
        nav.note_notification();
        nav.clicked();
        assert_eq!(nav.on_focus(), None);
    }

    #[test]
    fn filenames_cannot_escape() {
        assert_eq!(safe_filename("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_filename(""), "file");
    }
}
