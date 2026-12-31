//! Where each requirement stands, and what says so. An agent can point at a run it made; it can
//! never state a result.

use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};

use super::parse::{Requirement, Spec, same_command};
use crate::projects::{
    epoch_millis,
    git::Git,
    path::{Guard, Place},
    refuse, sha256,
    store::{Checked, Evidence, EvidenceKind, Files, Run, Store},
    walk,
};

/// Stands for every tracked file, where a requirement names none.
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stands {
    pub status: Standing,
    pub why: String,
    /// A person can confirm it, and nobody has.
    pub confirmable: bool,
}

/// What the requirement's files hold now.
pub fn fingerprint(place: &Place, files: &[String]) -> Files {
    if files.is_empty() {
        let digest = Git::new(&place.cwd).tracked_digest().unwrap_or_else(|_| tree(place, &place.cwd));
        return Files::from([(ALL.into(), digest)]);
    }
    files
        .iter()
        .map(|name| {
            let found = place.find(name);
            let hash = if found.guard == Some(Guard::Outside) {
                "outside".into()
            } else if found.path.is_dir() {
                tree(place, &found.path)
            } else {
                std::fs::read(&found.path).map_or_else(|_| "missing".into(), |bytes| sha256(&bytes))
            };
            (name.clone(), hash)
        })
        .collect()
}

fn tree(place: &Place, folder: &std::path::Path) -> String {
    let mut all = String::new();
    for entry in walk::entries(&walk::builder(folder, false), &place.cwd).filter(|e| !e.folder) {
        let hash = std::fs::read(&entry.path).map_or_else(|_| "missing".into(), |bytes| sha256(&bytes));
        all.push_str(&format!("{} {hash}\n", entry.rel));
    }
    sha256(all.as_bytes())
}

fn check_sha256(requirement: &Requirement) -> String {
    let words: Vec<&str> = requirement.check.iter().flat_map(|c| c.text.split_whitespace()).collect();
    sha256(words.join(" ").as_bytes())
}

