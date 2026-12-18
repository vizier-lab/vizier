//! Cleanup of old conversations and files: its settings and what a run reports.

use serde::{Deserialize, Deserializer, Serialize};

use crate::time::Timestamp;

/// The shortest and longest period a cleanup may have, in days.
pub const MIN_DAYS: u16 = 1;
pub const MAX_DAYS: u16 = 3650;

/// The two cleanups, each off (`None`) or a period in days.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct CleanupSettings {
    /// Delete conversations, and trim channels, quiet for longer than this many days.
    #[serde(default)]
    pub conversations: Option<u16>,
    /// Clear the files of conversations quiet for longer than this many days, and remove
    /// uploads no conversation uses.
    #[serde(default)]
    pub files: Option<u16>,
}

impl CleanupSettings {
    pub fn is_off(&self) -> bool {
        self.conversations.is_none() && self.files.is_none()
    }

    pub fn days(&self, kind: CleanupKind) -> Option<u16> {
        match kind {
            CleanupKind::Conversations => self.conversations,
            CleanupKind::Files => self.files,
        }
    }

    /// Each period is a whole number of days from 1 to 3650.
    pub fn validate(&self) -> Result<(), String> {
        for kind in CleanupKind::ALL {
            if let Some(days) = self.days(kind)
                && !(MIN_DAYS..=MAX_DAYS).contains(&days)
            {
                return Err(format!(
                    "{} must be from {MIN_DAYS} to {MAX_DAYS} days, not {days}",
                    kind.as_str()
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CleanupKind {
    Conversations,
    Files,
}

impl CleanupKind {
    pub const ALL: [CleanupKind; 2] = [CleanupKind::Conversations, CleanupKind::Files];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Conversations => "conversations",
            Self::Files => "files",
        }
    }
}

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CleanupTrigger {
    Automatic,
    Webui,
    Cli,
}

/// Why a conversation was left for the next run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    /// A turn is running or queued in it.
    TurnActive,
    /// The agent has not learned from it yet.
    LearningPending,
    /// A detached script or a subagent worker is still running in it.
    WorkerRunning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SkippedCount {
    pub reason: SkipReason,
    pub count: usize,
}

/// One cleanup run: what it removed, what it left and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CleanupRun {
    pub trigger: CleanupTrigger,
    /// Who pressed "Clean up now", for a run started from the WebUI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_by: Option<String>,
    #[cfg_attr(feature = "utoipa", schema(value_type = String, format = DateTime))]
    pub started_at: Timestamp,
    #[cfg_attr(feature = "utoipa", schema(value_type = String, format = DateTime))]
    pub finished_at: Timestamp,
    /// The periods the run used.
    pub settings: CleanupSettings,
    pub conversations_deleted: usize,
    pub messages_trimmed: usize,
    pub conversations_files_cleared: usize,
    /// Conversation files, unused uploads and reply recordings together.
    pub files_removed: usize,
    pub bytes_freed: u64,
    pub skipped: Vec<SkippedCount>,
    pub errors: usize,
    /// The first few error messages.
    #[serde(default)]
    pub error_messages: Vec<String>,
    /// False when the run stopped at its time limit; the rest carries on at the next check.
    pub complete: bool,
}

impl CleanupRun {
    pub fn skipped_total(&self) -> usize {
        self.skipped.iter().map(|s| s.count).sum()
    }
}

/// What a run with some periods would remove, counted without removing anything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CleanupPreview {
    pub settings: CleanupSettings,
    pub conversations_to_delete: usize,
    /// Messages trimmed from channels that keep going (Discord, Telegram and the like).
    pub messages_to_trim: usize,
    /// How many channels those messages come from.
    pub channels_to_trim: usize,
    pub conversations_files_to_clear: usize,
    pub files_to_remove: usize,
    /// Of `files_to_remove`, uploads no conversation uses.
    pub unused_files: usize,
    pub bytes_to_free: u64,
}

/// A request to run a cleanup now, carried over the bus to the node that runs them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupCommand {
    pub trigger: CleanupTrigger,
    pub started_by: Option<String>,
    /// The periods to use; `None` uses the current settings.
    pub settings: Option<CleanupSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CleanupReply {
    Done(Box<CleanupRun>),
    InProgress,
    NothingToClean,
}

/// What `vizier cleanup` gets back over the command socket.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CleanupAnswer {
    Preview(CleanupPreview),
    Run(CleanupRun),
    InProgress,
    NothingToClean,
}

/// Where the periods come from, chosen by the host.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CleanupSource {
    /// A server: the config file sets them, and the WebUI shows them read-only.
    #[default]
    ConfigFile,
    /// The desktop app: kept in the database and changed from Settings.
    #[serde(rename = "settings")]
    Stored,
}

