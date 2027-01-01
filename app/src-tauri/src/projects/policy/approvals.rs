//! What the person accepted of a project's settings, and their answers to what asked.
//!
//! Trust is in a file's content: a change to it can tighten the rules at once, and loosen them
//! only once the person has accepted that very text, whoever wrote it.

use std::path::Path;

use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};

use super::{
    action::Action,
    decide::{Decision, decide},
    settings::{Policy, Problem, Rule},
};
use crate::projects::{SETTINGS, SETTINGS_LOCAL, git::{Git, worktree}, path::Place, refuse, sha256, store::Store, tools::write_file};

/// What holds before anyone accepted anything: a project can't bring wider rules with it.
const CEILING: &str = r#"{"permissions":{"preset":"balanced"}}"#;

/// Something about the settings for the person to look at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingsChange {
    pub file: &'static str,
    /// Empty where there is nothing to accept.
    pub sha256: String,
    pub widens: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// The settings in force.
pub struct InForce {
    now: Policy,
    held: Policy,
    /// The preset that holds, for people.
    pub preset: String,
    /// Every preset there is to choose.
    pub presets: Vec<String>,
    pub change: Option<SettingsChange>,
    /// The personal file says something nobody accepted.
    local_waits: bool,
    pub warnings: Vec<String>,
}

fn file(place: &Place, name: &str) -> std::path::PathBuf {
    place.find(name).path
}

fn text(path: &Path) -> Option<String> {
    match std::fs::read(path) {
        Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        // There, and unreadable: that is a bad file and not a missing one.
        Err(_) => Some(String::new()),
    }
}

pub fn in_force(store: &Store, project_id: &str, place: &Place) -> Result<InForce> {
    let (shared, local) = (text(&file(place, SETTINGS)), text(&file(place, SETTINGS_LOCAL)));
    let shared_held = store.accepted(project_id, SETTINGS)?.unwrap_or_else(|| CEILING.into());
    let local_held = store.accepted(project_id, SETTINGS_LOCAL)?;
    let (shared, local, local_held) = (shared.as_deref(), local.as_deref(), local_held.as_deref());

    let (now, problem, warnings) = Policy::read(shared, local);
    let held = Policy::read(Some(&shared_held), local_held).0;
    let local_waits = local.is_some() && local != local_held;
    // One file at a time, so each is accepted for what it says itself.
    let widened = |file, text: Option<&str>, from: Policy, to: Policy| {
        let widens = to.widens(&from);
        (!widens.is_empty()).then(|| SettingsChange { file, sha256: sha256(text.unwrap_or_default().as_bytes()), widens, problem: None })
    };
    let change = match problem {
        Some(Problem { file, what, .. }) => Some(SettingsChange { file, sha256: String::new(), widens: vec![], problem: Some(what) }),
        None => shared
            .and_then(|_| widened(SETTINGS, shared, held.clone(), Policy::read(shared, local_held).0))
            .or_else(|| if local_waits { widened(SETTINGS_LOCAL, local, Policy::read(shared.or(Some(CEILING)), local_held).0, now.clone()) } else { None }),
    };
    let presets = Policy::names(shared, local);
    Ok(InForce { presets, preset: if now.base.looser_than(&held.base) { held.preset.clone() } else { now.preset.clone() }, now, held, change, local_waits, warnings })
}

impl InForce {
    pub fn decide(&self, actions: &[Action]) -> Decision {
        let mut decision = decide(&[&self.now, &self.held], actions);
        // Writing the rule would accept the rest of the personal file unseen.
        if self.local_waits && let Decision::Ask { rule, .. } = &mut decision {
            *rule = None;
        }
        decision
    }
}

/// Accepts what a settings file says, if it still says what the person was shown.
pub fn accept(store: &Store, project_id: &str, place: &Place, sha: &str) -> Result<()> {
    for name in [SETTINGS, SETTINGS_LOCAL] {
        if let Some(text) = text(&file(place, name)).filter(|t| sha256(t.as_bytes()) == sha) {
            return store.accept(project_id, name, &text);
        }
    }
    Err(refuse("changed_on_disk", "The settings changed again. Look at them before you accept."))
}

