//! The skills a project brings along, and the ones that are always there for working from a
//! spec. A project's own takes the place of a built-in one of the same name.

use std::path::{Path, PathBuf};

use serde::Serialize;

const FOLDERS: &[&str] = &[".agents/skills", ".claude/skills"];

const BUILT_IN: &[(&str, &str)] = &[
    ("specify", include_str!("../../assets/projects/specify.md")),
    ("clarify", include_str!("../../assets/projects/clarify.md")),
    ("plan", include_str!("../../assets/projects/plan.md")),
    ("tasks", include_str!("../../assets/projects/tasks.md")),
    ("implement", include_str!("../../assets/projects/implement.md")),
    ("verify", include_str!("../../assets/projects/verify.md")),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skill {
    pub name: String,
    pub description: String,
    #[serde(skip)]
    pub file: PathBuf,
}

/// A value of the head of a `SKILL.md`.
fn head(text: &str, key: &str) -> Option<String> {
    let head = text.trim_start_matches('\u{feff}').strip_prefix("---")?.split("\n---").next()?;
    let mut lines = head.lines();
    let value = lines.by_ref().find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))?.trim();
    // `>` and `|` say the text is on the lines below.
    let value = if value.starts_with(['>', '|']) { lines.take_while(|l| l.starts_with([' ', '\t'])).map(str::trim).collect::<Vec<_>>().join(" ") } else { value.trim_matches(['"', '\'']).to_string() };
    (!value.is_empty()).then_some(value)
}

/// By name; of two with one name the first folder's.
pub fn list(folder: &Path) -> Vec<Skill> {
    let mut found: Vec<Skill> = vec![];
    for from in FOLDERS {
        let Ok(entries) = std::fs::read_dir(folder.join(from)) else { continue };
        for entry in entries.flatten() {
            let file = entry.path().join("SKILL.md");
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            let name = head(&text, "name").unwrap_or_else(|| entry.file_name().to_string_lossy().into_owned());
            let usable = !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c));
            if usable && !found.iter().any(|s| s.name == name) {
                found.push(Skill { description: head(&text, "description").unwrap_or_default(), name, file });
            }
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// A skill's text, and its folder where it has one.
pub fn read(folder: &Path, name: &str) -> Option<(String, Option<PathBuf>)> {
    if let Some(skill) = list(folder).into_iter().find(|s| s.name == name) {
        return Some((std::fs::read_to_string(&skill.file).ok()?, skill.file.parent().map(Path::to_path_buf)));
    }
    BUILT_IN.iter().find(|(n, _)| *n == name).map(|(_, text)| (text.to_string(), None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_by_name_and_folder() {
        let dir = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let file = dir.path().join(path).join("SKILL.md");
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        write(".agents/skills/hello", "---\nname: hello\ndescription: Say hello\n---\nSay hello.\n");
        write(".claude/skills/hello", "---\nname: hello\ndescription: Another\n---\n");
        write(".claude/skills/release", "---\nname: \"release\"\ndescription: >\n  Cut a\n  release\nother: x\n---\n");
        write(".claude/skills/bare", "no head");
        write(".claude/skills/plan", "---\nname: plan\n---\nTheir plan");
        let found: Vec<_> = list(dir.path()).into_iter().map(|s| (s.name, s.description)).collect();
        let want = [("bare", ""), ("hello", "Say hello"), ("plan", ""), ("release", "Cut a release")];
        assert_eq!(found, want.map(|(n, d)| (n.to_string(), d.to_string())));
        assert!(read(dir.path(), "plan").unwrap().0.contains("Their plan"));
        for (name, text) in BUILT_IN {
            assert_eq!(head(text, "name").as_deref(), Some(*name));
            assert!(read(dir.path(), name).is_some());
        }
        assert!(read(dir.path(), "../x").is_none());
    }
}
