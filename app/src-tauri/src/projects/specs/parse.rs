//! Reads a spec, and what its plan and tasks say about it, out of Markdown.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use super::decisions::{self, Decision};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub text: String,
    /// The text is a command to run, and not words for a person.
    pub command: bool,
}

/// One case a requirement holds in, proven on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Scenario {
    /// The requirement's id and its place in the list: "FR-001.2".
    pub id: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
}

/// Something that must be true: a requirement, or a success criterion ("SC-001").
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Requirement {
    pub id: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<String>,
    /// Of the requirement itself; with scenarios each has its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
    pub scenarios: Vec<Scenario>,
    pub files: Vec<String>,
    /// The id is used by another requirement too.
    #[serde(skip)]
    pub repeated: bool,
}

/// What is proven, one at a time: a scenario, or a requirement that has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point<'a> {
    pub id: &'a str,
    pub text: &'a str,
    pub check: Option<&'a Check>,
    pub requirement: &'a Requirement,
}

impl Requirement {
    pub fn points(&self) -> Vec<Point<'_>> {
        if self.scenarios.is_empty() {
            return vec![Point { id: &self.id, text: &self.text, check: self.check.as_ref(), requirement: self }];
        }
        self.scenarios.iter().map(|s| Point { id: &s.id, text: &s.text, check: s.check.as_ref(), requirement: self }).collect()
    }

    pub fn is_criterion(&self) -> bool {
        self.id.starts_with("SC-")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Story {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mockup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<String>,
    pub name: String,
    /// A web address, or a path from the spec's folder.
    pub target: String,
}

impl Mockup {
    pub fn is_link(&self) -> bool {
        self.target.starts_with("https://") || self.target.starts_with("http://")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Question {
    pub id: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requirement: Option<String>,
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
    /// It can be done beside the others marked so.
    pub parallel: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requirement: Option<String>,
    /// The heading it is under.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spec {
    pub path: String,
    pub title: String,
    pub summary: String,
    pub agreed: bool,
    pub stories: Vec<Story>,
    pub mockups: Vec<Mockup>,
    pub requirements: Vec<Requirement>,
    pub questions: Vec<Question>,
    pub sections: Vec<Section>,
    pub tasks: Vec<Task>,
    /// There is a plan, so what it leaves out can be said.
    pub planned: bool,
    /// The plan names a check, as one written for this app does.
    pub checked: bool,
    /// What the plan rests on; none where it does not say.
    pub decisions: Option<Vec<Decision>>,
}

// The patterns are constants, so a wrong one fails the first test.
#[allow(clippy::unwrap_used)]
pub(super) fn pattern(text: &str) -> Regex {
    Regex::new(text).unwrap()
}

static REQUIREMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[-*] \*\*(R\d+|(?:FR|SC)-\d+[a-z]?)(?::\*\*|\*\*:?)\s*(.*)$"));
static SCENARIO: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s+\d+[.)]\s+(.+)$"));
static DETAIL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s+[-*] \**(Check|Files):?\**:?\s*(.*)$"));
static STORY: LazyLock<Regex> = LazyLock::new(|| pattern(r"^##+ (US\d+)\s*[-–—:·]\s*(.+?)\s*(?:\((P\d+)\))?\s*$"));
static MOCKUP: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*(?:[-*] )?\**Mockups?:?\**:?\s*\["));
static LINK: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[([^\]]+)\]\(<?([^)>\s]+)>?\)"));
static QUESTION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[-*] \*\*(Q\d+):?\*\*:?\s*(?:\[([^\]]+)\])?:?\s*(.+)$"));
static STATUS: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(\**Status\**:\**\s*)(.*)$"));
static CODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"`([^`]+)`"));
static TASK: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*- \[([ xX])\] (\S+)\s+(.+)$"));
static SERVES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[((?:R|AD)\d+|(?:FR|SC)-\d+[a-z]?)(?:\.\d+)?\]\s*"));
pub(super) static ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(?:(?:R|AD)\d+|(?:FR|SC)-\d+[a-z]?)(?:\.\d+)?\b"));

impl Spec {
    /// Everything that is proven: the requirements, and the decisions the plan rests on.
    pub fn points(&self) -> impl Iterator<Item = Point<'_>> {
        self.requirements.iter().chain(self.decisions.iter().flatten().map(|d| &d.proof)).flat_map(Requirement::points)
    }
}

