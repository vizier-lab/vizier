//! What a tool is about to do, stated by the tool before it does it. The policy reads this and
//! never the tool's name.

use serde::{Deserialize, Serialize};

use crate::projects::path::{Found, Guard};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Read,
    Edit,
    Test,
    Shell,
    Commit,
    External,
    Destructive,
    Outside,
    Secret,
    Settings,
}

/// Whether a path is read or written. Rules for `read` and `edit` are asked by this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    Read,
    Write,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub kind: Kind,
    /// The path, or the command.
    pub target: String,
    #[serde(default)]
    pub access: Option<Access>,
    /// A command's words, as the shell would see them.
    #[serde(default)]
    pub words: Vec<String>,
    /// Why this asks under every preset.
    #[serde(default)]
    pub always: Option<String>,
    /// The whole command line this is a part of.
    #[serde(default)]
    pub line: Option<String>,
    /// The `always:` rule that is narrow enough to offer for it.
    #[serde(default)]
    pub offer: Option<String>,
    /// It also names a path that is guarded, so only a rule for the exact line lifts its question.
    #[serde(default)]
    pub guarded: bool,
    /// Only the person may say yes to this, never a reviewer in their place.
    #[serde(default)]
    pub person_only: bool,
    /// A reviewer may say yes only where the person asked for it in words.
    #[serde(default)]
    pub needs_request: bool,
}

impl Action {
    pub fn path(found: &Found, access: Access) -> Self {
        let target = found.rel.clone();
        let verb = match access {
            Access::Read => "Reading",
            Access::Write => "Changing",
        };
        let (kind, always) = match found.guard {
            None if access == Access::Read => (Kind::Read, None),
            None => (Kind::Edit, None),
            Some(Guard::Outside) => (Kind::Outside, Some(format!("{target} is outside the project, so it asks first."))),
            Some(Guard::Secret) => (Kind::Secret, Some(format!("{target} may hold credentials, so it asks first."))),
            // What the settings say is no secret; only changing them is.
            Some(Guard::Settings) if access == Access::Read => (Kind::Read, None),
            Some(Guard::Settings) => (Kind::Settings, Some("Changing what the agent may do asks first.".to_string())),
            Some(Guard::Git) => (Kind::Outside, Some(format!("{verb} git’s own files asks first."))),
        };
        let needs_request = found.guard == Some(Guard::Outside) && access == Access::Write;
        let person_only = always.is_some() && found.is_private();
        Self { kind, target, access: Some(access), words: vec![], always, line: None, offer: None, guarded: false, person_only, needs_request }
    }

    pub fn command(words: Vec<String>, target: String) -> Self {
        Self { kind: Kind::Shell, target, access: None, words, always: None, line: None, offer: None, guarded: false, person_only: false, needs_request: false }
    }

    pub fn asking(mut self, kind: Kind, why: String) -> Self {
        self.kind = kind;
        self.always = Some(why);
        self
    }
}
