//! Specs are the project's own Markdown files. What is known beyond them, whether a requirement
//! holds or a mockup or a decision was approved, is worked out each time from what is recorded, and never
//! written down as a claim.

pub mod decisions;
pub mod evidence;
pub mod mockups;
pub mod parse;

use std::path::Path;

use serde::Serialize;

use super::path::Place;

const FOLDER: &str = "specs";
/// The most specs listed, and read to see what a command checks.
const MAX_SPECS: usize = 200;
/// The most contracts and mockups named of one spec.
const MAX_BESIDE: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Plan,
    Research,
    Contract,
    Tasks,
}

/// A document in a spec's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Document {
    pub kind: Kind,
    pub path: String,
    pub title: String,
    pub outline: Vec<String>,
}

/// `specs/<name>/spec.md` and `specs/<name>.md`, from the working folder.
pub fn list(cwd: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(cwd.join(FOLDER)) else { return vec![] };
    let mut found: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if entry.path().join("spec.md").is_file() {
                return Some(format!("{FOLDER}/{name}/spec.md"));
            }
            (name.ends_with(".md") && entry.path().is_file()).then(|| format!("{FOLDER}/{name}"))
        })
        .collect();
    found.sort();
    found.truncate(MAX_SPECS);
    found
}

/// The files in a spec's folder that belong to it, the ones it has.
pub fn beside(cwd: &Path, spec: &str) -> Vec<(Kind, String)> {
    let Some(folder) = spec.strip_suffix("/spec.md") else { return vec![] };
    let mut contracts: Vec<String> = std::fs::read_dir(cwd.join(folder).join("contracts"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(".md"))
        .map(|name| format!("{folder}/contracts/{name}"))
        .collect();
    contracts.sort();
    contracts.truncate(MAX_BESIDE);
    let one = |kind, name: &str| (kind, format!("{folder}/{name}"));
    let mut all = vec![one(Kind::Plan, "plan.md"), one(Kind::Research, "research.md")];
    all.extend(contracts.into_iter().map(|path| (Kind::Contract, path)));
    all.push(one(Kind::Tasks, "tasks.md"));
    all.retain(|(_, path)| cwd.join(path).is_file());
    all
}

/// The spec as written, with what the plan and the tasks in its folder say about it.
pub fn read(place: &Place, path: &str) -> anyhow::Result<parse::Spec> {
    let found = place.existing(path)?;
    let text = std::fs::read_to_string(&found.path)?;
    let of = |name: &str| found.rel.strip_suffix("/spec.md").and_then(|folder| std::fs::read_to_string(place.existing(&format!("{folder}/{name}")).ok()?.path).ok());
    Ok(parse::parse(&found.rel, &text, of("plan.md").as_deref(), of("tasks.md").as_deref()))
}

pub fn documents(place: &Place, spec: &str) -> Vec<Document> {
    beside(&place.cwd, spec)
        .into_iter()
        .filter_map(|(kind, path)| {
            let text = std::fs::read_to_string(place.existing(&path).ok()?.path).ok()?;
            let (title, outline) = parse::outline(&text);
            Some(Document { kind, title: title.unwrap_or_else(|| path.clone()), path, outline })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_in_a_specs_folder() {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in [("spec.md", "# S"), ("tasks.md", "# Tasks\n\n## Setup\n"), ("contracts/b.md", "no title"), ("contracts/a.md", "# A\n\n```\n## no\n```\n## Shape\n"), ("contracts/x.json", "{}"), ("notes.md", "")] {
            let path = dir.path().join("specs/s").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let place = Place::new(dir.path(), dir.path()).unwrap();
        let found: Vec<_> = documents(&place, "specs/s/spec.md").into_iter().map(|d| (d.kind, d.title, d.outline)).collect();
        let want = [(Kind::Contract, "A", vec!["Shape"]), (Kind::Contract, "specs/s/contracts/b.md", vec![]), (Kind::Tasks, "Tasks", vec!["Setup"])];
        assert_eq!(found, want.map(|(k, t, o)| (k, t.to_string(), o.into_iter().map(str::to_string).collect::<Vec<_>>())));
        assert!(documents(&place, "specs/s.md").is_empty());
    }
}