/// The lines outside code blocks, and whether a line is one of them.
pub(super) fn plain(text: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut fenced = false;
    text.lines().map(move |line| {
        let fence = line.trim_start().starts_with("```");
        fenced ^= fence;
        (line, !fenced && !fence)
    })
}

/// What the lines below belong to.
#[derive(PartialEq)]
enum Under {
    Head,
    Story,
    Questions,
    Section,
}

pub fn parse(path: &str, text: &str, plan: Option<&str>, tasks: Option<&str>) -> Spec {
    let mut spec = Spec { path: path.into(), title: path.into(), planned: plan.is_some(), ..Default::default() };
    let mut summary: Vec<&str> = vec![];
    let mut section: Option<Section> = None;
    let mut under = Under::Head;
    // The lines right below a requirement are more of it.
    let mut inside = false;
    for (line, plain) in plain(text) {
        if plain && let Some(title) = line.strip_prefix("# ") {
            spec.title = title.trim().trim_start_matches("Feature Specification: ").into();
            continue;
        }
        if plain && let Some(found) = STORY.captures(line) {
            keep(&mut spec, section.take());
            spec.stories.push(Story { id: found[1].into(), title: found[2].into(), priority: found.get(3).map(|p| p.as_str().into()), text: String::new() });
            (under, inside) = (Under::Story, false);
            continue;
        }
        if plain && let Some(heading) = line.strip_prefix("## ") {
            keep(&mut spec, section.take());
            section = Some(Section { heading: heading.trim().into(), body: String::new() });
            under = if asks(heading) { Under::Questions } else { Under::Section };
            inside = false;
            continue;
        }
        if plain && let Some(found) = REQUIREMENT.captures(line) {
            let story = spec.stories.last().filter(|_| under == Under::Story).map(|s| s.id.clone());
            spec.requirements.push(Requirement { id: found[1].into(), text: found[2].trim().into(), story, ..Default::default() });
            inside = true;
            continue;
        }
        if plain && under == Under::Questions && let Some(found) = QUESTION.captures(line) {
            let requirement = found.get(2).and_then(|m| ID.find(m.as_str())).map(|m| m.as_str().into());
            spec.questions.push(Question { id: found[1].into(), text: found[3].trim().into(), requirement });
            continue;
        }
        if inside && plain && line.starts_with([' ', '\t']) && !line.trim().is_empty() && let Some(last) = spec.requirements.last_mut() {
            more(last, line);
            continue;
        }
        inside &= line.trim().is_empty();
        if plain && MOCKUP.is_match(line) {
            let story = spec.stories.last().filter(|_| under == Under::Story).map(|s| s.id.clone());
            spec.mockups.extend(LINK.captures_iter(line).map(|m| Mockup { story: story.clone(), name: m[1].trim().into(), target: m[2].into() }));
            continue;
        }
        match under {
            Under::Head => match STATUS.captures(line) {
                Some(found) => spec.agreed = ["agreed", "approved", "accepted"].iter().any(|w| found[2].to_lowercase().starts_with(w)),
                // Spec Kit's head: `**Created**: …`
                None if line.starts_with("**") && line.contains("**:") => {}
                None if !line.trim().is_empty() => summary.push(line.trim()),
                None => {}
            },
            Under::Story => {
                if let Some(story) = spec.stories.last_mut() {
                    story.text.push_str(line);
                    story.text.push('\n');
                }
            }
            Under::Questions | Under::Section => {
                if let Some(section) = &mut section {
                    section.body.push_str(line);
                    section.body.push('\n');
                }
            }
        }
    }
    keep(&mut spec, section);
    spec.summary = summary.join(" ");
    for story in &mut spec.stories {
        story.text = story.text.trim().into();
    }
    let ids: Vec<String> = spec.requirements.iter().map(|r| r.id.clone()).collect();
    for requirement in &mut spec.requirements {
        requirement.repeated = ids.iter().filter(|id| **id == requirement.id).count() > 1;
    }
    spec.decisions = plan.and_then(decisions::read);
    planned(&mut spec, plan.unwrap_or_default());
    spec.tasks = tasks_of(tasks.unwrap_or_default());
    spec
}

/// One more line of a requirement: a case of it, how it is checked, or the rest of its words.
fn more(last: &mut Requirement, line: &str) {
    if let Some(found) = SCENARIO.captures(line) {
        let id = format!("{}.{}", last.id, last.scenarios.len() + 1);
        last.scenarios.push(Scenario { id, text: found[1].trim().into(), check: None });
        return;
    }
    match (DETAIL.captures(line), last.scenarios.last_mut()) {
        (Some(found), Some(scenario)) if &found[1] == "Check" => scenario.check = check(&found[2]),
        (Some(found), None) if &found[1] == "Check" => last.check = check(&found[2]),
        (Some(found), _) => last.files = files(&found[2]),
        (None, scenario) => {
            let text = scenario.map_or(&mut last.text, |s| &mut s.text);
            text.push(' ');
            text.push_str(line.trim());
        }
    }
}

