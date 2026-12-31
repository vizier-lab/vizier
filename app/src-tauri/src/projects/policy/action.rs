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
            Some(Guard::Outside) => (Kind::Outside, Some(format!("{target} is outside the project, which always asks."))),
            Some(Guard::Secret) => (Kind::Secret, Some(format!("{target} may hold credentials, which always asks."))),
            // What the settings say is no secret; only changing them is.
            Some(Guard::Settings) if access == Access::Read => (Kind::Read, None),
            Some(Guard::Settings) => (Kind::Settings, Some("Changing what the agent may do always asks.".to_string())),
            Some(Guard::Git) => (Kind::Outside, Some(format!("{verb} git’s own files always asks."))),
        };
        Self { kind, target, access: Some(access), words: vec![], always }
    }

    pub fn command(words: Vec<String>, target: String) -> Self {
        Self { kind: Kind::Shell, target, access: None, words, always: None }
    }

    pub fn asking(mut self, kind: Kind, why: String) -> Self {
        self.kind = kind;
        self.always = Some(why);
        self
    }
}
