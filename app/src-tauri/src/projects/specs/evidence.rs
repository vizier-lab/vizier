//! Where each requirement stands, and what says so. An agent can point at a run it made; it can
//! never state a result.

use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};

use super::{
    FOLDER, decisions, documents, mockups,
    parse::{Point, Requirement, Spec, same_command},
};
use crate::projects::{
    epoch_millis,
    git::Git,
    path::{Guard, Place},
    refuse, sha256,
    store::{Checked, Evidence, EvidenceKind, Files, Run, Store},
    walk,
};

/// Stands for every tracked file but the specs, where a requirement names none: ticking a task
/// changes nothing that was proven.
const ALL: &str = "*";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Draft,
    Agreed,
    Building,
    Proven,
    Waiting,
    Broken,
}

/// Where a requirement stands, and each of its points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stood {
    pub whole: Stands,
    pub points: Vec<Stands>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stands {
    pub status: Standing,
    pub why: String,
    /// A person can confirm it, and nobody has.
    pub confirmable: bool,
    /// Its check ran and did not pass; not only that its files changed.
    pub failed: bool,
}

/// What the requirement's files hold now.
pub fn fingerprint(place: &Place, files: &[String]) -> Files {
    if files.is_empty() {
        let digest = Git::new(&place.cwd).tracked_digest(FOLDER).unwrap_or_else(|_| tree(place, &place.cwd, Some(FOLDER)));
        return Files::from([(ALL.into(), digest)]);
    }
    files
        .iter()
        .map(|name| {
            let found = place.find(name);
            let hash = if found.guard == Some(Guard::Outside) {
                "outside".into()
            } else if found.path.is_dir() {
                tree(place, &found.path, None)
            } else {
                std::fs::read(&found.path).map_or_else(|_| "missing".into(), |bytes| sha256(&bytes))
            };
            (name.clone(), hash)
        })
        .collect()
}

fn tree(place: &Place, folder: &std::path::Path, apart: Option<&str>) -> String {
    let mut all = String::new();
    let left_out = |rel: &str| apart.is_some_and(|apart| rel.strip_prefix(apart).is_some_and(|rest| rest.starts_with('/')));
    for entry in walk::entries(&walk::builder(folder, false), &place.cwd).filter(|e| !e.folder && !left_out(&e.rel)) {
        let hash = std::fs::read(&entry.path).map_or_else(|_| "missing".into(), |bytes| sha256(&bytes));
        all.push_str(&format!("{} {hash}\n", entry.rel));
    }
    sha256(all.as_bytes())
}

/// What is proven: the words and their check. Either one changed is another thing to prove.
fn check_sha256(point: &Point) -> String {
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    sha256(format!("{}\n{}", words(point.text), point.check.map(|c| words(&c.text)).unwrap_or_default()).as_bytes())
}

/// What a command checks, read just before it runs: its files are compared with these later.
pub fn checked_by(place: &Place, command: &str) -> Vec<Checked> {
    super::list(&place.cwd)
        .iter()
        .filter_map(|path| super::read(place, path).ok())
        .flat_map(|spec| {
            let points = spec.points().filter(|p| p.check.is_some_and(|c| c.command && same_command(&c.text, command)));
            points.map(|p| Checked { spec: spec.path.clone(), check_sha256: check_sha256(&p), files: fingerprint(place, &p.requirement.files), requirement: p.id.into() }).collect::<Vec<_>>()
        })
        .collect()
}

fn clock(at: i64) -> String {
    let (then, now) = (vizier_core::time::from_millis(at), vizier_core::time::now());
    let same_day = then.date_naive() == now.date_naive();
    then.format(if same_day { "%H:%M" } else { "%-d %b, %H:%M" }).to_string()
}

fn list_of(names: &[&str]) -> String {
    match names {
        [ALL] => "The project’s files".into(),
        [one] => format!("`{one}`"),
        [one, two] => format!("`{one}` and `{two}`"),
        [one, rest @ ..] => format!("`{one}` and {} more", rest.len()),
        [] => String::new(),
    }
}