fn files(text: &str) -> Vec<String> {
    CODE.captures_iter(text).map(|c| c[1].trim_start_matches("./").to_string()).collect()
}

/// Reads the plan's two tables: the files that change for each requirement, and the checks.
fn planned(spec: &mut Spec, plan: &str) {
    let mut heading = String::new();
    for (line, plain) in plain(plan) {
        if !plain {
            continue;
        }
        if let Some(text) = line.strip_prefix("## ") {
            heading = text.trim().to_lowercase();
            continue;
        }
        let cells = cells(line);
        match (heading.as_str(), cells.as_slice()) {
            ("what changes", [file, .., serves]) => {
                let files = files(file);
                for id in ID.find_iter(serves) {
                    let id = id.as_str().split('.').next().unwrap_or_default();
                    for r in proofs(spec).filter(|r| r.id == id) {
                        r.files.extend(files.iter().filter(|f| !r.files.contains(f)).cloned().collect::<Vec<_>>());
                    }
                }
            }
            ("checks", [proves, how, ..]) => {
                for id in ID.find_iter(proves) {
                    spec.checked = true;
                    prove(spec, id.as_str(), check(how));
                }
            }
            _ => {}
        }
    }
    // A decision no file is named for rests on what it serves.
    for decision in spec.decisions.iter_mut().flatten().filter(|d| d.proof.files.is_empty()) {
        let served = spec.requirements.iter().filter(|r| decision.serves.iter().any(|id| id.split('.').next() == Some(&r.id)));
        let mut files: Vec<String> = served.flat_map(|r| r.files.clone()).collect();
        files.sort();
        files.dedup();
        decision.proof.files = files;
    }
}

/// Everything a check can prove.
fn proofs(spec: &mut Spec) -> impl Iterator<Item = &mut Requirement> {
    spec.requirements.iter_mut().chain(spec.decisions.iter_mut().flatten().map(|d| &mut d.proof))
}

/// The plan's check of a scenario, or of every one of a requirement that has none yet.
fn prove(spec: &mut Spec, id: &str, check: Option<Check>) {
    for r in proofs(spec) {
        if r.id == id {
            if r.scenarios.is_empty() {
                r.check = check.clone();
            }
            for s in r.scenarios.iter_mut().filter(|s| s.check.is_none()) {
                s.check = check.clone();
            }
        }
        for s in r.scenarios.iter_mut().filter(|s| s.id == id) {
            s.check = check.clone();
        }
    }
}

/// A table row's cells. A `|` in code or after a backslash is part of its cell.
fn cells(line: &str) -> Vec<String> {
    let Some(row) = line.trim().strip_prefix('|') else { return vec![] };
    let row = row.strip_suffix('|').unwrap_or(row);
    let (mut cells, mut cell, mut code, mut escaped) = (vec![], String::new(), false, false);
    for c in row.chars() {
        match c {
            '|' if escaped => {
                cell.pop();
                cell.push(c);
            }
            '|' if !code => cells.push(std::mem::take(&mut cell).trim().to_string()),
            _ => {
                code ^= c == '`';
                cell.push(c);
            }
        }
        escaped = c == '\\';
    }
    cells.push(cell.trim().to_string());
    cells
}

/// Whether a section is where the open questions are.
fn asks(heading: &str) -> bool {
    heading.trim().to_lowercase().starts_with("open question")
}

fn keep(spec: &mut Spec, section: Option<Section>) {
    // The questions are read into something of their own, and are still shown where they stand.
    if let Some(section) = section.filter(|s| !s.body.trim().is_empty() || (asks(&s.heading) && !spec.questions.is_empty())) {
        spec.sections.push(Section { body: section.body.trim().into(), ..section });
    }
}

fn check(text: &str) -> Option<Check> {
    let text = text.trim();
    let command = text.strip_prefix('`').and_then(|t| t.strip_suffix('`')).filter(|t| !t.contains('`') && !t.trim().is_empty());
    let words = text.strip_prefix("Person:").unwrap_or(text);
    (!text.is_empty()).then(|| Check { text: command.unwrap_or(words).trim().into(), command: command.is_some() })
}

