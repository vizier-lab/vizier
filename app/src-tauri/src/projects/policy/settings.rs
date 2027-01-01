//! `.vizier/settings.json` and the personal `.vizier/settings.local.json`, read into one policy.
//! Anything wrong with either makes the policy `cautious`, and says what is wrong.

use std::collections::BTreeMap;

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde_json::Value;

use super::{
    action::{Access, Action, Kind},
    command,
};
use crate::projects::{SETTINGS, SETTINGS_LOCAL};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Answer {
    Allow,
    Ask,
    Deny,
}

/// A preset's answer for each kind that rules can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base {
    edit: Answer,
    shell: Answer,
    commit: Answer,
    /// A reviewer answers in the person's place, where it may.
    pub reviews: bool,
}

const fn base(edit: Answer, shell: Answer, commit: Answer) -> Base {
    Base { edit, shell, commit, reviews: false }
}

pub const CAUTIOUS: &str = "cautious";
pub const BALANCED: &str = "balanced";
pub const AUTO: &str = "auto";

const BUILT_IN: &[(&str, Base)] = &[
    (CAUTIOUS, base(Answer::Ask, Answer::Ask, Answer::Ask)),
    (BALANCED, base(Answer::Allow, Answer::Ask, Answer::Ask)),
    (AUTO, Base { reviews: true, ..base(Answer::Allow, Answer::Ask, Answer::Ask) }),
    ("free", base(Answer::Allow, Answer::Allow, Answer::Allow)),
];

impl Base {
    fn of(name: &str) -> Option<Self> {
        BUILT_IN.iter().find(|(n, _)| *n == name).map(|(_, base)| *base)
    }

    pub fn answer(&self, kind: Kind) -> Answer {
        match kind {
            Kind::Read | Kind::Test => Answer::Allow,
            Kind::Edit => self.edit,
            Kind::Shell => self.shell,
            Kind::Commit => self.commit,
            _ => Answer::Ask,
        }
    }

    /// Whether it lets anything through that `held` puts to the person.
    pub fn looser_than(&self, held: &Self) -> bool {
        self.edit < held.edit || self.shell < held.shell || self.commit < held.commit || (self.reviews && !held.reviews)
    }
}

/// A rule for one whole command line, whatever is in it.
pub const EXACT: &str = "exact";
/// A `shell` rule that also covers what asks under every preset.
const ALWAYS: &str = "always";

#[derive(Debug, Clone)]
enum Pattern {
    Any,
    Path(Gitignore),
    Words { words: Vec<String>, open: bool, always: bool },
    Exact(String),
}

/// `<kind>` or `<kind>:<pattern>`.
#[derive(Debug, Clone)]
pub struct Rule {
    pub text: String,
    pub kind: Kind,
    pattern: Pattern,
}

impl Rule {
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = |why: &str| format!("the rule “{text}” {why}");
        let (kind, pattern) = match text.split_once(':') {
            Some((kind, pattern)) => (kind, Some(pattern.trim())),
            None => (text, None),
        };
        let name = kind.trim();
        let kind = match name {
            "read" => Kind::Read,
            "edit" => Kind::Edit,
            "test" => Kind::Test,
            "shell" | ALWAYS | EXACT => Kind::Shell,
            "commit" => Kind::Commit,
            "external" => Kind::External,
            _ => return Err(bad("begins with no known kind")),
        };
        if pattern == Some("") {
            return Err(bad("has nothing after its colon"));
        }
        let pattern = match (kind, pattern) {
            (_, None) if [ALWAYS, EXACT].contains(&name) => return Err(bad("needs a command after it")),
            (_, None) => Pattern::Any,
            (_, Some(line)) if name == EXACT => Pattern::Exact(line.into()),
            (Kind::Read | Kind::Edit, Some(glob)) => {
                // Those two mean something else in an ignore file.
                if glob.starts_with(['!', '#']) {
                    return Err(bad("can’t begin with that character"));
                }
                let mut builder = GitignoreBuilder::new("");
                builder.add_line(None, glob).map_err(|_| bad("isn’t a path pattern"))?;
                Pattern::Path(builder.build().map_err(|_| bad("isn’t a path pattern"))?)
            }
            (Kind::Shell, Some(line)) => {
                let (line, open) = match line.strip_suffix('*') {
                    Some("") => ("", true),
                    Some(rest) if rest.ends_with(' ') => (rest, true),
                    Some(_) => return Err(bad("needs a space before its *")),
                    None => (line, false),
                };
                let words = if line.is_empty() { vec![] } else { command::words(line).ok_or_else(|| bad("isn’t one plain command"))? };
                if words.iter().any(|w| w.contains('*')) {
                    return Err(bad("may have a * only at its end"));
                }
                if name == ALWAYS && words.is_empty() {
                    return Err(bad("needs a command after it"));
                }
                Pattern::Words { words, open, always: name == ALWAYS }
            }
            _ => return Err(bad("takes nothing after its kind")),
        };
        Ok(Self { text: text.trim().into(), kind, pattern })
    }

    fn covers(&self, action: &Action, test: bool) -> bool {
        if let Pattern::Exact(line) = &self.pattern {
            return action.line.as_ref() == Some(line);
        }
        let kind = match self.kind {
            Kind::Read => action.access == Some(Access::Read),
            Kind::Edit => action.access == Some(Access::Write),
            Kind::Shell => !action.words.is_empty(),
            Kind::Test => test,
            kind => action.kind == kind,
        };
        kind && match &self.pattern {
            Pattern::Any => true,
            // A path outside is whole, and no pattern of the project is about it.
            Pattern::Path(glob) => !std::path::Path::new(&action.target).is_absolute() && !action.target.starts_with('~') && glob.matched_path_or_any_parents(&action.target, false).is_ignore(),
            Pattern::Exact(_) => false,
            Pattern::Words { words, open, .. } => action.words.starts_with(words) && (*open || action.words.len() == words.len()),
        }
    }
}

