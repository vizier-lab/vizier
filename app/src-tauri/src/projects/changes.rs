//! Notices what other programs do to a folder while someone looks at it. Nothing is watched
//! otherwise.

use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant, UNIX_EPOCH},
};

use super::{
    SETTINGS, SETTINGS_LOCAL,
    git::Git,
    host::{Event, ProjectsHost},
    path::Place,
    specs,
};

const EVERY: Duration = Duration::from_secs(2);
/// The window says it still looks more often than this.
const LAPSES: Duration = Duration::from_secs(30);

struct Watch {
    until: Instant,
    open: Vec<String>,
}

#[derive(Default)]
pub struct Watches(Mutex<HashMap<(String, String), Watch>>);

impl Watches {
    fn held(&self) -> std::sync::MutexGuard<'_, HashMap<(String, String), Watch>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The files open now, or None once nobody has looked for a while.
    fn open(&self, key: &(String, String)) -> Option<Vec<String>> {
        let mut held = self.held();
        match held.get(key) {
            Some(watch) if watch.until > Instant::now() => Some(watch.open.clone()),
            _ => {
                held.remove(key);
                None
            }
        }
    }
}

type Look = BTreeMap<String, String>;

fn stamp(path: &Path) -> String {
    std::fs::metadata(path).map_or_else(
        |_| "missing".into(),
        |meta| {
            let at = meta.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
            format!("{} {}", at.as_nanos(), if meta.is_dir() { 0 } else { meta.len() })
        },
    )
}

/// The folder at a glance. A name that begins with a space is not a file's.
fn look(place: &Place, open: &[String]) -> Look {
    let mut look = Look::new();
    if let Some(status) = Git::new(&place.cwd).status() {
        look.insert(" git".into(), format!("{:?} {:?}", status.branch, status.head));
        for file in status.files {
            let stamp = stamp(&place.cwd.join(&file.path));
            look.insert(file.path, format!("{} {stamp}", file.kind));
        }
    }
    let ours = [SETTINGS, SETTINGS_LOCAL, "AGENTS.md", "CLAUDE.md"].map(str::to_string);
    let specs = specs::list(&place.cwd);
    let specs = specs.iter().flat_map(|spec| specs::beside(&place.cwd, spec).into_iter().map(|(_, path)| path).chain([spec.clone()])).collect::<Vec<_>>();
    for name in open.iter().cloned().chain(ours).chain(specs) {
        let found = place.find(&name);
        look.entry(name).or_insert_with(|| stamp(&found.path));
    }
    look.insert(" top".into(), stamp(&place.cwd));
    look
}

fn differs(before: &Look, now: &Look) -> Vec<String> {
    before.keys().chain(now.keys()).filter(|name| before.get(*name) != now.get(*name)).cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect()
}

/// Someone looks at this conversation's folder, with these files open.
pub fn watch(host: &Arc<ProjectsHost>, account: &str, project_id: &str, topic: &str, open: Vec<String>) {
    let key = (project_id.to_string(), topic.to_string());
    let watch = Watch { until: Instant::now() + LAPSES, open };
    if host.watches.held().insert(key.clone(), watch).is_some() {
        return;
    }
    let (host, account) = (host.clone(), account.to_string());
    tokio::spawn(async move {
        let mut before: Option<Look> = None;
        while let Some(open) = host.watches.open(&key) {
            let (asked, account, id, topic) = (host.clone(), account.clone(), key.0.clone(), key.1.clone());
            // The place is asked for each time: the conversation may have moved to a worktree.
            let now = tokio::task::spawn_blocking(move || {
                let store = asked.store(&account)?;
                anyhow::Ok(look(&asked.place(&store, &store.get(&id)?, &topic)?, &open))
            })
            .await;
            if let Ok(Ok(now)) = now {
                if let Some(before) = &before {
                    let paths = differs(before, &now);
                    if !paths.is_empty() {
                        host.tell(Event::changed(&key.0, paths.into_iter().filter(|p| !p.starts_with(' ')).collect()));
                    }
                }
                before = Some(now);
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::git::tests::{commit, repo};

    #[test]
    fn what_a_glance_sees() {
        let dir = repo();
        let place = Place::new(dir.path(), dir.path()).unwrap();
        let glance = |open: &[&str]| look(&place, &open.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let first = glance(&[]);
        assert_eq!(differs(&first, &glance(&[])), [""; 0]);

        std::fs::write(dir.path().join("notes.txt"), "a").unwrap();
        let second = glance(&[]);
        assert_eq!(differs(&first, &second), ["notes.txt"]);
        // Changed again, which git's own status would not say.
        std::fs::write(dir.path().join("notes.txt"), "ab").unwrap();
        let third = glance(&[]);
        assert_eq!(differs(&second, &third), ["notes.txt"]);
        commit(dir.path());
        assert!(differs(&third, &glance(&[])).contains(&" git".to_string()));
        Git::new(dir.path()).switch("other", true).unwrap();
        assert!(differs(&third, &glance(&[])).contains(&" git".to_string()));
    }

    #[test]
    fn without_git_the_open_files_are_seen() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a"), "1").unwrap();
        let place = Place::new(dir.path(), dir.path()).unwrap();
        let first = look(&place, &["a".into()]);
        std::fs::write(dir.path().join("a"), "12").unwrap();
        assert_eq!(differs(&first, &look(&place, &["a".into()])), ["a"]);
    }
}