fn tasks_of(text: &str) -> Vec<Task> {
    let mut group: Option<String> = None;
    let mut tasks = vec![];
    for (line, plain) in plain(text) {
        if !plain {
            continue;
        }
        if let Some(heading) = line.strip_prefix("## ") {
            group = Some(heading.trim().into());
        }
        if let Some(found) = TASK.captures(line) {
            let text = &found[3];
            let rest = SERVES.replace(text, "").into_owned();
            tasks.push(Task {
                id: found[2].into(),
                done: &found[1] != " ",
                parallel: rest.contains("[P]"),
                requirement: SERVES.captures(text).map(|c| c[1].to_string()),
                text: rest.replacen("[P]", "", 1).trim().into(),
                group: group.clone(),
            });
        }
    }
    tasks
}

/// The spec with `Status: Agreed` in its head.
pub fn agree(text: &str) -> String {
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let head = lines.iter().position(|l| l.starts_with("## ")).unwrap_or(lines.len());
    if let Some(line) = lines[..head].iter_mut().find(|l| STATUS.is_match(l)) {
        *line = STATUS.replace(line, "${1}Agreed").into_owned();
    } else {
        let after = lines[..head].iter().position(|l| l.starts_with("# ")).map_or(0, |i| i + 1);
        lines.splice(after..after, [String::new(), "Status: Agreed".into()]);
    }
    lines.join(end) + end
}

/// The `##` headings of a document.
pub fn outline(text: &str) -> (Option<String>, Vec<String>) {
    let mut title = None;
    let mut headings = vec![];
    for (line, _) in plain(text).filter(|(_, plain)| *plain) {
        if let Some(text) = line.strip_prefix("# ") {
            title.get_or_insert_with(|| text.trim().to_string());
        } else if let Some(text) = line.strip_prefix("## ") {
            headings.push(text.trim().to_string());
        }
    }
    (title, headings)
}