impl Rule {
    /// Whether it also covers what asks under every preset.
    fn lifts(&self) -> bool {
        matches!(self.pattern, Pattern::Exact(_) | Pattern::Words { always: true, .. })
    }

    /// What allowing it does, in words.
    fn allows(&self) -> String {
        match &self.pattern {
            Pattern::Exact(line) => format!("Runs {line} without asking, whatever the preset"),
            Pattern::Words { always: true, .. } => format!("Runs {} without asking, whatever the preset", self.text.split_once(':').map_or("", |(_, words)| words.trim())),
            _ => format!("Allows {} without asking", self.text),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Block {
    /// The preset it starts from: `preset`, or a preset's `extends`.
    from: Option<String>,
    allow: Vec<Rule>,
    ask: Vec<Rule>,
    deny: Vec<Rule>,
}

#[derive(Debug, Clone, Default)]
struct File {
    permissions: Block,
    presets: BTreeMap<String, Block>,
    tests: Vec<Vec<String>>,
    warnings: Vec<String>,
}

fn object<'a>(value: &'a Value, what: &str) -> Result<&'a serde_json::Map<String, Value>, String> {
    value.as_object().ok_or_else(|| format!("{what} must be an object"))
}

fn strings(value: &Value, what: &str) -> Result<Vec<String>, String> {
    let wrong = || format!("{what} must be a list of texts");
    value.as_array().ok_or_else(wrong)?.iter().map(|v| v.as_str().map(str::to_string).ok_or_else(wrong)).collect()
}

fn block(value: &Value, what: &str, from: &str, warnings: &mut Vec<String>) -> Result<Block, String> {
    let mut out = Block::default();
    for (key, value) in object(value, what)? {
        let rules = || -> Result<Vec<Rule>, String> { strings(value, &format!("{what}.{key}"))?.iter().map(|r| Rule::parse(r)).collect() };
        match key.as_str() {
            "allow" => out.allow = rules()?,
            "ask" => out.ask = rules()?,
            "deny" => out.deny = rules()?,
            key if key == from => out.from = Some(value.as_str().ok_or_else(|| format!("{what}.{key} must be a preset’s name"))?.into()),
            key => warnings.push(format!("{what}.{key} is not a setting")),
        }
    }
    Ok(out)
}

impl File {
    fn parse(text: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(text).map_err(|e| format!("it is not valid JSON (line {})", e.line()))?;
        let mut file = Self::default();
        let mut warnings = vec![];
        for (key, value) in object(&value, "the file")? {
            match key.as_str() {
                "permissions" => file.permissions = block(value, "permissions", "preset", &mut warnings)?,
                "presets" => {
                    for (name, value) in object(value, "presets")? {
                        if Base::of(name).is_some() {
                            return Err(format!("“{name}” is a built-in preset and can’t be changed"));
                        }
                        file.presets.insert(name.clone(), block(value, &format!("presets.{name}"), "extends", &mut warnings)?);
                    }
                }
                "commands" => {
                    for (key, value) in object(value, "commands")? {
                        if key != "test" {
                            warnings.push(format!("commands.{key} is not a setting"));
                            continue;
                        }
                        for line in strings(value, "commands.test")? {
                            file.tests.push(command::words(&line).ok_or_else(|| format!("the test command “{line}” isn’t one plain command"))?);
                        }
                    }
                }
                "$schema" => {}
                key => warnings.push(format!("{key} is not a setting")),
            }
        }
        file.warnings = warnings;
        Ok(file)
    }