/// What a command checks, read just before it runs: its files are compared with these later.
pub fn checked_by(place: &Place, command: &str) -> Vec<Checked> {
    super::list(&place.cwd)
        .iter()
        .filter_map(|path| super::read(place, path).ok())
        .flat_map(|spec| {
            let path = spec.path.clone();
            spec.requirements.into_iter().map(move |r| (path.clone(), r))
        })
        .filter(|(_, r)| r.check.as_ref().is_some_and(|c| c.command && same_command(&c.text, command)))
        .map(|(spec, r)| Checked { spec, check_sha256: check_sha256(&r), files: fingerprint(place, &r.files), requirement: r.id })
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
pub fn standing(store: &Store, project_id: &str, place: &Place, spec: &Spec) -> Result<Vec<Stands>> {
    let evidence = store.evidence(project_id, &spec.path)?;
    let runs = store.checks_of(project_id, &place.cwd.to_string_lossy())?;
    spec.requirements.iter().map(|r| stands(store, project_id, place, spec, r, &evidence, &runs)).collect()
}

fn stands(store: &Store, project_id: &str, place: &Place, spec: &Spec, r: &Requirement, evidence: &[Evidence], runs: &[Run]) -> Result<Stands> {
    let before = if spec.tasks.iter().any(|t| t.done && t.requirement.as_deref() == Some(&r.id)) {
        Standing::Building
    } else if spec.agreed {
        Standing::Agreed
    } else {
        Standing::Draft
    };
    let by_person = r.check.as_ref().is_none_or(|c| !c.command);
    let say = |status, why: String| Stands { status, why, confirmable: by_person && spec.agreed && status != Standing::Proven };
    if r.repeated {
        return Ok(Stands { confirmable: false, ..say(before, format!("The id {} is used more than once, so nothing can prove it.", r.id)) });
    }
    let check = check_sha256(r);
    let mine: Vec<&Evidence> = evidence.iter().filter(|e| e.requirement == r.id).collect();
    let proof = mine.iter().find(|e| matches!(e.kind, EvidenceKind::Run | EvidenceKind::Confirmed));

    if let Some(newest) = mine.first().filter(|e| e.kind == EvidenceKind::Question) {
        return Ok(say(Standing::Waiting, newest.note.clone().unwrap_or_else(|| "The agent has a question about it.".into())));
    }
    // A check that failed since says more than an older one that passed.
    let latest = runs.iter().find(|run| run.checks.iter().any(|c| c.spec == spec.path && c.requirement == r.id && c.check_sha256 == check));
    if let Some(run) = latest.filter(|run| run.exit_code != Some(0) && proof.is_none_or(|p| p.created_at <= run.started_at)) {
        let code = run.exit_code.map_or_else(|| "did not finish".into(), |code| format!("ended with exit {code}"));
        return Ok(say(Standing::Broken, format!("`{}` {code} at {}.", run.command, clock(run.started_at))));
    }
    let Some(proof) = proof else {
        return Ok(match &r.check {
            None => say(before, "No check is written for it.".into()),
            Some(c) if !c.command && spec.agreed => say(Standing::Waiting, "This check is in words, and nobody has confirmed it yet.".into()),
            Some(_) => say(before, "Its check has not run yet.".into()),
        });
    };
    if proof.check_sha256 != check {
        return Ok(say(before, "Its check was changed since it was proven, and has not run yet.".into()));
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

fn requirement<'a>(spec: &'a Spec, id: &str) -> Result<&'a Requirement> {
    spec.requirements.iter().find(|r| r.id == id).ok_or_else(|| refuse("not_found", format!("{} has no requirement {id}.", spec.path)))
}

/// Attaches a run as the proof of a requirement, if it is one.
pub fn attach(store: &Store, project_id: &str, place: &Place, path: &str, id: &str, run_id: &str) -> Result<()> {
    let spec = super::read(place, path)?;
    let r = requirement(&spec, id)?;
    let check = r.check.as_ref().filter(|c| c.command).ok_or_else(|| refuse("no_check", format!("{id} has no command that checks it, so no run can prove it. A person can confirm it.")))?;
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
    let sha = check_sha256(r);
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
    let r = requirement(&spec, id)?;
    if r.repeated || r.check.as_ref().is_some_and(|c| c.command) {
        return Err(refuse("not_confirmable", format!("{id} is proven by its check, not by saying so.")));
    }
    record(store, project_id, &spec, id, EvidenceKind::Confirmed, None, None, check_sha256(r), fingerprint(place, &r.files))
}

/// The agent needs the person for this requirement, or no longer does.
pub fn question(store: &Store, project_id: &str, place: &Place, path: &str, id: &str, question: Option<&str>) -> Result<()> {
    let spec = super::read(place, path)?;
    requirement(&spec, id)?;
    let kind = if question.is_some() { EvidenceKind::Question } else { EvidenceKind::Settled };
    record(store, project_id, &spec, id, kind, None, question.map(str::to_string), String::new(), Files::new())
}

#[allow(clippy::too_many_arguments)]
fn record(store: &Store, project_id: &str, spec: &Spec, id: &str, kind: EvidenceKind, run_id: Option<String>, note: Option<String>, check_sha256: String, files: Files) -> Result<()> {
    store.add_evidence(project_id, &spec.path, &Evidence { requirement: id.into(), kind, run_id, note, check_sha256, files, created_at: epoch_millis() })
}

/// The spec as the window draws it.
pub fn drawn(store: &Store, project_id: &str, place: &Place, spec: &Spec) -> Result<Value> {
    let requirements: Vec<Value> = spec
        .requirements
        .iter()
        .zip(standing(store, project_id, place, spec)?)
        .map(|(r, stands)| {
            let mut value = json!(r);
            value["status"] = json!(stands.status);
            value["why"] = json!(stands.why);
            value["confirmable"] = json!(stands.confirmable);
            value
        })
        .collect();
    Ok(json!({
        "path": spec.path, "title": spec.title, "summary": spec.summary, "agreed": spec.agreed, "requirements": requirements,
        "sections": spec.sections, "tasks": spec.tasks, "beside": spec.beside,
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
}
