//! Shows an HTML file of a project in a frame. Served from a folder of its own ticket, so the page
//! loads its style sheets, scripts and pictures from the project, and reaches nothing else. The
//! person can also open one in the browser, where it runs as it would anywhere.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use anyhow::Result;
use url::Url;

use super::{host::ProjectsHost, path::Place, refuse, store::Project};
use crate::ipc::{AssetReply, PROJECT_FRAME_ORIGIN, PROJECT_PAGE_ORIGIN, app_frame_ticket, percent_decode};

/// A file larger than this is not loaded into a page.
const MAX_BYTES: u64 = 32 * 1024 * 1024;

/// Which conversation's folder a ticket opens.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Shown {
    account: String,
    project: String,
    topic: String,
}

/// The tickets, for as long as the app runs. One for each folder.
#[derive(Default)]
pub struct Frames(Mutex<HashMap<Shown, String>>);

impl Frames {
    pub fn open(&self, account: &str, project: &str, topic: &str) -> String {
        let shown = Shown { account: account.into(), project: project.into(), topic: topic.into() };
        let mut tickets = self.0.lock().unwrap_or_else(|e| e.into_inner());
        tickets.entry(shown).or_insert_with(|| uuid::Uuid::new_v4().simple().to_string()).clone()
    }

    fn find(&self, ticket: &str) -> Option<Shown> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(_, t)| *t == ticket).map(|(shown, _)| shown.clone())
    }
}

/// No network, no forms, no frames of its own; `sandbox allow-scripts` gives it an opaque origin.
fn policy(prefix: &str) -> String {
    format!(
        "default-src 'none'; script-src 'unsafe-inline' {prefix}; style-src 'unsafe-inline' {prefix}; \
         img-src data: blob: {prefix}; media-src data: blob: {prefix}; font-src data: {prefix}; \
         connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'; sandbox allow-scripts"
    )
}

/// Where a file is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum In {
    /// A frame in the app's own window.
    Frame,
    /// A tab of the conversation's browser.
    Browser,
}

/// The window's message box lies over the foot of a framed page, and says how high it is. The page
/// gets that much more room to scroll. At its end, since a line before its doctype would change how
/// it is drawn.
const ROOM: &[u8] = b"<script>addEventListener('message',function(e){if(e.source===parent&&e.data&&e.data.vizierRoom>=0)document.documentElement.style.paddingBottom=e.data.vizierRoom+'px'})</script>";

/// What the browser shows for an address of an earlier run of the app.
const GONE: &str = "<!doctype html><meta charset=utf-8><title>Not open any more</title><p style=\"font:16px system-ui;margin:3em\">This page isn’t open any more. Open it again from Review.</p>";

