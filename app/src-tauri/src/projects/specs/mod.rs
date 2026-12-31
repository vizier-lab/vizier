//! Specs are the project's own Markdown files. What is known beyond them, whether a requirement
//! holds, is worked out each time from recorded evidence and never written down as a claim.

pub mod evidence;
pub mod parse;

use std::path::Path;

use super::path::Place;

const FOLDER: &str = "specs";
/// The most specs listed, and read to see what a command checks.
const MAX_SPECS: usize = 200;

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

/// The spec as written, with its tasks where it has a folder of its own.
pub fn read(place: &Place, path: &str) -> anyhow::Result<parse::Spec> {
    let found = place.existing(path)?;
    let text = std::fs::read_to_string(&found.path)?;
    let mut beside = vec![];
    let mut tasks = None;
    if let Some(folder) = found.rel.strip_suffix("/spec.md") {
        for name in ["plan.md", "tasks.md"] {
            let rel = format!("{folder}/{name}");
            if let Ok(text) = std::fs::read_to_string(place.cwd.join(&rel)) {
                if name == "tasks.md" {
                    tasks = Some(text);
                }
                beside.push(rel);
            }
        }
    }
    Ok(parse::parse(&found.rel, &text, tasks.as_deref(), beside))
}
