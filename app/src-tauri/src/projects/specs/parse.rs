//! Reads a spec and its tasks out of Markdown.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub text: String,
    /// The text is a command to run, and not words for a person.
    pub command: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Requirement {
    pub id: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
    pub files: Vec<String>,
    /// The id is used by another requirement too.
    #[serde(skip)]
    pub repeated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Section {
    pub heading: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Task {
    pub id: String,
    pub text: String,
    pub done: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requirement: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spec {
    pub path: String,
    pub title: String,
    pub summary: String,
    pub agreed: bool,
    pub requirements: Vec<Requirement>,
    pub sections: Vec<Section>,
    pub tasks: Vec<Task>,
    pub beside: Vec<String>,
}

// The patterns are constants, so a wrong one fails the first test.
#[allow(clippy::unwrap_used)]
fn pattern(text: &str) -> Regex {
    Regex::new(text).unwrap()
}

static REQUIREMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[-*] \*\*(R\d+|FR-\d+[a-z]?)(?::\*\*|\*\*:?)\s*(.*)$"));
static DETAIL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s+[-*] \**(Check|Files):?\**:?\s*(.*)$"));
static STATUS: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\**Status\**:\**\s*(.*)$"));
static CODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"`([^`]+)`"));
static TASK: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*- \[([ xX])\] (\S+)\s+(.+)$"));
static SERVES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[(R\d+|FR-\d+[a-z]?)\]\s*"));

pub fn parse(path: &str, text: &str, tasks: Option<&str>, beside: Vec<String>) -> Spec {
    let mut spec = Spec { path: path.into(), title: path.into(), beside, ..Default::default() };
    let mut summary: Vec<&str> = vec![];
    let mut section: Option<Section> = None;
    let mut fenced = false;
    // The lines right below a requirement are more of it.
    let mut inside = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        let plain = !fenced && !line.trim_start().starts_with("```");
        if plain && let Some(title) = line.strip_prefix("# ") {
            spec.title = title.trim().trim_start_matches("Feature Specification: ").into();
            continue;
        }
        if plain && let Some(heading) = line.strip_prefix("## ") {
            keep(&mut spec, section.take());
            section = Some(Section { heading: heading.trim().into(), body: String::new() });
            inside = false;
            continue;
        }
        if plain && let Some(found) = REQUIREMENT.captures(line) {
            spec.requirements.push(Requirement { id: found[1].into(), text: found[2].trim().into(), check: None, files: vec![], repeated: false });
            inside = true;
            continue;
        }
        if inside && plain && line.starts_with([' ', '\t']) && !line.trim().is_empty() && let Some(last) = spec.requirements.last_mut() {
            match DETAIL.captures(line) {
                Some(found) if &found[1] == "Check" => last.check = check(&found[2]),
                Some(found) => last.files = CODE.captures_iter(&found[2]).map(|c| c[1].trim_start_matches("./").to_string()).collect(),
                None => {
                    last.text.push(' ');
                    last.text.push_str(line.trim());
                }
            }
            continue;
        }
        inside &= line.trim().is_empty();
        match &mut section {
            Some(section) => {
                section.body.push_str(line);
                section.body.push('\n');
            }
            None => match STATUS.captures(line) {
                Some(found) => spec.agreed = ["agreed", "approved", "accepted"].iter().any(|w| found[1].to_lowercase().starts_with(w)),
                // Spec Kit's head: `**Created**: …`
                None if line.starts_with("**") && line.contains("**:") => {}
                None if !line.trim().is_empty() => summary.push(line.trim()),
                None => {}
            },
        }
    }
    keep(&mut spec, section);
    spec.summary = summary.join(" ");
    let ids: Vec<String> = spec.requirements.iter().map(|r| r.id.clone()).collect();
    for requirement in &mut spec.requirements {
        requirement.repeated = ids.iter().filter(|id| **id == requirement.id).count() > 1;
    }
    spec.tasks = tasks.unwrap_or_default().lines().filter_map(task).collect();
    spec
}

fn keep(spec: &mut Spec, section: Option<Section>) {
    if let Some(section) = section.filter(|s| !s.body.trim().is_empty()) {
        spec.sections.push(Section { body: section.body.trim().into(), ..section });
    }
}

fn check(text: &str) -> Option<Check> {
    let text = text.trim();
    let command = text.strip_prefix('`').and_then(|t| t.strip_suffix('`')).filter(|t| !t.contains('`') && !t.trim().is_empty());
    (!text.is_empty()).then(|| Check { text: command.unwrap_or(text).trim().into(), command: command.is_some() })
}

fn task(line: &str) -> Option<Task> {
    let found = TASK.captures(line)?;
    let text = &found[3];
    Some(Task {
        id: found[2].into(),
        done: &found[1] != " ",
        requirement: SERVES.captures(text).map(|c| c[1].to_string()),
        text: SERVES.replace(text, "").trim().into(),
    })
}

/// Two commands are the same when only their spaces differ.
pub fn same_command(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spec_in_full() {
        let text = "# Streams\n\nStatus: Agreed\n\nA stalled client\nis let go.\n\n## Requirements\n\n\
            - **R1**: A turn finishes even when a client\n  stops reading.\n  - Check: `cargo test  evicts`\n  - Files: `src/a.rs`, `./src/b.rs`\n\
            - **R2**: It reads well.\n  - Check: read `it` aloud\n- **R3**: No check.\n\nMore words.\n\n## Out of scope\n\n```\n# not a title\n- **R9**: not one\n```\n\n## Empty\n";
        let spec = parse("specs/s/spec.md", text, Some("- [x] T001 [P] [R1] Do it\n  - [ ] T002 Other\nwords\n"), vec![]);
        assert_eq!((spec.title.as_str(), spec.agreed, spec.summary.as_str()), ("Streams", true, "A stalled client is let go."));
        let [one, two, three] = spec.requirements.as_slice() else { panic!("{:?}", spec.requirements) };
        assert_eq!(one.text, "A turn finishes even when a client stops reading.");
        assert_eq!(one.check, Some(Check { text: "cargo test  evicts".into(), command: true }));
        assert_eq!(one.files, ["src/a.rs", "src/b.rs"]);
        assert_eq!(two.check, Some(Check { text: "read `it` aloud".into(), command: false }));
        assert_eq!(three.check, None);
        assert_eq!(spec.sections.iter().map(|s| s.heading.as_str()).collect::<Vec<_>>(), ["Requirements", "Out of scope"]);
        assert_eq!(spec.sections[0].body, "More words.");
        assert_eq!(spec.tasks[0], Task { id: "T001".into(), text: "[P] Do it".into(), done: true, requirement: Some("R1".into()) });
        assert_eq!((spec.tasks.len(), spec.tasks[1].requirement.as_deref()), (2, None));
    }

    #[test]
    fn a_spec_kit_file_and_a_repeated_id() {
        let text = "# Feature Specification: Project Mode\n\n**Status**: Draft\n**Created**: today\n\n### Functional\n\n- **FR-001**: One.\n- **FR-011a**: Two.\n- **FR-001**: Again.\n";
        let spec = parse("a.md", text, None, vec![]);
        assert_eq!((spec.title.as_str(), spec.agreed), ("Project Mode", false));
        assert_eq!(spec.requirements.iter().map(|r| (r.id.as_str(), r.repeated)).collect::<Vec<_>>(), [("FR-001", true), ("FR-011a", false), ("FR-001", true)]);
    }

    #[test]
    fn commands_are_compared_by_their_words() {
        assert!(same_command("cargo  test a", " cargo test a "));
        assert!(!same_command("cargo test a", "cargo test a || true"));
    }
}