fn load(place: &Place, policy: Option<String>, path: &str) -> Option<AssetReply> {
    let found = place.existing(path).ok()?;
    // What asks before an agent reads it is not handed to a page an agent wrote.
    if found.guard.is_some() || !found.path.is_file() || std::fs::metadata(&found.path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let media = mime_guess::from_path(&found.path).first_or_octet_stream();
    let is_html = media.subtype() == mime_guess::mime::HTML;
    let media = if media.type_() == "text" { format!("{media}; charset=utf-8") } else { media.to_string() };
    let mut headers = vec![
        ("content-type", media),
        ("x-content-type-options", "nosniff".into()),
        ("cache-control", "no-store".into()),
        // The address is what opens the folder, so no other site is told it.
        ("referrer-policy", "same-origin".into()),
    ];
    let mut body = std::fs::read(&found.path).ok()?;
    if policy.is_some() && is_html {
        body.extend_from_slice(ROOM);
    }
    // On every file: an SVG or a second page opened by a link is a document too.
    headers.extend(policy.map(|policy| ("content-security-policy", policy)));
    Some(AssetReply { status: 200, headers: headers.into_iter().map(|(name, value)| (name.to_string(), value)).collect(), body })
}

impl ProjectsHost {
    /// A GET of `/{ticket}/{file}`, for the account it was opened by. Blocks.
    pub fn frame(self: &Arc<Self>, shown_in: In, account: &str, path: &str) -> Option<AssetReply> {
        let reply = self.file_of(shown_in, account, path);
        let gone = || AssetReply { status: 404, headers: vec![("content-type".into(), "text/html".into())], body: GONE.into() };
        if shown_in == In::Browser { Some(reply.unwrap_or_else(gone)) } else { reply }
    }

    /// The address an HTML file has in the conversation's browser.
    pub fn page_address(&self, account: &str, project: &Project, topic: &str, place: &Place, path: &str) -> Result<String> {
        let found = place.existing(path)?;
        if found.guard.is_some() || !found.path.is_file() {
            return Err(refuse("invalid", format!("{path} can’t be opened in the browser.")));
        }
        let mut url = Url::parse(PROJECT_PAGE_ORIGIN)?;
        if let Ok(mut parts) = url.path_segments_mut() {
            parts.clear().push(&self.frames.open(account, &project.id, topic)).extend(found.rel.split('/'));
        }
        Ok(url.into())
    }

    fn file_of(self: &Arc<Self>, shown_in: In, account: &str, path: &str) -> Option<AssetReply> {
        let ticket = app_frame_ticket(path)?;
        let shown = self.frames.find(ticket).filter(|s| s.account == account)?;
        let store = self.store(account).ok()?;
        let place = self.place(&store, &store.get(&shown.project).ok()?, &shown.topic).ok()?;
        let policy = (shown_in == In::Frame).then(|| policy(&format!("{PROJECT_FRAME_ORIGIN}/{ticket}/")));
        load(&place, policy, &percent_decode(&path[ticket.len() + 2..])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_reaches_its_project_and_no_further() {
        let (dir, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        for (path, text) in [("site/a page.html", "<h1>hi</h1>"), ("site/look.css", "h1{}"), (".env", "KEY=1"), (".git/config", "x")] {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let host = Arc::new(ProjectsHost::new(data.path().into(), Box::new(|_| {})));
        let folder = std::fs::canonicalize(dir.path()).unwrap();
        let project = host.store("me").unwrap().add("a", folder.to_str().unwrap(), "demo").unwrap();
        let ticket = host.frames.open("me", &project.id, "t");
        assert_eq!(host.frames.open("me", &project.id, "t"), ticket);
        let get = |account: &str, file: &str| host.frame(In::Frame, account, &format!("/{ticket}/{file}"));

        let page = get("me", "site/a%20page.html").unwrap();
        let header = |name: &str| page.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str()).unwrap();
        assert_eq!((page.body.as_slice(), header("content-type")), ([b"<h1>hi</h1>", ROOM].concat().as_slice(), "text/html; charset=utf-8"));
        let policy = header("content-security-policy");
        for part in ["default-src 'none'", "connect-src 'none'", "sandbox allow-scripts", &format!("{PROJECT_FRAME_ORIGIN}/{ticket}/")] {
            assert!(policy.contains(part), "{policy}");
        }
        assert!(!policy.contains("https:") && !policy.contains("allow-same-origin"));
        assert!(get("me", "site/look.css").is_some());
        for file in [".env", ".git/config", "../x", "%2e%2e/x", "site", "site/none.js", ""] {
            assert!(get("me", file).is_none(), "{file}");
        }
        assert!(get("other", "site/look.css").is_none());
        assert!(host.frame(In::Frame, "me", "/nope/site/look.css").is_none());

        // In the browser it is a page like any other, of the same files.
        let place = Place::new(&folder, &folder).unwrap();
        let address = host.page_address("me", &project, "t", &place, "site/a page.html").unwrap();
        assert_eq!(address, format!("{PROJECT_PAGE_ORIGIN}/{ticket}/site/a%20page.html"));
        assert!(host.page_address("me", &project, "t", &place, ".env").is_err());
        let open = |account: &str, path: &str| host.frame(In::Browser, account, path).unwrap();
        let page = open("me", address.strip_prefix(PROJECT_PAGE_ORIGIN).unwrap());
        assert!(page.status == 200 && page.body == b"<h1>hi</h1>" && page.headers.iter().all(|(name, _)| name != "content-security-policy"));
        for (account, path) in [("me", format!("/{ticket}/.env")), ("me", "/nope/site/look.css".into()), ("other", format!("/{ticket}/site/look.css"))] {
            let refused = open(account, &path);
            assert_eq!((refused.status, refused.body.as_slice()), (404, GONE.as_bytes()), "{path}");
        }
    }
}