/// Every requirement with where it stands.
pub fn standing(store: &Store, project_id: &str, place: &Place, spec: &Spec) -> Result<Vec<Stood>> {
    let evidence = store.evidence(project_id, &spec.path)?;
    let runs = store.checks_of(project_id, &place.cwd.to_string_lossy())?;
    spec.requirements
        .iter()
        .map(|r| {
            let points: Vec<Stands> = r.points().iter().map(|p| stands(store, project_id, place, spec, p, &evidence, &runs)).collect::<Result<_>>()?;
            Ok(Stood { whole: whole(r, &points, &evidence), points })
        })
        .collect()
}

fn asked(evidence: &[Evidence], id: &str) -> Option<String> {
    let newest = evidence.iter().find(|e| e.requirement == id).filter(|e| e.kind == EvidenceKind::Question)?;
    Some(newest.note.clone().unwrap_or_else(|| "The agent has a question about it.".into()))
}

/// Where each decision of the plan stands, as its check says.
fn decided(store: &Store, project_id: &str, place: &Place, spec: &Spec, evidence: &[Evidence]) -> Result<Vec<Stands>> {
    let runs = store.checks_of(project_id, &place.cwd.to_string_lossy())?;
    spec.decisions.iter().flatten().map(|d| stands(store, project_id, place, spec, &d.proof.points()[0], evidence, &runs)).collect()
}

/// Something of the plan needs the person: a decision nobody approved, or one whose check failed.
pub fn plan_waits(store: &Store, project_id: &str, place: &Place, spec: &Spec) -> Result<bool> {
    let evidence = store.evidence(project_id, &spec.path)?;
    let unanswered = decisions::shown(spec, &evidence).iter().any(|d| d.state == mockups::Approval::Waiting);
    Ok(unanswered || decided(store, project_id, place, spec, &evidence)?.iter().any(|s| s.failed))
}

/// Where the spec stands for an agent about to follow one of its steps.
pub fn progress(store: &Store, project_id: &str, spec: &Spec) -> Result<Value> {
    let evidence = store.evidence(project_id, &spec.path)?;
    let decisions: Vec<Value> = decisions::shown(spec, &evidence).iter().map(|d| json!({ "id": d.decision.id, "state": d.state, "asked": d.note })).collect();
    Ok(json!({ "path": spec.path, "agreed": spec.agreed, "decisions": decisions }))
}

/// A requirement holds only where every one of its scenarios does.
fn whole(r: &Requirement, points: &[Stands], evidence: &[Evidence]) -> Stands {
    if r.scenarios.is_empty() {
        return points[0].clone();
    }
    if let Some(question) = asked(evidence, &r.id) {
        return Stands { status: Standing::Waiting, why: question, confirmable: false, failed: false };
    }
    let any = |status| points.iter().any(|p| p.status == status);
    let proven = points.iter().filter(|p| p.status == Standing::Proven).count();
    let status = match () {
        () if proven == points.len() => Standing::Proven,
        () if any(Standing::Broken) => Standing::Broken,
        () if any(Standing::Waiting) => Standing::Waiting,
        () if proven > 0 => Standing::Building,
        () => points[0].status,
    };
    Stands { status, why: format!("{proven} of {} scenarios proven.", points.len()), confirmable: false, failed: points.iter().any(|p| p.failed) }
}

