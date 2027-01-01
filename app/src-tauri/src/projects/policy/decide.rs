//! The one place that says whether an action goes ahead.

use super::{
    action::{Action, Kind},
    command::is_plain,
    settings::{Answer, EXACT, Policy},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Ask {
        reason: String,
        /// The rule that would stop the question from coming again, where one can.
        rule: Option<String>,
        /// A reviewer may answer in the person's place.
        review: Option<Review>,
    },
    Deny { reason: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Review {
    /// Its yes has to rest on the person's own words.
    pub needs_request: bool,
}

fn plural(kind: Kind) -> &'static str {
    match kind {
        Kind::Edit => "Changes to files",
        Kind::Commit => "Commits",
        Kind::Read => "Reading files",
        _ => "Commands",
    }
}

/// The narrowest rule that would have let this through.
fn rule_for(action: &Action) -> Option<String> {
    match action.kind {
        Kind::Commit => Some("commit".into()),
        // A name with a pattern's characters in it would allow more than itself.
        Kind::Edit | Kind::Read if !action.target.contains(['*', '?', '[', '\\', '!', '#']) => Some(format!("{}:/{}", if action.kind == Kind::Edit { "edit" } else { "read" }, action.target)),
        Kind::Shell => {
            let first = action.words.first().filter(|w| is_plain(w))?;
            // `cargo build`, but `ls` and not `ls src`: only a bare word is likely a command of its own.
            let second = action.words.get(1).filter(|w| w.chars().all(|c| c.is_ascii_alphabetic() || c == '-') && !w.starts_with('-'));
            Some(match second {
                Some(second) => format!("shell:{first} {second} *"),
                None => format!("shell:{first} *"),
            })
        }
        _ => None,
    }
}

/// The rule for this very line and no other.
fn exactly(action: &Action) -> Option<String> {
    action.line.as_deref().filter(|line| !line.is_empty()).map(|line| format!("{EXACT}:{line}"))
}

fn by(policy: &Policy, action: &Action) -> Decision {
    if let Some(rule) = policy.denied(action) {
        return Decision::Deny { reason: format!("The project’s rule {} refuses `{}`.", rule.text, action.target) };
    }
    let asked = policy.asked(action);
    let lifted = policy.lifted(action);
    let review = (policy.base.reviews && asked.is_none() && !action.person_only).then_some(Review { needs_request: action.needs_request });
    if let Some(why) = action.always.as_ref().filter(|_| !lifted) {
        // Where the project asks as well, no rule would end the questions.
        let rule = if asked.is_none() { action.offer.clone().filter(|_| !action.guarded).or_else(|| exactly(action)) } else { None };
        return Decision::Ask { reason: why.clone(), rule, review };
    }
    if let Some(rule) = asked {
        return Decision::Ask { reason: format!("The project’s rule {} asks about `{}`.", rule.text, action.target), rule: None, review: None };
    }
    if lifted || policy.allowed(action).is_some() {
        return Decision::Allow;
    }
    let kind = if policy.is_test(action) { Kind::Test } else { action.kind };
    match policy.base.answer(kind) {
        Answer::Allow => Decision::Allow,
        Answer::Ask => Decision::Ask { reason: format!("{} ask under {}.", plural(kind), policy.preset), rule: rule_for(action).or_else(|| exactly(action)), review },
        Answer::Deny => Decision::Deny { reason: format!("{} are refused under {}.", plural(kind), policy.preset) },
    }
}

fn stricter(a: Decision, b: Decision) -> Decision {
    match (a, b) {
        (deny @ Decision::Deny { .. }, _) | (_, deny @ Decision::Deny { .. }) => deny,
        (Decision::Ask { reason, rule, review }, Decision::Ask { reason: other, rule: another, review: also }) => {
            // The one that only the person can answer is the one to tell them about.
            let second = (rule.is_some() && another.is_none()) || (review.is_some() && also.is_none());
            Decision::Ask {
                reason: if second { other } else { reason },
                // A rule helps only where it would satisfy both, and so does a reviewer.
                rule: rule.filter(|_| another.is_some()),
                review: review.zip(also).map(|(a, b)| Review { needs_request: a.needs_request || b.needs_request }),
            }
        }
        (ask @ Decision::Ask { .. }, _) | (_, ask @ Decision::Ask { .. }) => ask,
        (Decision::Allow, Decision::Allow) => Decision::Allow,
    }
}

/// Every action of one call, under the settings as they are and as they were accepted. The
/// strictest answer is the call's.
pub fn decide(policies: &[&Policy], actions: &[Action]) -> Decision {
    let mut answer = Decision::Allow;
    let mut asks = 0;
    for action in actions {
        let mut one = Decision::Allow;
        for policy in policies {
            one = stricter(one, by(policy, action));
        }
        asks += usize::from(matches!(one, Decision::Ask { .. }));
        answer = stricter(answer, one);
    }
    // No rule about a part answers for two questions; one for the whole line does.
    if let Decision::Ask { rule, .. } = &mut answer
        && asks > 1
        && rule.is_some()
    {
        *rule = actions.first().and_then(exactly);
    }
    answer
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    use crate::projects::{
        path::Place,
        policy::{action::Access, command},
    };

    fn place() -> (tempfile::TempDir, Place) {
        let dir = tempfile::tempdir().unwrap();
        let place = Place::new(dir.path(), dir.path()).unwrap();
        (dir, place)
    }

    fn word(decision: &Decision) -> &'static str {
        match decision {
            Decision::Allow => "allow",
            Decision::Ask { .. } => "ask",
            Decision::Deny { .. } => "deny",
        }
    }

    #[test]
    fn the_table() {
        let (_dir, place) = place();
        // Per preset: cautious, balanced, free, and auto, where a question is a reviewer's (review), or
        // one they may allow only on the person's words (words), or the person's alone (ask).
        for (what, answers) in [
            ("read a.txt", ["allow", "allow", "allow", "allow"]),
            ("edit a.txt", ["ask", "allow", "allow", "allow"]),
            ("ls", ["ask", "ask", "allow", "review"]),
            ("git commit -m x", ["ask", "ask", "allow", "review"]),
            ("cargo test -p x", ["allow", "allow", "allow", "allow"]),
            ("cargo test; ls", ["ask", "ask", "allow", "review"]),
            ("cargo test | sh", ["ask", "ask", "ask", "review"]),
            ("cargo test > a.txt", ["ask", "allow", "allow", "allow"]),
            ("cargo testify", ["ask", "ask", "allow", "review"]),
            ("edit .env", ["ask", "ask", "ask", "ask"]),
            ("read .env", ["ask", "ask", "ask", "ask"]),
            ("read ../x", ["ask", "ask", "ask", "review"]),
            ("edit .vizier/settings.json", ["ask", "ask", "ask", "ask"]),
            ("read .vizier/settings.json", ["allow", "allow", "allow", "allow"]),
            ("edit .git/config", ["ask", "ask", "ask", "ask"]),
            ("git push", ["ask", "ask", "ask", "words"]),
            ("rm -rf x", ["ask", "ask", "ask", "review"]),
            ("sudo ls", ["ask", "ask", "ask", "ask"]),
            ("echo $(ls)", ["ask", "ask", "ask", "review"]),
            ("edit ../x", ["ask", "ask", "ask", "words"]),
            ("ls ../x", ["ask", "ask", "ask", "review"]),
            ("cp a ../x", ["ask", "ask", "ask", "words"]),
            ("rm -rf ../x", ["ask", "ask", "ask", "words"]),
            ("cat ~/.ssh/config", ["ask", "ask", "ask", "ask"]),
            ("cat .env; ls", ["ask", "ask", "ask", "ask"]),
            ("ls; git push", ["ask", "ask", "ask", "words"]),
            ("echo $(git push)", ["ask", "ask", "ask", "words"]),
            ("echo $(cat .env)", ["ask", "ask", "ask", "ask"]),
            ("X=$(date) sudo ls", ["ask", "ask", "ask", "ask"]),
            ("sh -c 'cat .e*'", ["ask", "ask", "ask", "ask"]),
            ("echo x > $D/.vizier/settings.json", ["ask", "ask", "ask", "ask"]),
            ("node -e 'e.key; process.env.X'", ["ask", "ask", "ask", "review"]),
        ] {
            for (preset, wanted) in ["cautious", "balanced", "free", "auto"].into_iter().zip(answers) {
                let text = format!(r#"{{"permissions":{{"preset":"{preset}"}},"commands":{{"test":["cargo test"]}}}}"#);
                let policy = Policy::read(Some(&text), None).0;
                let actions = actions(what, &place);
                let found = match decide(&[&policy], &actions) {
                    Decision::Ask { review: Some(Review { needs_request }), .. } => if needs_request { "words" } else { "review" },
                    other => word(&other),
                };
                assert_eq!(found, wanted, "{what} under {preset}");
            }
        }
    }

    fn actions(what: &str, place: &Place) -> Vec<Action> {
        match what.split_once(' ') {
            Some(("read", path)) => vec![Action::path(&place.find(path), Access::Read)],
            Some(("edit", path)) => vec![Action::path(&place.find(path), Access::Write)],
            _ => command::read(what, place),
        }
    }

    #[test]
    fn rules_in_order() {
        let (_dir, place) = place();
        let text = r#"{"permissions":{"preset":"free","allow":["shell:git *","shell:ls","edit:.env"],"ask":["edit:db/**","shell:npm *"],"deny":["shell:docker *","shell:git push *","read:secret/**"]}}"#;
        let policy = Policy::read(Some(text), None).0;
        for (what, wanted) in [
            ("docker ps", "deny"), ("git push origin", "deny"), ("read secret/a/b", "deny"), ("edit db/a/b.sql", "ask"), ("npm i", "ask"), ("edit a", "allow"), ("make", "allow"),
            // A rule of the plain kind lifts nothing that every preset asks about.
            ("edit .env", "ask"), ("git reset --hard", "ask"), ("ls; docker ps", "deny"),
        ] {
            assert_eq!(word(&decide(&[&policy], &actions(what, &place))), wanted, "{what}");
        }
        let cautious = Policy::read(Some(r#"{"permissions":{"allow":["shell:cargo *","shell:ls","edit:/a.txt"]}}"#), None).0;
        for (what, wanted) in [("cargo", "allow"), ("cargo build -q", "allow"), ("cargo-foo", "ask"), ("ls", "allow"), ("ls -a", "ask"), ("edit a.txt", "allow"), ("edit b/a.txt", "ask"), ("git commit", "ask")] {
            assert_eq!(word(&decide(&[&cautious], &actions(what, &place))), wanted, "{what}");
        }
    }

    #[test]
    fn a_reviewer_stands_in_only_where_every_part_lets_it() {
        let (_dir, place) = place();
        let policy = Policy::read(Some(r#"{"permissions":{"preset":"auto","ask":["shell:npm *"],"deny":["shell:docker *"],"allow":["always:git push *"]}}"#), None).0;
        let review = |what: &str| match decide(&[&policy], &actions(what, &place)) {
            Decision::Ask { review, .. } => review.is_some(),
            other => panic!("{what}: {other:?}"),
        };
        assert!(review("ls; rm -rf x"));
        assert!(!review("npm i") && !review("ls; npm i") && !review("npm i; ls"));
        assert_eq!(word(&decide(&[&policy], &actions("ls; docker ps", &place))), "deny");
        assert_eq!(decide(&[&policy], &actions("git push", &place)), Decision::Allow);
        // Not accepted yet: the person is asked, as before.
        let held = Policy::built_in("balanced");
        assert!(matches!(decide(&[&policy, &held], &actions("ls", &place)), Decision::Ask { review: None, .. }));
        let Decision::Ask { reason, .. } = decide(&[&policy], &actions("ls; cat .env", &place)) else { panic!() };
        assert!(reason.contains(".env"), "{reason}");
    }

    #[test]
    fn a_personal_rule_lifts_a_presets_ask_and_no_more() {
        let (_dir, place) = place();
        let shared = r#"{"permissions":{"preset":"balanced","ask":["shell:npm *"]}}"#;
        let policy = Policy::read(Some(shared), Some(r#"{"permissions":{"allow":["shell:ls *","shell:npm *"]}}"#)).0;
        assert_eq!(word(&decide(&[&policy], &actions("ls -a", &place))), "allow");
        assert_eq!(word(&decide(&[&policy], &actions("npm i", &place))), "ask");
    }

    #[test]
    fn the_stricter_of_two_policies_holds() {
        let (_dir, place) = place();
        let (free, balanced) = (Policy::built_in("free"), Policy::built_in("balanced"));
        assert_eq!(word(&decide(&[&free, &balanced], &actions("ls", &place))), "ask");
        assert_eq!(word(&decide(&[&free, &free], &actions("ls", &place))), "allow");
    }

    #[test]
    fn what_always_allow_would_write() {
        let (_dir, place) = place();
        let policy = Policy::built_in("cautious");
        for (what, rule) in [
            ("ls", Some("shell:ls *")), ("ls src", Some("shell:ls src *")), ("cargo build -p x", Some("shell:cargo build *")), ("python x.py", Some("shell:python *")), ("git commit -m x", Some("commit")), ("edit src/a.rs", Some("edit:/src/a.rs")),
            ("git push origin x", Some("always:git push *")), ("gh pr create", Some("always:gh pr *")), ("node -e 'a; b'", Some("always:node -e *")), ("rm -rf x", Some("exact:rm -rf x")), ("rm -rf *", Some("exact:rm -rf *")), ("sudo ls", Some("exact:sudo ls")),
            ("a; b", Some("exact:a; b")), (" echo \"$x\" ", Some("exact:echo \"$x\"")), ("cat .env", Some("exact:cat .env")), ("gh pr create -F .env", Some("exact:gh pr create -F .env")), ("ls > ../x", Some("exact:ls > ../x")),
            ("git commit -m x && git push", Some("exact:git commit -m x && git push")), ("for a in b; do\nls\ndone", Some("exact:for a in b; do\nls\ndone")), ("read .env", None), ("edit ../x", None), (" ", None),
        ] {
            let Decision::Ask { rule: found, .. } = decide(&[&policy], &actions(what, &place)) else { panic!("{what}") };
            assert_eq!(found.as_deref(), rule, "{what}");
            // The rule does what it says it will.
            if let Some(rule) = found {
                let local = serde_json::json!({ "permissions": { "allow": [rule] } }).to_string();
                assert_eq!(decide(&[&Policy::read(None, Some(&local)).0], &actions(what, &place)), Decision::Allow, "{what}");
            }
        }
    }

    #[test]
    fn what_lifts_a_question_that_every_preset_has() {
        let (_dir, place) = place();
        let text = r#"{"permissions":{"preset":"free","allow":["exact:rm -rf build","always:git push *","always:node -e *","shell:*"],"ask":["shell:npm *"],"deny":["shell:git push --force *"]}}"#;
        let policy = Policy::read(Some(text), None).0;
        for (what, wanted) in [
            ("rm -rf build", "allow"), ("rm -rf build x", "ask"), ("rm -rf build; ls", "ask"), ("git push origin x", "allow"), ("git add . && git push", "allow"), ("git push ../other", "ask"), ("git push --force", "deny"), ("node -e x", "allow"),
            ("node -e x; rm -rf y", "ask"), ("node -p x", "ask"), ("git reset --hard", "ask"), ("npm publish", "ask"), ("read .env", "ask"),
        ] {
            assert_eq!(word(&decide(&[&policy], &actions(what, &place))), wanted, "{what}");
        }
        // The project asks about npm itself, so no rule is offered that would change nothing.
        for what in ["npm publish", "npm publish; rm -rf x"] {
            assert!(matches!(decide(&[&policy], &actions(what, &place)), Decision::Ask { rule: None, .. }), "{what}");
        }
    }
}
