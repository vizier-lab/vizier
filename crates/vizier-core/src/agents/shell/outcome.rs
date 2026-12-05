//! The result of one local shell command.
//!
//! A non-zero exit code is a successful result, not an error.

use std::path::PathBuf;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A command's default time limit.
pub const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(120);
/// Each captured stream is capped at this, UTF-8 safe.
pub const OUTPUT_CAP_BYTES: usize = 64 * 1024;

/// One command to run: the line, an optional absolute working directory, and a time limit.
#[derive(Debug, Clone)]
pub struct ShellCommand {
    pub command: String,
    /// An absolute directory, already validated by the caller.
    pub workdir: PathBuf,
    pub timeout: Duration,
}

/// What a command produced, independent of the shell backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShellOutcome {
    /// UTF-8 lossy, capped at [`OUTPUT_CAP_BYTES`].
    pub stdout: String,
    /// UTF-8 lossy, capped at [`OUTPUT_CAP_BYTES`].
    pub stderr: String,
    /// The process exit code; `None` when the time limit killed it.
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    /// The limit was reached and the process tree was killed.
    pub timed_out: bool,
    /// Either stream hit the cap and was cut.
    pub truncated: bool,
}

impl ShellOutcome {
    /// The text contract the shell addon's `shell_exec` has always returned: stdout only.
    pub fn to_text(&self) -> String {
        self.stdout.clone()
    }
}