fn stands(store: &Store, project_id: &str, place: &Place, spec: &Spec, point: &Point, evidence: &[Evidence], runs: &[Run]) -> Result<Stands> {
    let r = point.requirement;
    let before = if spec.tasks.iter().any(|t| t.done && t.requirement.as_deref() == Some(&r.id)) {
        Standing::Building
    } else if spec.agreed {
        Standing::Agreed
    } else {
        Standing::Draft
    };
    let by_person = point.check.is_none_or(|c| !c.command);
    let say = |status, why: String| Stands { status, why, confirmable: by_person && spec.agreed && status != Standing::Proven, failed: false };
    if r.repeated {
        return Ok(Stands { confirmable: false, ..say(before, format!("The id {} is used more than once, so nothing can prove it.", r.id)) });
    }
    let check = check_sha256(point);
    let proof = evidence.iter().filter(|e| e.requirement == point.id).find(|e| matches!(e.kind, EvidenceKind::Run | EvidenceKind::Confirmed));

    if let Some(question) = asked(evidence, point.id) {
        return Ok(say(Standing::Waiting, question));
    }
    // A check that failed since says more than an older one that passed.
    let latest = runs.iter().find(|run| run.checks.iter().any(|c| c.spec == spec.path && c.requirement == point.id && c.check_sha256 == check));
    if let Some(run) = latest.filter(|run| run.exit_code != Some(0) && proof.is_none_or(|p| p.created_at <= run.started_at)) {
        let code = run.exit_code.map_or_else(|| "did not finish".into(), |code| format!("ended with exit {code}"));
        return Ok(Stands { failed: true, ..say(Standing::Broken, format!("`{}` {code} at {}.", run.command, clock(run.started_at))) });
    }
    let Some(proof) = proof else {
        return Ok(match point.check {
            None => say(before, "No check is written for it.".into()),
            Some(c) if !c.command && spec.agreed => say(Standing::Waiting, "This check is in words, and nobody has confirmed it yet.".into()),
            Some(_) => say(before, "Its check has not run yet.".into()),
        });
    };
    if proof.check_sha256 != check {
        return Ok(say(before, "It, or its check, was changed since it was proven, and the check has not run yet.".into()));
    }
    let now = fingerprint(place, &r.files);
    let changed: Vec<&str> = proof.files.iter().filter(|(name, hash)| now.get(*name) != Some(hash)).map(|(name, _)| name.as_str()).chain(now.keys().filter(|k| !proof.files.contains_key(*k)).map(String::as_str)).collect();
    if !changed.is_empty() {
        return Ok(say(Standing::Broken, format!("{} changed since it was proven at {}.", list_of(&changed), clock(proof.created_at))));
    }
    let why = match (proof.kind, &proof.run_id) {
        (EvidenceKind::Run, Some(id)) => {
            let run = store.run(project_id, id)?;
            let command = run.as_ref().map_or("The check", |r| r.command.as_str());
            let commit = run.as_ref().and_then(|r| r.head.as_deref()).map(|h| format!(", on commit {}", &h[..h.len().min(7)])).unwrap_or_default();
            let at = run.as_ref().map_or(proof.created_at, |r| r.started_at);
            format!("`{command}` ended with exit 0 at {}{commit}. Its files are unchanged since.", clock(at))
        }
        _ => format!("You confirmed it at {}. Its files are unchanged since.", clock(proof.created_at)),
    };
    Ok(say(Standing::Proven, why))
}

fn point<'a>(spec: &'a Spec, id: &str) -> Result<Point<'a>> {
    if let Some(r) = spec.requirements.iter().find(|r| r.id == id && !r.scenarios.is_empty()) {
        let ids: Vec<&str> = r.scenarios.iter().map(|s| s.id.as_str()).collect();
        return Err(refuse("has_scenarios", format!("{id} is proven by its scenarios, one at a time: {}.", ids.join(", "))));
    }
    spec.points().find(|p| p.id == id).ok_or_else(|| refuse("not_found", format!("{} has no requirement {id}.", spec.path)))
}

/// Attaches a run as the proof of a requirement, if it is one.
pub fn attach(store: &Store, project_id: &str, place: &Place, path: &str, id: &str, run_id: &str) -> Result<()> {
    let spec = super::read(place, path)?;
    let point = point(&spec, id)?;
    let r = point.requirement;
    let check = point.check.filter(|c| c.command).ok_or_else(|| refuse("no_check", format!("{id} has no command that checks it, so no run can prove it. A person can confirm it.")))?;
    let run = store.run(project_id, run_id)?.ok_or_else(|| refuse("unknown_run", format!("{run_id} is not a run of this project.")))?;
    if run.cwd != place.cwd.to_string_lossy() {
        return Err(refuse("other_folder", "That run was in another folder than this conversation works in."));
    }
    if !same_command(&run.command, &check.text) {
        return Err(refuse("other_command", format!("That run was `{}`, and the check is `{}`.", run.command, check.text)));
    }
    match run.exit_code {
        Some(0) if run.state == "done" => {}
        Some(code) => return Err(refuse("failed", format!("That run ended with exit {code}."))),
        None => return Err(refuse("not_finished", "That run has no exit code.")),
    }
    let sha = check_sha256(&point);
    let files = fingerprint(place, &r.files);
    // Without it the requirement did not say so yet when the command ran.
    let checked = run.checks.iter().find(|c| c.spec == spec.path && c.requirement == id && c.check_sha256 == sha);
    if checked.is_none_or(|c| c.files != files) {
        return Err(refuse("stale", "The requirement or its files changed since that run. Run the check again."));
    }
    record(store, project_id, &spec, id, EvidenceKind::Run, Some(run_id.into()), None, sha, files)
}