/// When each cleanup runs next; `None` for one that is off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CleanupNextRuns {
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<String>, format = DateTime))]
    pub conversations: Option<Timestamp>,
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<String>, format = DateTime))]
    pub files: Option<Timestamp>,
}

/// Everything the Settings page shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CleanupStatus {
    pub source: CleanupSource,
    pub settings: CleanupSettings,
    pub next_runs: CleanupNextRuns,
    /// A run is going on now.
    pub running: bool,
    pub last_run: Option<CleanupRun>,
}

/// The config file's `cleanup` section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CleanupConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversations: Option<CleanupPeriod>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<CleanupPeriod>,
}

impl CleanupConfig {
    pub fn settings(&self) -> CleanupSettings {
        CleanupSettings {
            conversations: self.conversations.map(|p| p.after_days),
            files: self.files.map(|p| p.after_days),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CleanupPeriod {
    /// A whole number of days from 1 to 3650.
    #[serde(deserialize_with = "days_in_range")]
    pub after_days: u16,
}

fn days_in_range<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    let days = i64::deserialize(d)?;
    if (i64::from(MIN_DAYS)..=i64::from(MAX_DAYS)).contains(&days) {
        Ok(days as u16)
    } else {
        Err(serde::de::Error::custom(format!(
            "after_days must be a whole number of days from {MIN_DAYS} to {MAX_DAYS}, not {days}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct File {
        #[serde(default)]
        cleanup: CleanupConfig,
    }

    fn parse(yaml: &str) -> Result<CleanupSettings, String> {
        serde_yaml::from_str::<File>(yaml).map(|f| f.cleanup.settings()).map_err(|e| e.to_string())
    }

    #[test]
    fn a_missing_section_is_off() {
        assert_eq!(parse("{}").unwrap(), CleanupSettings::default());
        assert!(CleanupSettings::default().is_off());
    }

    #[test]
    fn each_kind_reads_its_days() {
        let s = parse("cleanup:\n  conversations: { after_days: 90 }\n  files: { after_days: 30 }\n").unwrap();
        assert_eq!(s, CleanupSettings { conversations: Some(90), files: Some(30) });
        let s = parse("cleanup:\n  files:\n    after_days: 7\n").unwrap();
        assert_eq!(s, CleanupSettings { conversations: None, files: Some(7) });
    }

    #[test]
    fn a_bad_value_is_refused_naming_the_field() {
        for bad in ["0", "3651", "-1", "ten", "1.5"] {
            let e = parse(&format!("cleanup:\n  conversations:\n    after_days: {bad}\n")).unwrap_err();
            assert!(e.contains("cleanup.conversations"), "{bad}: {e}");
        }
        let e = parse("cleanup:\n  file:\n    after_days: 7\n").unwrap_err();
        assert!(e.contains("file"), "{e}");
        let e = parse("cleanup:\n  files:\n    days: 7\n").unwrap_err();
        assert!(e.contains("days"), "{e}");
    }

    #[test]
    fn settings_from_the_page_are_checked_too() {
        assert!(CleanupSettings { conversations: Some(1), files: Some(3650) }.validate().is_ok());
        assert!(CleanupSettings { conversations: Some(0), files: None }.validate().is_err());
        assert!(CleanupSettings { conversations: None, files: Some(3651) }.validate().is_err());
    }
}