    /// A preset with everything it extends, `outer` being where a name is looked up next.
    fn resolve(&self, name: &str, outer: Option<&File>, into: &mut Block) -> Result<Base, String> {
        let mut seen: Vec<&str> = vec![];
        let mut name = name;
        loop {
            if let Some(base) = Base::of(name) {
                return Ok(base);
            }
            if seen.contains(&name) {
                return Err(format!("the preset “{name}” extends itself"));
            }
            seen.push(name);
            let found = self.presets.get(name).or_else(|| outer.and_then(|o| o.presets.get(name))).ok_or_else(|| format!("there is no preset “{name}”"))?;
            into.allow.extend(found.allow.iter().cloned());
            into.ask.extend(found.ask.iter().cloned());
            into.deny.extend(found.deny.iter().cloned());
            name = found.from.as_deref().unwrap_or(CAUTIOUS);
        }
    }
}

/// The two files as one set of rules.
#[derive(Debug, Clone)]
pub struct Policy {
    /// The preset's name, for people.
    pub preset: String,
    pub base: Base,
    rules: Block,
    tests: Vec<Vec<String>>,
}

/// What is wrong with a file, so that `cautious` applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub file: &'static str,
    pub what: String,
    /// There is no file, rather than a bad one.
    pub missing: bool,
}

impl Policy {
    pub fn built_in(name: &str) -> Self {
        let (name, base) = BUILT_IN.iter().find(|(n, _)| *n == name).unwrap_or(&BUILT_IN[0]);
        Self { preset: name.to_string(), base: *base, rules: Block::default(), tests: vec![] }
    }

    /// `cautious` with the problem, where the files can't be used as they are.
    pub fn read(shared: Option<&str>, local: Option<&str>) -> (Self, Option<Problem>, Vec<String>) {
        match Self::try_read(shared, local) {
            Ok((policy, warnings)) => {
                let missing = shared.is_none() && local.is_none();
                let problem = missing.then(|| Problem { file: SETTINGS, what: "There is no settings file, so every change is asked about.".into(), missing: true });
                (policy, problem, warnings)
            }
            Err((file, what)) => (Self::built_in(CAUTIOUS), Some(Problem { file, what: format!("It can’t be used, so every change is asked about: {what}."), missing: false }), vec![]),
        }
    }

    fn try_read(shared: Option<&str>, local: Option<&str>) -> Result<(Self, Vec<String>), (&'static str, String)> {
        let parse = |text: Option<&str>, file: &'static str| text.map(File::parse).transpose().map_err(|e| (file, e));
        let (shared, local) = (parse(shared, SETTINGS)?, parse(local, SETTINGS_LOCAL)?);
        let mut policy = Self::built_in(CAUTIOUS);
        let mut warnings = vec![];
        let mut bases = vec![];
        for (file, outer, path) in [(&shared, &local, SETTINGS), (&local, &shared, SETTINGS_LOCAL)] {
            let Some(file) = file else { continue };
            // A shared file can't lean on a personal one: it would mean something else for everyone.
            let outer = if path == SETTINGS { None } else { outer.as_ref() };
            let mut rules = file.permissions.clone();
            if let Some(name) = &file.permissions.from {
                bases.push((name.clone(), file.resolve(name, outer, &mut rules).map_err(|e| (path, e))?));
            }
            // Read even where nothing uses it, so a mistake shows when it is made.
            for name in file.presets.keys() {
                file.resolve(name, outer, &mut Block::default()).map_err(|e| (path, e))?;
            }
            policy.rules.allow.extend(rules.allow);
            policy.rules.ask.extend(rules.ask);
            policy.rules.deny.extend(rules.deny);
            policy.tests.extend(file.tests.iter().cloned());
            warnings.extend(file.warnings.iter().map(|w| format!("{path}: {w}")));
        }
        // The person's own choice, where they made one. Looser than the project's, it waits to be
        // accepted like any other change.
        if let Some((name, base)) = bases.pop() {
            (policy.preset, policy.base) = (name, base);
        }
        Ok((policy, warnings))
    }