/// Two commands are the same when only their spaces differ.
pub fn same_command(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    const STORIES: &str = "# Dark mode\n\nStatus: Draft\n\nToo bright at night.\n\n## US1 - Keep my theme (P1)\n\nPicked once.\n\nMockup: [Picker](mockups/us1.html), [Board](https://example.com/b)\n\n\
        - **FR-001**: It opens in the last theme.\n  1. GIVEN dark, WHEN reopened,\n     THEN dark\n  2. GIVEN none, THEN the computer's\n- **FR-002**: It stays put.\n\n\
        ## Success criteria\n\n- **SC-001**: Feels instant.\n\n## Edge cases\n\nTwo windows.\n\n## Open questions\n\n- **Q1** [FR-001]: On every device?\n- **Q2**: Which font?\n";

    #[test]
    fn stories_scenarios_and_questions() {
        let spec = parse("specs/d/spec.md", STORIES, None, None);
        assert_eq!(spec.stories, [Story { id: "US1".into(), title: "Keep my theme".into(), priority: Some("P1".into()), text: "Picked once.".into() }]);
        let [one, two, instant] = spec.requirements.as_slice() else { panic!("{:?}", spec.requirements) };
        assert_eq!(one.scenarios.iter().map(|s| (s.id.as_str(), s.text.as_str())).collect::<Vec<_>>(), [("FR-001.1", "GIVEN dark, WHEN reopened, THEN dark"), ("FR-001.2", "GIVEN none, THEN the computer's")]);
        assert_eq!((one.story.as_deref(), two.story.as_deref(), instant.story.as_deref()), (Some("US1"), Some("US1"), None));
        assert_eq!((one.points().len(), two.points().len(), instant.is_criterion()), (2, 1, true));
        assert_eq!(spec.mockups.iter().map(|m| (m.name.as_str(), m.target.as_str(), m.is_link())).collect::<Vec<_>>(), [("Picker", "mockups/us1.html", false), ("Board", "https://example.com/b", true)]);
        assert_eq!(spec.questions.iter().map(|q| (q.id.as_str(), q.requirement.as_deref())).collect::<Vec<_>>(), [("Q1", Some("FR-001")), ("Q2", None)]);
        // What was read into something of its own is not said twice, and the questions keep their place.
        assert_eq!(spec.sections.iter().map(|s| s.heading.as_str()).collect::<Vec<_>>(), ["Edge cases", "Open questions"]);
        assert_eq!(spec.sections[1].body, "");
    }

    #[test]
    fn a_plan_says_how_each_is_checked_and_in_which_files() {
        let plan = "# Plan\n\n## What changes\n\n| File | Change | Serves |\n|---|---|---|\n| `src/a.ts` | New | FR-001, FR-002 |\n| `src/b.ts` | A field | FR-001 |\n\n\
            ## Checks\n\n| Proves | Check |\n|---|---|\n| FR-001.1 | `a | b` |\n| FR-001 | Person: look at it |\n| FR-002, SC-001 | `npm test` |\n";
        let spec = parse("s", STORIES, Some(plan), None);
        let [one, two, instant] = spec.requirements.as_slice() else { panic!() };
        assert_eq!((one.files.as_slice(), two.files.as_slice()), (["src/a.ts".to_string(), "src/b.ts".into()].as_slice(), ["src/a.ts".to_string()].as_slice()));
        assert_eq!(one.scenarios[0].check, Some(Check { text: "a | b".into(), command: true }));
        assert_eq!(one.scenarios[1].check, Some(Check { text: "look at it".into(), command: false }));
        assert_eq!((two.check.clone(), instant.check.clone().unwrap().text), (Some(Check { text: "npm test".into(), command: true }), "npm test".into()));
    }

    #[test]
    fn agreeing_changes_one_line() {
        assert_eq!(agree(STORIES), STORIES.replace("Status: Draft", "Status: Agreed"));
        assert_eq!(agree("# T\r\n\r\n**Status**: Draft\r\n"), "# T\r\n\r\n**Status**: Agreed\r\n");
        assert_eq!(agree("# T\n\nWords.\n\n## A\n\nStatus: open\n"), "# T\n\nStatus: Agreed\n\nWords.\n\n## A\n\nStatus: open\n");
    }

    #[test]
    fn a_spec_in_full() {
        let text = "# Streams\n\nStatus: Agreed\n\nA stalled client\nis let go.\n\n## Requirements\n\n\
            - **R1**: A turn finishes even when a client\n  stops reading.\n  - Check: `cargo test  evicts`\n  - Files: `src/a.rs`, `./src/b.rs`\n\
            - **R2**: It reads well.\n  - Check: read `it` aloud\n- **R3**: No check.\n\nMore words.\n\n## Out of scope\n\n```\n# not a title\n- **R9**: not one\n```\n\n## Empty\n";
        let spec = parse("specs/s/spec.md", text, None, Some("## Setup\n\n- [x] T001 [P] [R1] Do it\n  - [ ] T002 Other\nwords\n"));
        assert_eq!((spec.title.as_str(), spec.agreed, spec.summary.as_str()), ("Streams", true, "A stalled client is let go."));
        let [one, two, three] = spec.requirements.as_slice() else { panic!("{:?}", spec.requirements) };
        assert_eq!(one.text, "A turn finishes even when a client stops reading.");
        assert_eq!(one.check, Some(Check { text: "cargo test  evicts".into(), command: true }));
        assert_eq!(one.files, ["src/a.rs", "src/b.rs"]);
        assert_eq!(two.check, Some(Check { text: "read `it` aloud".into(), command: false }));
        assert_eq!(three.check, None);
        assert_eq!(spec.sections.iter().map(|s| s.heading.as_str()).collect::<Vec<_>>(), ["Requirements", "Out of scope"]);
        assert_eq!(spec.sections[0].body, "More words.");
        assert_eq!(spec.tasks[0], Task { id: "T001".into(), text: "Do it".into(), done: true, parallel: true, requirement: Some("R1".into()), group: Some("Setup".into()) });
        assert_eq!((spec.tasks.len(), spec.tasks[1].requirement.as_deref()), (2, None));
    }

    #[test]
    fn a_spec_kit_file_and_a_repeated_id() {
        let text = "# Feature Specification: Project Mode\n\n**Status**: Draft\n**Created**: today\n\n### Functional\n\n- **FR-001**: One.\n- **FR-011a**: Two.\n- **FR-001**: Again.\n";
        let spec = parse("a.md", text, None, None);
        assert_eq!((spec.title.as_str(), spec.agreed), ("Project Mode", false));
        assert_eq!(spec.requirements.iter().map(|r| (r.id.as_str(), r.repeated)).collect::<Vec<_>>(), [("FR-001", true), ("FR-011a", false), ("FR-001", true)]);
    }

    #[test]
    fn commands_are_compared_by_their_words() {
        assert!(same_command("cargo  test a", " cargo test a "));
        assert!(!same_command("cargo test a", "cargo test a || true"));
    }
}