/// The person says it holds.
pub fn confirm(store: &Store, project_id: &str, place: &Place, path: &str, id: &str) -> Result<()> {
    let spec = super::read(place, path)?;
    let point = point(&spec, id)?;
    if point.requirement.repeated || point.check.is_some_and(|c| c.command) {
        return Err(refuse("not_confirmable", format!("{id} is proven by its check, not by saying so.")));
    }
    record(store, project_id, &spec, id, EvidenceKind::Confirmed, None, None, check_sha256(&point), fingerprint(place, &point.requirement.files))
}

/// The agent needs the person for this requirement, or no longer does.
pub fn question(store: &Store, project_id: &str, place: &Place, path: &str, id: &str, question: Option<&str>) -> Result<()> {
    let spec = super::read(place, path)?;
    // A question can be about the whole of it.
    if !spec.requirements.iter().any(|r| r.id == id) {
        point(&spec, id)?;
    }
    let kind = if question.is_some() { EvidenceKind::Question } else { EvidenceKind::Settled };
    record(store, project_id, &spec, id, kind, None, question.map(str::to_string), String::new(), Files::new())
}

#[allow(clippy::too_many_arguments)]
fn record(store: &Store, project_id: &str, spec: &Spec, id: &str, kind: EvidenceKind, run_id: Option<String>, note: Option<String>, check_sha256: String, files: Files) -> Result<()> {
    store.add_evidence(project_id, &spec.path, &Evidence { requirement: id.into(), kind, run_id, note, check_sha256, files, created_at: epoch_millis() })
}

/// Something the person settles before they can agree, or that a document leaves out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Open {
    pub kind: &'static str,
    pub id: String,
    pub text: String,
}

/// What stands between a spec and the person agreeing to it. Specs written without stories or
/// scenarios are not held to having them.
pub fn to_settle(spec: &Spec, mockups: &[mockups::Shown]) -> Vec<Open> {
    let in_scenarios = !spec.stories.is_empty() || spec.requirements.iter().any(|r| !r.scenarios.is_empty());
    let questions = spec.questions.iter().map(|q| Open { kind: "question", id: q.id.clone(), text: q.text.clone() });
    let vague = spec.requirements.iter().filter(|r| in_scenarios && !r.is_criterion() && r.scenarios.is_empty() && r.check.is_none());
    let vague = vague.map(|r| Open { kind: "scenario", id: r.id.clone(), text: "Has no scenario, so nobody can tell when it’s met.".into() });
    let unseen = mockups.iter().filter(|m| m.state != mockups::Approval::Approved).map(|m| {
        let says = match m.state {
            mockups::Approval::Missing => "isn’t there",
            mockups::Approval::Asked => "is waiting for the changes you asked for",
            _ if m.changed => "changed since you approved it",
            _ => "isn’t approved",
        };
        Open { kind: "mockup", id: m.mockup.target.clone(), text: format!("The mockup “{}” {says}.", m.mockup.name) }
    });
    questions.chain(vague).chain(unseen).collect()
}