/// The person's “Always allow”: one more rule in their own settings.
pub fn always_allow(store: &Store, project_id: &str, place: &Place, rule: &str) -> Result<()> {
    Rule::parse(rule).map_err(|e| refuse("invalid", e))?;
    change_own(store, project_id, place, |permissions| {
        let allow = permissions.entry("allow").or_insert_with(|| json!([])).as_array_mut()?;
        if !allow.iter().any(|r| r == rule) {
            allow.push(rule.into());
        }
        Some(())
    })
}

/// The preset the person chose, in their own settings.
pub fn choose(store: &Store, project_id: &str, place: &Place, preset: &str) -> Result<()> {
    let (shared, local) = (text(&file(place, SETTINGS)), text(&file(place, SETTINGS_LOCAL)));
    if !Policy::names(shared.as_deref(), local.as_deref()).iter().any(|name| name == preset) {
        return Err(refuse("invalid", format!("There is no preset “{preset}”.")));
    }
    change_own(store, project_id, place, |permissions| {
        permissions.insert("preset".into(), preset.into());
        Some(())
    })
}

/// Changes the person's own settings for them, and accepts the file as it is written.
fn change_own(store: &Store, project_id: &str, place: &Place, change: impl FnOnce(&mut serde_json::Map<String, Value>) -> Option<()>) -> Result<()> {
    let path = file(place, SETTINGS_LOCAL);
    let now = text(&path);
    if now.is_some() && now != store.accepted(project_id, SETTINGS_LOCAL)? {
        return Err(refuse("changed_on_disk", format!("{SETTINGS_LOCAL} changed and was not accepted yet. Accept it first.")));
    }
    let mut settings: Value = match &now {
        Some(text) => serde_json::from_str(text).map_err(|_| refuse("invalid", format!("{SETTINGS_LOCAL} is not valid JSON.")))?,
        None => json!({}),
    };
    let unusable = || refuse("invalid", format!("{SETTINGS_LOCAL} can’t take this change."));
    let permissions = settings.as_object_mut().ok_or_else(unusable)?.entry("permissions").or_insert_with(|| json!({}));
    permissions.as_object_mut().and_then(change).ok_or_else(unusable)?;
    let text = format!("{settings:#}\n");
    write_file(&path, text.as_bytes())?;
    // Theirs alone: it stays out of the project's commits.
    let git = Git::new(&place.root);
    if git.prefix().is_some() {
        worktree::exclude(&git)?;
    }
    store.accept(project_id, SETTINGS_LOCAL, &text)
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    use crate::projects::{git::tests::repo, policy::command};

    struct Rig {
        dir: tempfile::TempDir,
        _data: tempfile::TempDir,
        store: Store,
        place: Place,
    }

    impl Rig {
        fn new() -> Self {
            let (dir, data) = (repo(), tempfile::tempdir().unwrap());
            std::fs::create_dir(dir.path().join(".vizier")).unwrap();
            let place = Place::new(dir.path(), dir.path()).unwrap();
            Self { store: Store::open(data.path()).unwrap(), dir, _data: data, place }
        }

        fn write(&self, file: &str, text: &str) {
            std::fs::write(self.dir.path().join(file), text).unwrap();
        }

        fn now(&self) -> InForce {
            in_force(&self.store, "p", &self.place).unwrap()
        }

        fn ls(&self) -> Decision {
            self.now().decide(&command::read("ls", &self.place))
        }

        fn accept(&self) {
            accept(&self.store, "p", &self.place, &self.now().change.unwrap().sha256).unwrap();
        }
    }

    const FREE: &str = r#"{"permissions":{"preset":"free"}}"#;
    const BALANCED: &str = r#"{"permissions":{"preset":"balanced"}}"#;

    #[test]
    fn wider_waits_and_stricter_does_not() {
        let rig = Rig::new();
        rig.write(SETTINGS, BALANCED);
        let now = rig.now();
        assert_eq!((now.preset.as_str(), now.change), ("balanced", None));

        rig.write(SETTINGS, FREE);
        let now = rig.now();
        assert_eq!(now.preset, "balanced");
        assert_eq!(now.change.unwrap().widens.len(), 2);
        assert!(matches!(rig.ls(), Decision::Ask { .. }));
        rig.accept();
        assert_eq!((rig.now().preset.as_str(), rig.now().change, rig.ls()), ("free", None, Decision::Allow));

        // Tightening holds at once, and loosening back to what was accepted needs no question.
        rig.write(SETTINGS, r#"{"permissions":{"preset":"cautious"}}"#);
        assert_eq!((rig.now().preset.as_str(), rig.now().change.clone()), ("cautious", None));
        rig.write(SETTINGS, FREE);
        assert_eq!(rig.ls(), Decision::Allow);
    }

    #[test]
    fn a_changed_file_is_not_the_one_that_was_shown() {
        let rig = Rig::new();
        rig.write(SETTINGS, FREE);
        let shown = rig.now().change.unwrap().sha256;
        rig.write(SETTINGS, r#"{"permissions":{"preset":"free","allow":["shell:docker *"]}}"#);
        assert!(accept(&rig.store, "p", &rig.place, &shown).is_err());
        assert!(matches!(rig.ls(), Decision::Ask { .. }));
    }

    #[test]
    fn a_broken_or_missing_file_is_cautious_even_after_free() {
        let rig = Rig::new();
        rig.write(SETTINGS, FREE);
        rig.accept();
        rig.write(SETTINGS, "{");
        assert_eq!(rig.now().preset, "cautious");
        assert!(rig.now().change.unwrap().problem.is_some());
        assert!(matches!(rig.ls(), Decision::Ask { .. }));
        std::fs::remove_file(rig.dir.path().join(SETTINGS)).unwrap();
        assert_eq!(rig.now().preset, "cautious");
        assert!(matches!(rig.ls(), Decision::Ask { .. }));
    }

    #[test]
    fn always_allow_writes_a_rule_that_holds() {
        let rig = Rig::new();
        rig.write(SETTINGS, BALANCED);
        let Decision::Ask { rule: Some(rule), .. } = rig.ls() else { panic!() };
        always_allow(&rig.store, "p", &rig.place, &rule).unwrap();
        always_allow(&rig.store, "p", &rig.place, "commit").unwrap();
        assert_eq!((rig.ls(), rig.now().change), (Decision::Allow, None));
        let status = Git::new(rig.dir.path()).status().unwrap();
        assert!(status.files.iter().all(|f| f.path != SETTINGS_LOCAL), "it is kept out of git");
    }

    #[test]
    fn a_project_cannot_turn_the_reviewer_on_and_the_person_can() {
        let rig = Rig::new();
        rig.write(SETTINGS, r#"{"permissions":{"preset":"auto"}}"#);
        assert_eq!((rig.now().preset.as_str(), rig.now().change.unwrap().widens.len()), ("balanced", 1));
        assert!(matches!(rig.ls(), Decision::Ask { review: None, .. }));

        rig.write(SETTINGS, BALANCED);
        choose(&rig.store, "p", &rig.place, "auto").unwrap();
        assert_eq!((rig.now().preset.as_str(), rig.now().change), ("auto", None));
        assert!(matches!(rig.ls(), Decision::Ask { review: Some(_), .. }));
        // A rule written later keeps the choice, and another choice keeps the rule.
        always_allow(&rig.store, "p", &rig.place, "shell:ls").unwrap();
        choose(&rig.store, "p", &rig.place, "balanced").unwrap();
        assert_eq!((rig.now().preset.as_str(), rig.ls()), ("balanced", Decision::Allow));
        assert!(choose(&rig.store, "p", &rig.place, "nope").is_err());
        // Not over something in the file that they have not seen.
        rig.write(SETTINGS_LOCAL, FREE);
        assert!(choose(&rig.store, "p", &rig.place, "auto").is_err());
    }

    #[test]
    fn a_personal_file_someone_else_wrote_waits_too() {
        let rig = Rig::new();
        rig.write(SETTINGS, BALANCED);
        rig.write(SETTINGS_LOCAL, r#"{"permissions":{"allow":["shell:ls"]}}"#);
        // Asked, and with no rule to add to a file nobody has looked at.
        assert!(matches!(rig.ls(), Decision::Ask { rule: None, .. }));
        assert!(always_allow(&rig.store, "p", &rig.place, "commit").is_err());
        assert_eq!(rig.now().change.unwrap().file, SETTINGS_LOCAL);
        rig.accept();
        assert_eq!(rig.ls(), Decision::Allow);
    }

    #[test]
    fn a_new_test_command_is_wider() {
        let rig = Rig::new();
        rig.write(SETTINGS, r#"{"permissions":{"preset":"balanced"},"commands":{"test":["ls"]}}"#);
        assert!(matches!(rig.ls(), Decision::Ask { .. }));
        rig.accept();
        assert_eq!(rig.ls(), Decision::Allow);
    }
}
