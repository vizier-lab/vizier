//! Files and folders for the composer's `@`.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde::Serialize;

use super::walk;

/// How long a folder's list is used again: typing a name asks many times.
const FRESH: Duration = Duration::from_secs(10);
const LIMIT: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suggestion {
    pub kind: &'static str,
    pub path: String,
}

struct Listed {
    at: Instant,
    paths: Arc<Vec<(String, bool)>>,
}

#[derive(Default)]
pub struct Suggest(Mutex<HashMap<PathBuf, Listed>>);

impl Suggest {
    fn paths(&self, cwd: &Path) -> Arc<Vec<(String, bool)>> {
        let mut held = self.0.lock().unwrap_or_else(|e| e.into_inner());
        held.retain(|_, listed| listed.at.elapsed() < FRESH);
        if let Some(listed) = held.get(cwd) {
            return listed.paths.clone();
        }
        let paths = Arc::new(walk::entries(&walk::builder(cwd, false), cwd).map(|e| (e.rel, e.folder)).collect::<Vec<_>>());
        held.insert(cwd.into(), Listed { at: Instant::now(), paths: paths.clone() });
        paths
    }

    pub fn find(&self, cwd: &Path, query: &str) -> Vec<Suggestion> {
        rank(&self.paths(cwd), query)
    }
}

/// How well a path answers what was typed; lower is better.
fn score(path: &str, query: &str) -> Option<usize> {
    let path = path.to_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    if name == query {
        return Some(0);
    }
    if name.starts_with(query) {
        return Some(1);
    }
    if name.contains(query) {
        return Some(2);
    }
    if path.contains(query) {
        return Some(3);
    }
    // `srvrs` finds `services/routes.rs`: the letters, in order.
    let mut letters = path.chars();
    query.chars().all(|wanted| letters.any(|c| c == wanted)).then_some(4)
}

fn rank(paths: &[(String, bool)], query: &str) -> Vec<Suggestion> {
    let query = query.trim().trim_start_matches("./").to_lowercase();
    let mut found: Vec<_> = paths.iter().filter_map(|(path, folder)| Some((score(path, &query)?, path.matches('/').count(), path.len(), path, folder))).collect();
    found.sort();
    found.into_iter().take(LIMIT).map(|(.., path, folder)| Suggestion { kind: if *folder { "folder" } else { "path" }, path: path.clone() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_comes_before_the_folder_it_is_in() {
        let paths: Vec<_> = [("agents", true), ("agents/run.rs", false), ("src/agent.rs", false), ("src/my_agent.rs", false), ("zebra", false)].map(|(p, f)| (p.to_string(), f)).into();
        let found = |q: &str| rank(&paths, q).into_iter().map(|s| s.path).collect::<Vec<_>>();
        assert_eq!(found("agent"), ["agents", "src/agent.rs", "src/my_agent.rs", "agents/run.rs"]);
        assert_eq!(found("smyrs"), ["src/my_agent.rs"]);
        assert_eq!(found("")[0], "zebra");
        assert_eq!(found("nothing"), [""; 0]);
    }

    #[test]
    fn ten_thousand_files_are_quick() {
        let paths: Vec<_> = (0..10_000).map(|i| (format!("crates/part-{}/src/module_{i}.rs", i % 50), false)).collect();
        let started = Instant::now();
        let found = rank(&paths, "module_999");
        assert!(found.len() == LIMIT && found[0].path.ends_with("/module_999.rs"), "{found:?}");
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn ignored_files_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        for file in [".gitignore", "a.txt", "target/a.o", ".vizier/worktrees/x/a.txt", ".vizier/settings.json", ".git/a"] {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, if file == ".gitignore" { "target/\n" } else { "" }).unwrap();
        }
        let found: Vec<_> = Suggest::default().find(dir.path(), "a").into_iter().map(|s| s.path).collect();
        assert_eq!(found, ["a.txt"]);
    }
}