/// What the plan and the tasks leave out, once there are any.
pub fn gaps(spec: &Spec) -> Vec<Open> {
    let mut gaps = vec![];
    if spec.planned {
        let unchecked = spec.requirements.iter().flat_map(Requirement::points).filter(|p| p.check.is_none());
        gaps.extend(unchecked.map(|p| Open { kind: "check", id: p.id.into(), text: "No check says how to prove it.".into() }));
        // Older plans, and Spec Kit's, are not held to it.
        if spec.checked && spec.decisions.is_none() {
            gaps.push(Open { kind: "decision", id: String::new(), text: "It doesn’t say which decisions it rests on, or that there are none.".into() });
        }
        for d in spec.decisions.iter().flatten() {
            let mut say = |missing: bool, text: &str| missing.then(|| gaps.push(Open { kind: "decision", id: d.id.clone(), text: text.into() }));
            say(d.options.len() < 2, "Has no other option to compare it with.");
            say(d.wrong.is_empty(), "Doesn’t say what would show it’s wrong.");
            say(!d.wrong.is_empty() && d.proof.check.is_none(), "No check says how to find out if it’s wrong.");
        }
        if spec.decisions.is_some() {
            let served = |r: &Requirement| !r.files.is_empty() || spec.decisions.iter().flatten().flat_map(|d| &d.serves).any(|id| id.split('.').next() == Some(&r.id));
            let left = spec.requirements.iter().filter(|r| !r.is_criterion() && !served(r));
            gaps.extend(left.map(|r| Open { kind: "design", id: r.id.clone(), text: "Nothing in the plan is for it.".into() }));
        }
    }
    if !spec.tasks.is_empty() {
        let untouched = spec.requirements.iter().filter(|r| !r.is_criterion() && !spec.tasks.iter().any(|t| t.requirement.as_ref() == Some(&r.id)));
        gaps.extend(untouched.map(|r| Open { kind: "task", id: r.id.clone(), text: "No task is for it.".into() }));
        let astray = spec.tasks.iter().filter(|t| t.requirement.as_ref().is_some_and(|id| !spec.requirements.iter().any(|r| r.id == *id) && !spec.decisions.iter().flatten().any(|d| d.id == *id)));
        gaps.extend(astray.map(|t| Open { kind: "unknown", id: t.id.clone(), text: format!("Is for {}, which is not there.", t.requirement.as_deref().unwrap_or_default()) }));
    }
    gaps
}

/// The person agrees. Refused while something is left to settle.
pub fn agree(store: &Store, project_id: &str, place: &Place, path: &str) -> Result<()> {
    let spec = super::read(place, path)?;
    let open = to_settle(&spec, &mockups::shown(place, &spec, &store.evidence(project_id, &spec.path)?));
    if !open.is_empty() {
        return Err(refuse("not_settled", "There is something left to settle before you can agree."));
    }
    let file = place.existing(path)?.path;
    let text = std::fs::read_to_string(&file)?;
    crate::projects::tools::write_file(&file, super::parse::agree(&text).as_bytes())
}