    /// Every preset there is to choose, the project's own last.
    pub fn names(shared: Option<&str>, local: Option<&str>) -> Vec<String> {
        let own = [shared, local].into_iter().flatten().filter_map(|text| File::parse(text).ok()).flat_map(|file| file.presets.into_keys());
        let mut names: Vec<String> = BUILT_IN.iter().map(|(name, _)| name.to_string()).collect();
        for name in own {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    pub fn is_test(&self, action: &Action) -> bool {
        action.kind == Kind::Shell && action.always.is_none() && self.tests.iter().any(|t| action.words.starts_with(t))
    }

    pub fn denied(&self, action: &Action) -> Option<&Rule> {
        self.rules.deny.iter().find(|r| r.covers(action, self.is_test(action)))
    }

    pub fn asked(&self, action: &Action) -> Option<&Rule> {
        self.rules.ask.iter().find(|r| r.covers(action, self.is_test(action)))
    }

    pub fn allowed(&self, action: &Action) -> Option<&Rule> {
        // `shell` rules are about commands that are neither tests nor commits.
        self.rules.allow.iter().find(|r| r.covers(action, self.is_test(action)) && !(r.kind == Kind::Shell && action.kind == Kind::Commit))
    }

    /// Whether a rule says yes to this even where every preset asks.
    pub fn lifted(&self, action: &Action) -> bool {
        self.rules.allow.iter().any(|r| r.lifts() && r.covers(action, false) && (!action.guarded || matches!(r.pattern, Pattern::Exact(_))))
    }

    /// What this lets through that `held` does not, in words.
    pub fn widens(&self, held: &Policy) -> Vec<String> {
        let mut out = vec![];
        if self.base.reviews && !held.base.reviews {
            out.push("Lets a second model answer most questions in your place".into());
        }
        for (kind, words) in [(Kind::Edit, "Changes files"), (Kind::Shell, "Runs any command"), (Kind::Commit, "Commits")] {
            if self.base.answer(kind) < held.base.answer(kind) {
                out.push(format!("{words} without asking"));
            }
        }
        let has = |rules: &[Rule], rule: &Rule| rules.iter().any(|r| r.text == rule.text);
        // A rule matters only where the preset would not have said the same.
        let matters = |rule: &Rule| rule.lifts() || held.base.answer(rule.kind) != Answer::Allow || held.rules.ask.iter().chain(&held.rules.deny).any(|r| r.kind == rule.kind);
        out.extend(self.rules.allow.iter().filter(|r| !has(&held.rules.allow, r) && matters(r)).map(Rule::allows));
        out.extend(held.rules.deny.iter().filter(|r| !has(&self.rules.deny, r)).map(|r| format!("No longer refuses {}", r.text)));
        out.extend(held.rules.ask.iter().filter(|r| !has(&self.rules.ask, r) && !has(&self.rules.deny, r)).map(|r| format!("No longer asks about {}", r.text)));
        out.extend(self.tests.iter().filter(|t| !held.tests.contains(t)).map(|t| format!("Runs {} as a test, without asking", t.join(" "))));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(shared: &str) -> String {
        Policy::read(Some(shared), None).1.map(|p| p.what).unwrap_or_default()
    }

    #[test]
    fn presets_extend() {
        let text = r#"{"permissions":{"preset":"backend","allow":["shell:just *"]},
            "presets":{"backend":{"extends":"strict","allow":["shell:cargo *"]},"strict":{"extends":"balanced","ask":["commit"]}},
            "commands":{"test":["cargo test"]}}"#;
        let (policy, problem, warnings) = Policy::read(Some(text), None);
        assert_eq!((problem, warnings), (None, vec![]));
        assert_eq!(policy.preset, "backend");
        assert_eq!(policy.base, Base::of(BALANCED).unwrap());
        assert_eq!((policy.rules.allow.len(), policy.rules.ask.len(), policy.tests.len()), (2, 1, 1));
    }

    #[test]
    fn anything_wrong_is_cautious() {
        for (text, says) in [
            ("{", "not valid JSON"),
            ("[]", "must be an object"),
            (r#"{"permissions":{"preset":"nope"}}"#, "no preset “nope”"),
            (r#"{"permissions":{"preset":1}}"#, "a preset’s name"),
            (r#"{"permissions":{"allow":"x"}}"#, "a list of texts"),
            (r#"{"permissions":{"allow":["fly:x"]}}"#, "no known kind"),
            (r#"{"permissions":{"allow":["shell:"]}}"#, "nothing after its colon"),
            (r#"{"permissions":{"allow":["shell:a*"]}}"#, "a space before"),
            (r#"{"permissions":{"allow":["shell:a; b"]}}"#, "plain command"),
            (r#"{"permissions":{"allow":["shell:a * b"]}}"#, "only at its end"),
            (r#"{"permissions":{"allow":["exact"]}}"#, "needs a command"),
            (r#"{"permissions":{"allow":["always:*"]}}"#, "needs a command"),
            (r#"{"permissions":{"allow":["always:a; b *"]}}"#, "plain command"),
            (r#"{"permissions":{"allow":["commit:x"]}}"#, "takes nothing"),
            (r#"{"permissions":{"allow":["edit:!x"]}}"#, "can’t begin"),
            (r#"{"presets":{"free":{}}}"#, "built-in"),
            (r#"{"presets":{"a":{"extends":"b"},"b":{"extends":"a"}}}"#, "extends itself"),
            (r#"{"commands":{"test":["a && b"]}}"#, "plain command"),
        ] {
            assert!(problem(text).contains(says), "{text}: {}", problem(text));
            assert_eq!(Policy::read(Some(text), None).0.preset, CAUTIOUS);
        }
        let (policy, problem, _) = Policy::read(None, None);
        assert!(problem.unwrap().missing);
        assert_eq!(policy.base, Base::of(CAUTIOUS).unwrap());
        // A bad personal file is no reason to fall back on the shared one.
        assert_eq!(Policy::read(Some(r#"{"permissions":{"preset":"free"}}"#), Some("{")).1.unwrap().file, SETTINGS_LOCAL);
    }

    #[test]
    fn an_unknown_key_only_warns_and_no_preset_is_cautious() {
        let (policy, problem, warnings) = Policy::read(Some(r#"{"permissions":{"model":"x"},"theme":1}"#), None);
        assert_eq!((policy.preset.as_str(), problem), (CAUTIOUS, None));
        assert_eq!(warnings.len(), 2);
    }

    #[test]
    fn a_personal_preset_is_the_one_that_holds() {
        let preset = |name: &str| format!(r#"{{"permissions":{{"preset":"{name}"}}}}"#);
        for (shared, local, says) in [("balanced", "auto", "auto"), ("free", "cautious", "cautious"), ("auto", "auto", "auto")] {
            let policy = Policy::read(Some(&preset(shared)), Some(&preset(local))).0;
            assert_eq!((policy.preset.as_str(), policy.base), (says, Base::of(says).unwrap()), "{shared} + {local}");
        }
        assert_eq!(Policy::read(None, Some(&preset("balanced"))).0.preset, BALANCED);
    }

    #[test]
    fn what_a_change_widens() {
        let read = |text: &str| Policy::read(Some(text), None).0;
        let held = Policy::built_in(BALANCED);
        assert_eq!(read(r#"{"permissions":{"preset":"balanced","allow":["edit:src/**"]}}"#).widens(&held), [""; 0]);
        assert_eq!(read(r#"{"permissions":{"preset":"free"}}"#).widens(&held), ["Runs any command without asking", "Commits without asking"]);
        assert_eq!(
            read(r#"{"permissions":{"preset":"balanced","allow":["shell:just *"]},"commands":{"test":["cargo test"]}}"#).widens(&held),
            ["Allows shell:just * without asking", "Runs cargo test as a test, without asking"]
        );
        // Neither of these two is the looser one throughout.
        let (auto, free) = (Policy::built_in(AUTO), Policy::built_in("free"));
        assert_eq!(auto.widens(&held), ["Lets a second model answer most questions in your place"]);
        assert_eq!((auto.widens(&free).len(), free.widens(&auto).len()), (1, 2));
        assert!(auto.base.looser_than(&free.base) && free.base.looser_than(&auto.base) && !held.base.looser_than(&auto.base));
        // `free` runs commands already, and still asks about these.
        assert_eq!(
            read(r#"{"permissions":{"preset":"free","allow":["shell:ls","exact:rm -rf x","always:git push *"]}}"#).widens(&Policy::built_in("free")),
            ["Runs rm -rf x without asking, whatever the preset", "Runs git push * without asking, whatever the preset"]
        );
        let held = read(r#"{"permissions":{"preset":"balanced","deny":["shell:docker *"],"ask":["edit:db/**"]}}"#);
        assert_eq!(read(r#"{"permissions":{"preset":"balanced"}}"#).widens(&held), ["No longer refuses shell:docker *", "No longer asks about edit:db/**"]);
    }
}
