//! Projects: a folder on this computer an agent works in, beside its conversations. Everything
//! is in the desktop app; an agent reaches a folder only through the `project_*` client tools,
//! each of which passes [`policy`] before it touches anything.

pub mod changes;
pub mod frame;
pub mod git;
pub mod host;
pub mod instructions;
pub mod ledger;
pub mod path;
pub mod policy;
pub mod review;
pub mod routes;
pub mod runs;
pub mod skills;
pub mod specs;
pub mod store;
pub mod suggest;
mod sys;
pub mod tools;
pub mod walk;

use sha2::Digest;

/// The settings a project shares, and the ones that are the person's alone.
pub const SETTINGS: &str = ".vizier/settings.json";
pub const SETTINGS_LOCAL: &str = ".vizier/settings.local.json";

/// Something that will not be done, and why. The window and the agent each read `status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub status: &'static str,
    pub message: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refused {}

pub fn refuse(status: &'static str, message: impl Into<String>) -> anyhow::Error {
    Refused { status, message: message.into() }.into()
}

pub fn sha256(bytes: &[u8]) -> String {
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn epoch_millis() -> i64 {
    vizier_core::time::now().timestamp_millis()
}

/// Letters and digits only: a project's id is part of its conversations' channel.
fn new_id(prefix: &str) -> String {
    format!("{prefix}{}", &uuid::Uuid::new_v4().simple().to_string()[..12])
}