/// The spec as the window draws it.
pub fn drawn(store: &Store, project_id: &str, place: &Place, spec: &Spec) -> Result<Value> {
    fn with(mut value: Value, stands: &Stands) -> Value {
        value["status"] = json!(stands.status);
        value["why"] = json!(stands.why);
        value["confirmable"] = json!(stands.confirmable);
        value
    }
    let requirements: Vec<Value> = spec
        .requirements
        .iter()
        .zip(standing(store, project_id, place, spec)?)
        .map(|(r, stood)| {
            let mut value = with(json!(r), &stood.whole);
            value["scenarios"] = r.scenarios.iter().zip(&stood.points).map(|(s, stands)| with(json!(s), stands)).collect();
            value
        })
        .collect();
    let evidence = store.evidence(project_id, &spec.path)?;
    let mockups = mockups::shown(place, spec, &evidence);
    let decisions: Vec<Value> = decisions::shown(spec, &evidence)
        .iter()
        .zip(decided(store, project_id, place, spec, &evidence)?)
        .map(|(d, stands)| {
            let mut value = json!(d);
            value["proof"] = with(json!({ "check": d.decision.proof.check, "failed": stands.failed }), &stands);
            value
        })
        .collect();
    Ok(json!({
        "path": spec.path, "title": spec.title, "summary": spec.summary, "agreed": spec.agreed, "stories": spec.stories,
        "requirements": requirements, "questions": spec.questions, "to_settle": to_settle(spec, &mockups), "gaps": gaps(spec),
        "mockups": mockups, "decisions": decisions, "sections": spec.sections, "tasks": spec.tasks, "documents": documents(place, &spec.path),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::{Refused, git::tests::{commit, repo}, store::By};

    const SPEC: &str = "specs/demo/spec.md";
    const TEXT: &str = "# Demo\n\nStatus: Agreed\n\n- **R1**: One.\n  - Check: `grep -q ONE notes.txt`\n  - Files: `notes.txt`\n- **R2**: Two.\n  - Check: `true`\n- **R3**: Three.\n  - Check: it reads well\n  - Files: `notes.txt`\n- **R4**: Four.\n";

    struct Rig {
        dir: tempfile::TempDir,
        _data: tempfile::TempDir,
        store: Store,
        place: Place,
        runs: std::cell::Cell<i64>,
    }

    impl Rig {
        fn new() -> Self {
            let (dir, data) = (repo(), tempfile::tempdir().unwrap());
            std::fs::create_dir_all(dir.path().join("specs/demo")).unwrap();
            std::fs::write(dir.path().join(SPEC), TEXT).unwrap();
            commit(dir.path());
            let place = Place::new(dir.path(), dir.path()).unwrap();
            Self { store: Store::open(data.path()).unwrap(), dir, _data: data, place, runs: Default::default() }
        }

        /// A command that ran and ended so, as `runs.rs` records it.
        fn ran(&self, command: &str, exit_code: Option<i32>) -> String {
            self.runs.set(self.runs.get() + 1);
            let run = Run {
                id: format!("r{}", self.runs.get()), by: By::Agent, command: command.into(), state: "done".into(), exit_code, output: String::new(), truncated: false, duration_ms: None, topic: "t".into(), cwd: self.place.cwd.to_string_lossy().into(),
                head: Some("abcdef123456".into()), checks: checked_by(&self.place, command), started_at: epoch_millis(),
            };
            self.store.add_run("p", &run).unwrap();
            self.store.finish_run(&run).unwrap();
            run.id
        }

        fn attach(&self, id: &str, run: &str) -> &'static str {
            match attach(&self.store, "p", &self.place, SPEC, id, run) {
                Ok(()) => "attached",
                Err(e) => e.downcast_ref::<Refused>().unwrap().status,
            }
        }

        fn stands(&self, at: usize) -> Stands {
            self.stood(at).whole
        }

        fn stood(&self, at: usize) -> Stood {
            let spec = super::super::read(&self.place, SPEC).unwrap();
            standing(&self.store, "p", &self.place, &spec).unwrap()[at].clone()
        }

        fn write(&self, file: &str, text: &str) {
            std::fs::write(self.dir.path().join(file), text).unwrap();
        }
    }

    #[test]
    fn a_run_proves_until_a_file_changes() {
        let rig = Rig::new();
        assert_eq!(rig.stands(0).status, Standing::Agreed);
        let run = rig.ran("grep -q  ONE notes.txt", Some(0));
        assert_eq!(rig.stands(0).status, Standing::Agreed, "a run says nothing until it is attached");
        assert_eq!(rig.attach("R1", &run), "attached");
        let stands = rig.stands(0);
        assert_eq!(stands.status, Standing::Proven);
        assert!(stands.why.contains("exit 0") && stands.why.contains("abcdef1"), "{}", stands.why);
        rig.write("other.txt", "x");
        assert_eq!(rig.stands(0).status, Standing::Proven);
        rig.write("notes.txt", "changed");
        let stands = rig.stands(0);
        assert!(stands.status == Standing::Broken && stands.why.contains("`notes.txt`"), "{stands:?}");
        // The same text again is the same file.
        rig.write("notes.txt", "one\ntwo\n");
        assert_eq!(rig.stands(0).status, Standing::Proven);
    }

    #[test]
    fn what_is_no_proof() {
        let rig = Rig::new();
        assert_eq!(rig.attach("R1", "nope"), "unknown_run");
        assert_eq!(rig.attach("R1", &rig.ran("grep -q ONE notes.txt || true", Some(0))), "other_command");
        assert_eq!(rig.attach("R1", &rig.ran("grep -q ONE notes.txt", Some(1))), "failed");
        assert_eq!(rig.stands(0).status, Standing::Broken);
        assert_eq!(rig.attach("R1", &rig.ran("grep -q ONE notes.txt", None)), "not_finished");
        assert_eq!(rig.attach("R3", &rig.ran("true", Some(0))), "no_check");
        assert_eq!(rig.attach("R9", "r1"), "not_found");
        let run = rig.ran("grep -q ONE notes.txt", Some(0));
        rig.write("notes.txt", "x");
        assert_eq!(rig.attach("R1", &run), "stale");
    }

    #[test]
    fn without_files_any_tracked_change_counts() {
        let rig = Rig::new();
        rig.write("notes.txt", "ONE more");
        assert_eq!(rig.attach("R2", &rig.ran("true", Some(0))), "attached");
        assert_eq!(rig.stands(1).status, Standing::Proven);
        commit(rig.dir.path());
        assert_eq!(rig.stands(1).status, Standing::Proven);
        rig.write("notes.txt", "x");
        assert_eq!(rig.stands(1).status, Standing::Broken);
    }

    #[test]
    fn another_check_is_another_thing_to_prove() {
        let rig = Rig::new();
        rig.attach("R1", &rig.ran("grep -q ONE notes.txt", Some(0)));
        rig.write(SPEC, &TEXT.replace("grep -q ONE", "grep -q TWO"));
        assert_eq!(rig.stands(0).status, Standing::Agreed);
    }

    #[test]
    fn a_later_failure_undoes_it() {
        let rig = Rig::new();
        rig.attach("R1", &rig.ran("grep -q ONE notes.txt", Some(0)));
        rig.ran("grep -q ONE notes.txt", Some(2));
        assert!(rig.stands(0).why.contains("exit 2"));
        rig.attach("R1", &rig.ran("grep -q ONE notes.txt", Some(0)));
        assert_eq!(rig.stands(0).status, Standing::Proven);
    }

    #[test]
    fn words_are_confirmed_by_a_person() {
        let rig = Rig::new();
        let stands = rig.stands(2);
        assert!(stands.status == Standing::Waiting && stands.confirmable);
        assert!(confirm(&rig.store, "p", &rig.place, SPEC, "R1").is_err());
        confirm(&rig.store, "p", &rig.place, SPEC, "R3").unwrap();
        let stands = rig.stands(2);
        assert!(stands.status == Standing::Proven && !stands.confirmable);
        assert!(rig.stands(3).confirmable && rig.stands(3).status == Standing::Agreed);
    }

    #[test]
    fn a_question_waits_until_it_is_settled() {
        let rig = Rig::new();
        question(&rig.store, "p", &rig.place, SPEC, "R1", Some("Which one?")).unwrap();
        assert_eq!((rig.stands(0).status, rig.stands(0).why.as_str()), (Standing::Waiting, "Which one?"));
        question(&rig.store, "p", &rig.place, SPEC, "R1", None).unwrap();
        assert_eq!(rig.stands(0).status, Standing::Agreed);
    }

    #[test]
    fn a_requirement_holds_once_every_scenario_does() {
        let rig = Rig::new();
        rig.write(SPEC, "# Demo\n\nStatus: Agreed\n\n## US1 - One (P1)\n\n- **FR-001**: It works.\n  1. GIVEN a, THEN b\n  2. GIVEN c, THEN d\n- **FR-002**: Vague.\n");
        rig.write("specs/demo/plan.md", "## What changes\n\n| File | Change | Serves |\n|---|---|---|\n| `notes.txt` | x | FR-001 |\n\n## Checks\n\n| Proves | Check |\n|---|---|\n| FR-001.1 | `true` |\n| FR-001.2 | Person: look |\n");
        rig.write("specs/demo/tasks.md", "- [x] T001 [FR-001] Do\n- [ ] T002 [FR-009] Astray\n");
        assert_eq!(rig.stood(0).points.iter().map(|p| p.status).collect::<Vec<_>>(), [Standing::Building, Standing::Waiting]);
        let run = rig.ran("true", Some(0));
        assert_eq!(rig.attach("FR-001", &run), "has_scenarios");
        assert_eq!(rig.attach("FR-001.1", &run), "attached");
        assert_eq!((rig.stands(0).status, rig.stands(0).why.as_str()), (Standing::Waiting, "1 of 2 scenarios proven."));
        confirm(&rig.store, "p", &rig.place, SPEC, "FR-001.2").unwrap();
        assert_eq!(rig.stands(0).status, Standing::Proven);
        question(&rig.store, "p", &rig.place, SPEC, "FR-001", Some("Sure?")).unwrap();
        assert_eq!(rig.stands(0).why, "Sure?");
        question(&rig.store, "p", &rig.place, SPEC, "FR-001", None).unwrap();
        rig.write(SPEC, &std::fs::read_to_string(rig.dir.path().join(SPEC)).unwrap().replace("THEN b", "THEN B"));
        assert_eq!(rig.stood(0).points[0].status, Standing::Building, "other words are another thing to prove");

        let spec = super::super::read(&rig.place, SPEC).unwrap();
        let ids = |open: Vec<Open>| open.into_iter().map(|o| (o.kind, o.id)).collect::<Vec<_>>();
        assert_eq!(ids(to_settle(&spec, &[])), [("scenario", "FR-002".to_string())]);
        assert_eq!(ids(gaps(&spec)), [("check", "FR-002".to_string()), ("decision", String::new()), ("task", "FR-002".into()), ("unknown", "T002".into())]);
        assert!(agree(&rig.store, "p", &rig.place, SPEC).is_err());
        assert!(to_settle(&super::super::parse::parse("s", TEXT, None, None), &[]).is_empty(), "a plain list is not held to scenarios");
    }

    #[test]
    fn a_decision_is_proven_as_a_scenario_is() {
        let rig = Rig::new();
        let plan = "## Key decisions\n\n### AD1 - Keep it\n\n- Serves: R1\n- Options:\n  - Keep (chosen)\n  - Drop\n- Wrong if: It is slow.\n\n### AD2 - Guess\n\n- Options:\n  - One\n\n## Checks\n\n| Proves | Check |\n|---|---|\n| AD1 | `quick` |\n";
        rig.write("specs/demo/plan.md", plan);
        let spec = || super::super::read(&rig.place, SPEC).unwrap();
        let proof = || drawn(&rig.store, "p", &rig.place, &spec()).unwrap()["decisions"][0]["proof"].clone();
        assert_eq!(spec().decisions.unwrap()[0].proof.files, ["notes.txt"], "the files of what it serves");
        assert_eq!((proof()["status"].as_str(), proof()["failed"].as_bool()), (Some("agreed"), Some(false)));
        assert_eq!(rig.attach("AD1", &rig.ran("quick", Some(0))), "attached");
        assert_eq!(proof()["status"], "proven");
        rig.write("notes.txt", "x");
        assert_eq!((proof()["status"].as_str(), proof()["failed"].as_bool()), (Some("broken"), Some(false)), "it may still hold");
        rig.ran("quick", Some(1));
        assert_eq!(proof()["failed"], true);
        assert!(plan_waits(&rig.store, "p", &rig.place, &spec()).unwrap());
        assert_eq!(progress(&rig.store, "p", &spec()).unwrap()["decisions"][1], json!({ "id": "AD2", "state": "waiting", "asked": null }));

        let said: Vec<(&str, String)> = gaps(&spec()).into_iter().filter(|o| o.kind != "check").map(|o| (o.kind, o.id)).collect();
        assert_eq!(said, [("decision", "AD2".to_string()), ("decision", "AD2".into()), ("design", "R2".into()), ("design", "R4".into())]);
        rig.write("specs/demo/plan.md", "## Checks\n\n| Proves | Check |\n|---|---|\n| R2 | `true` |\n");
        assert!(gaps(&spec()).iter().any(|o| o.kind == "decision" && o.id.is_empty()));
        rig.write("specs/demo/plan.md", "# An older plan\n");
        assert!(gaps(&spec()).iter().all(|o| o.kind == "check"));
    }

    #[test]
    fn ticking_a_task_undoes_nothing() {
        let rig = Rig::new();
        rig.write("specs/demo/tasks.md", "- [ ] T001 [R2] Do\n");
        commit(rig.dir.path());
        assert_eq!(rig.attach("R2", &rig.ran("true", Some(0))), "attached");
        rig.write("specs/demo/tasks.md", "- [x] T001 [R2] Do\n");
        assert_eq!(rig.stands(1).status, Standing::Proven);
    }
}
