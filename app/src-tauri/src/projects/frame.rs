//! Shows an HTML file of a project in a frame. Served from a folder of its own ticket, so the page
//! loads its style sheets, scripts and pictures from the project, and reaches nothing else.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use super::{host::ProjectsHost, path::Place};
use crate::ipc::{AssetReply, PROJECT_FRAME_ORIGIN, app_frame_ticket, percent_decode};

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

fn load(place: &Place, prefix: &str, path: &str) -> Option<AssetReply> {
    let found = place.existing(path).ok()?;
    // What asks before an agent reads it is not handed to a page an agent wrote.
    if found.guard.is_some() || !found.path.is_file() || std::fs::metadata(&found.path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let media = mime_guess::from_path(&found.path).first_or_octet_stream();
    let media = if media.type_() == "text" { format!("{media}; charset=utf-8") } else { media.to_string() };
    let headers = [
        ("content-type", media),
        // On every file: an SVG or a second page opened by a link is a document too.
        ("content-security-policy", policy(prefix)),
        ("x-content-type-options", "nosniff".into()),
        ("cache-control", "no-store".into()),
    ];
    Some(AssetReply { status: 200, headers: headers.map(|(name, value)| (name.to_string(), value)).into(), body: std::fs::read(&found.path).ok()? })
}

impl ProjectsHost {
    /// A GET of `/{ticket}/{file}`, for the account it was opened by. Blocks.
    pub fn frame(self: &Arc<Self>, account: &str, path: &str) -> Option<AssetReply> {
        let ticket = app_frame_ticket(path)?;
        let shown = self.frames.find(ticket).filter(|s| s.account == account)?;
        let store = self.store(account).ok()?;
        let place = self.place(&store, &store.get(&shown.project).ok()?, &shown.topic).ok()?;
        load(&place, &format!("{PROJECT_FRAME_ORIGIN}/{ticket}/"), &percent_decode(&path[ticket.len() + 2..])?)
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
        let get = |account: &str, file: &str| host.frame(account, &format!("/{ticket}/{file}"));

        let page = get("me", "site/a%20page.html").unwrap();
        let header = |name: &str| page.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str()).unwrap();
        assert_eq!((page.body.as_slice(), header("content-type")), (b"<h1>hi</h1>".as_slice(), "text/html; charset=utf-8"));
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
        assert!(host.frame("me", "/nope/site/look.css").is_none());
    }
}
