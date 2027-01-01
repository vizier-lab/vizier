//! The mockups a spec shows, and whether the person approved each. Only the window can record it.

use anyhow::Result;
use serde::Serialize;

use super::parse::{Mockup, Spec};
use crate::projects::{
    epoch_millis,
    path::Place,
    refuse, sha256,
    store::{Evidence, EvidenceKind, Files, Store},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Approval {
    Approved,
    /// The person said what to change, and it has not changed yet.
    Asked,
    Waiting,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub mockup: Mockup,
    /// The file in the project; none for a link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub state: Approval,
    /// It was approved, and is another one now.
    pub changed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    /// Of what is shown: an approval names it, so it is for nothing newer.
    pub sha256: String,
}

/// What an approval is recorded under, beside the ids of requirements.
fn key(target: &str) -> String {
    format!("mockup:{target}")
}

/// The file with the style sheets, scripts and pictures beside it: a change to those changes what
/// the person approved.
fn digest(path: &std::path::Path) -> Option<String> {
    let mut parts = vec![sha256(&std::fs::read(path).ok()?)];
    let mut beside: Vec<_> = std::fs::read_dir(path.parent()?).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e != "html" && e != "htm")).collect();
    beside.sort();
    parts.extend(beside.iter().map(|p| std::fs::read(p).map_or_else(|_| "missing".into(), |bytes| sha256(&bytes))));
    Some(sha256(parts.join(" ").as_bytes()))
}

fn look(place: &Place, spec: &Spec, mockup: &Mockup, evidence: &[Evidence]) -> Shown {
    let (path, digest) = if mockup.is_link() {
        (None, Some(sha256(mockup.target.as_bytes())))
    } else {
        let folder = spec.path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let found = place.inside(&format!("{folder}/{}", mockup.target)).ok().filter(|f| f.guard.is_none());
        (Some(found.as_ref().map_or_else(|| mockup.target.clone(), |f| f.rel.clone())), found.and_then(|f| digest(&f.path)))
    };
    let key = key(&mockup.target);
    let newest = evidence.iter().find(|e| e.requirement == key);
    let same = newest.filter(|e| Some(&e.check_sha256) == digest.as_ref());
    let state = match (&digest, same.map(|e| e.kind)) {
        (None, _) => Approval::Missing,
        (_, Some(EvidenceKind::Confirmed)) => Approval::Approved,
        (_, Some(EvidenceKind::Question)) => Approval::Asked,
        _ => Approval::Waiting,
    };
    Shown {
        mockup: mockup.clone(),
        path,
        state,
        changed: state == Approval::Waiting && newest.is_some_and(|e| e.kind == EvidenceKind::Confirmed),
        at: same.map(|e| e.created_at),
        sha256: digest.unwrap_or_default(),
    }
}

pub fn shown(place: &Place, spec: &Spec, evidence: &[Evidence]) -> Vec<Shown> {
    spec.mockups.iter().map(|m| look(place, spec, m, evidence)).collect()
}

/// The person approves a mockup, or with a `note` says what to change in it.
pub fn answer(store: &Store, project_id: &str, place: &Place, path: &str, target: &str, seen: &str, note: Option<&str>) -> Result<()> {
    let spec = super::read(place, path)?;
    let mockup = spec.mockups.iter().find(|m| m.target == target).ok_or_else(|| refuse("not_found", format!("{path} has no such mockup.")))?;
    let shown = look(place, &spec, mockup, &[]);
    if shown.state == Approval::Missing {
        return Err(refuse("not_found", format!("{target} is not there.")));
    }
    if shown.sha256 != seen {
        return Err(refuse("changed_on_disk", "The mockup changed since you opened it. Look at it again."));
    }
    let kind = if note.is_some() { EvidenceKind::Question } else { EvidenceKind::Confirmed };
    let evidence = Evidence { requirement: key(target), kind, run_id: None, note: note.map(str::to_string), check_sha256: shown.sha256, files: Files::new(), created_at: epoch_millis() };
    store.add_evidence(project_id, &spec.path, &evidence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_approval_lasts_until_the_mockup_changes() {
        let (dir, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let write = |path: &str, text: &str| {
            let path = dir.path().join("specs/s").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("spec.md", "# S\n\nMockup: [A](mockups/a.html), [B](https://example.com/b), [C](../../../out.html)\n");
        write("mockups/a.html", "one");
        let store = Store::open(data.path()).unwrap();
        let place = Place::new(dir.path(), dir.path()).unwrap();
        const SPEC: &str = "specs/s/spec.md";
        let states = || {
            let spec = super::super::read(&place, SPEC).unwrap();
            shown(&place, &spec, &store.evidence("p", SPEC).unwrap()).into_iter().map(|s| s.state).collect::<Vec<_>>()
        };
        let seen = |target: &str| shown(&place, &super::super::read(&place, SPEC).unwrap(), &[]).into_iter().find(|s| s.mockup.target == target).map(|s| s.sha256).unwrap_or_default();
        let say = |target: &str, note: Option<&str>| answer(&store, "p", &place, SPEC, target, &seen(target), note);
        assert_eq!(states(), [Approval::Waiting, Approval::Waiting, Approval::Missing]);
        say("mockups/a.html", None).unwrap();
        say("https://example.com/b", None).unwrap();
        assert_eq!(states()[..2], [Approval::Approved, Approval::Approved]);
        write("mockups/b.html", "another");
        assert_eq!(states()[0], Approval::Approved, "another mockup is none of its business");
        write("mockups/look.css", "x");
        assert_eq!(states()[0], Approval::Waiting);
        say("mockups/a.html", Some("Bigger")).unwrap();
        assert_eq!(states()[0], Approval::Asked);
        write("mockups/a.html", "two");
        assert_eq!(states()[0], Approval::Waiting);
        assert!(answer(&store, "p", &place, SPEC, "mockups/a.html", "older", None).is_err());
        assert!(say("../../../out.html", None).is_err() && say("mockups/z.html", None).is_err());
    }
}
