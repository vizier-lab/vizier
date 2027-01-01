//! The decisions a plan rests on, and whether the person approved each. Only the window can record it.

use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;
use serde::Serialize;

use super::{
    mockups::Approval,
    parse::{ID, Requirement, Spec, pattern, plain},
};
use crate::projects::{
    epoch_millis,
    path::Place,
    refuse, sha256,
    store::{Evidence, EvidenceKind, Files, Store},
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub name: String,
    pub good: String,
    pub bad: String,
    pub chosen: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Decision {
    pub id: String,
    pub title: String,
    pub serves: Vec<String>,
    pub options: Vec<Choice>,
    pub why: String,
    pub cost: String,
    pub undo: String,
    pub wrong: String,
    /// What else is written under it, as Markdown.
    pub text: String,
    /// It is proven as a requirement is: its words are what would show it is wrong.
    #[serde(skip)]
    pub proof: Requirement,
    /// All of it as written: an approval is for these words.
    #[serde(skip)]
    pub written: String,
}

static DECISION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^### (AD\d+)\s*[-–—:·]\s*(.+?)\s*$"));
static FIELD: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[-*] \**(Serves|Options|Why|Costs us|To undo|Wrong if)\**:\**\s*(.*)$"));
static OPTION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s+[-*] (.+)$"));
static SIDE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s+[-*] \**(Good|Bad)\**:\**\s*(.*)$"));

fn add(to: &mut String, words: &str) {
    if !to.is_empty() && !words.trim().is_empty() {
        to.push(' ');
    }
    to.push_str(words.trim());
}

/// What is under `## Key decisions`; none where the plan has no such heading.
pub fn read(plan: &str) -> Option<Vec<Decision>> {
    let mut found: Option<Vec<Decision>> = None;
    let (mut under, mut field) = (false, String::new());
    for (line, plain) in plain(plan) {
        if plain && let Some(heading) = line.strip_prefix("## ") {
            under = heading.trim().eq_ignore_ascii_case("key decisions");
            if under {
                found.get_or_insert_default();
            }
            continue;
        }
        let Some(decisions) = found.as_mut().filter(|_| under) else { continue };
        if plain && let Some(head) = DECISION.captures(line) {
            decisions.push(Decision { id: head[1].into(), title: head[2].into(), written: line.into(), ..Default::default() });
            field.clear();
            continue;
        }
        let Some(decision) = decisions.last_mut() else { continue };
        decision.written.push('\n');
        decision.written.push_str(line);
        if plain && let Some(start) = FIELD.captures(line) {
            field = start[1].into();
            put(decision, &field, &start[2]);
        } else if plain && field == "Options" && line.starts_with([' ', '\t']) {
            option(decision, line);
        } else if plain && !field.is_empty() && line.starts_with([' ', '\t']) {
            put(decision, &field, line);
        } else {
            if !line.trim().is_empty() {
                field.clear();
            }
            decision.text.push_str(line);
            decision.text.push('\n');
        }
    }
    for decision in found.iter_mut().flatten() {
        decision.text = decision.text.trim().into();
        decision.proof = Requirement { id: decision.id.clone(), text: decision.wrong.clone(), ..Default::default() };
    }
    let ids: Vec<String> = found.iter().flatten().map(|d| d.id.clone()).collect();
    for decision in found.iter_mut().flatten() {
        decision.proof.repeated = ids.iter().filter(|id| **id == decision.id).count() > 1;
    }
    found
}

fn put(decision: &mut Decision, field: &str, words: &str) {
    match field {
        "Serves" => decision.serves.extend(ID.find_iter(words).map(|id| id.as_str().to_string())),
        "Why" => add(&mut decision.why, words),
        "Costs us" => add(&mut decision.cost, words),
        "To undo" => add(&mut decision.undo, words),
        "Wrong if" => add(&mut decision.wrong, words),
        _ => {}
    }
}

fn option(decision: &mut Decision, line: &str) {
    if let Some(side) = SIDE.captures(line)
        && let Some(last) = decision.options.last_mut()
    {
        return add(if &side[1] == "Good" { &mut last.good } else { &mut last.bad }, &side[2]);
    }
    if let Some(item) = OPTION.captures(line) {
        let chosen = item[1].trim_end().ends_with("(chosen)");
        let name = item[1].trim_end().trim_end_matches("(chosen)").trim().trim_matches('*').trim().to_string();
        decision.options.push(Choice { name, chosen, ..Default::default() });
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub decision: Decision,
    pub state: Approval,
    /// It was approved, and says something else now.
    pub changed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    /// What the person asked to change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub sha256: String,
}

/// What an approval is recorded under, beside the ids of requirements.
fn key(id: &str) -> String {
    format!("decision:{id}")
}

fn look(decision: &Decision, evidence: &[Evidence]) -> Shown {
    let sha256 = sha256(decision.written.split_whitespace().collect::<Vec<_>>().join(" ").as_bytes());
    let newest = evidence.iter().find(|e| e.requirement == key(&decision.id));
    let same = newest.filter(|e| e.check_sha256 == sha256);
    let state = match same.map(|e| e.kind) {
        Some(EvidenceKind::Confirmed) => Approval::Approved,
        Some(EvidenceKind::Question) => Approval::Asked,
        _ => Approval::Waiting,
    };
    Shown {
        decision: decision.clone(),
        state,
        changed: state == Approval::Waiting && newest.is_some_and(|e| e.kind == EvidenceKind::Confirmed),
        at: same.map(|e| e.created_at),
        note: same.and_then(|e| e.note.clone()),
        sha256,
    }
}

pub fn shown(spec: &Spec, evidence: &[Evidence]) -> Vec<Shown> {
    spec.decisions.iter().flatten().map(|d| look(d, evidence)).collect()
}

/// The person approves a decision, or with a `note` says what to change in it.
pub fn answer(store: &Store, project_id: &str, place: &Place, path: &str, id: &str, seen: &str, note: Option<&str>) -> Result<()> {
    let spec = super::read(place, path)?;
    let shown = shown(&spec, &[]).into_iter().find(|d| d.decision.id == id).ok_or_else(|| refuse("not_found", format!("The plan has no decision {id}.")))?;
    if shown.sha256 != seen {
        return Err(refuse("changed_on_disk", "The decision changed since you read it. Look at it again."));
    }
    let kind = if note.is_some() { EvidenceKind::Question } else { EvidenceKind::Confirmed };
    let evidence = Evidence { requirement: key(id), kind, run_id: None, note: note.map(str::to_string), check_sha256: shown.sha256, files: Files::new(), created_at: epoch_millis() };
    store.add_evidence(project_id, &spec.path, &evidence)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = "# Plan\n\n## Key decisions\n\nWords before.\n\n### AD1 - Drop a slow client\n\n- Serves: FR-001, FR-003.1\n- Options:\n  - **Drop it** (chosen)\n    - Good: Never\n    - Good: stalls.\n    - Bad: A buffer.\n  - Wait\n    - Bad: The stall.\n- Why: It can't hold\n  otherwise.\n- Costs us: Memory.\n- To undo: Hard.\n- Wrong if: It takes over a second.\n\nMore words.\n\n### AD2 - In memory\n\n- Wrong if: It grows.\n\n## Checks\n\n### AD3 - Not one\n";

    #[test]
    fn a_decision_in_full() {
        let decisions = read(PLAN).unwrap();
        let [one, two] = decisions.as_slice() else { panic!("{decisions:?}") };
        assert_eq!((one.id.as_str(), one.title.as_str(), one.serves.as_slice()), ("AD1", "Drop a slow client", ["FR-001".to_string(), "FR-003.1".into()].as_slice()));
        assert_eq!(one.options, [Choice { name: "Drop it".into(), good: "Never stalls.".into(), bad: "A buffer.".into(), chosen: true }, Choice { name: "Wait".into(), bad: "The stall.".into(), ..Default::default() }]);
        assert_eq!((one.why.as_str(), one.cost.as_str(), one.undo.as_str(), one.wrong.as_str(), one.text.as_str()), ("It can't hold otherwise.", "Memory.", "Hard.", "It takes over a second.", "More words."));
        assert_eq!((two.options.len(), two.proof.text.as_str()), (0, "It grows."));
        assert_eq!(read("# Plan\n\n## Key decisions\n\nNone. It's only wording.\n"), Some(vec![]));
        assert_eq!(read("# Plan\n"), None);
    }

    #[test]
    fn an_approval_is_for_the_words_that_were_read() {
        let (dir, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let folder = dir.path().join("specs/s");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("spec.md"), "# S\n").unwrap();
        let write = |text: &str| std::fs::write(folder.join("plan.md"), text).unwrap();
        write(PLAN);
        const SPEC: &str = "specs/s/spec.md";
        let (store, place) = (Store::open(data.path()).unwrap(), Place::new(dir.path(), dir.path()).unwrap());
        let now = || shown(&super::super::read(&place, SPEC).unwrap(), &store.evidence("p", SPEC).unwrap());
        let say = |id: &str, seen: &str, note: Option<&str>| answer(&store, "p", &place, SPEC, id, seen, note);
        let seen = now()[0].sha256.clone();
        say("AD1", &seen, None).unwrap();
        assert_eq!(now().iter().map(|d| d.state).collect::<Vec<_>>(), [Approval::Approved, Approval::Waiting]);
        write(&PLAN.replace("It grows.", "It shrinks."));
        assert_eq!(now()[0].state, Approval::Approved, "another decision is none of its business");
        write(&PLAN.replace("Memory.", "A lot."));
        assert!(now()[0].state == Approval::Waiting && now()[0].changed);
        assert!(say("AD1", &seen, None).is_err() && say("AD9", &seen, None).is_err());
        say("AD1", &now()[0].sha256, Some("Use “Wait”.")).unwrap();
        assert_eq!((now()[0].state, now()[0].note.as_deref()), (Approval::Asked, Some("Use “Wait”.")));
    }
}
