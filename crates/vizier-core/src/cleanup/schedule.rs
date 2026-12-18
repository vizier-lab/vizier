//! When each cleanup runs next. A cleanup turned on runs one period later, never at once, and the
//! countdown survives restarts because it is kept in the `state` table.

use anyhow::Result;
use chrono::{DateTime, Duration, Local};
use serde::{Deserialize, Serialize};

use crate::schema::cleanup::{CleanupKind, CleanupNextRuns, CleanupSettings};
use crate::storage::VizierStorage;
use crate::storage::state::StateStorage;
use crate::time::Timestamp;

pub(crate) const SCHEDULE_KEY: &str = "cleanup.schedule";
pub(crate) const BACKLOG_KEY: &str = "cleanup.backlog";

/// One cleanup's countdown. Times are written through `time::stored`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Armed {
    pub after_days: u16,
    pub armed_at: String,
    pub next_due: String,
}

impl Armed {
    fn new(after_days: u16, now: Timestamp) -> Self {
        Self {
            after_days,
            armed_at: crate::time::stored(now),
            next_due: crate::time::stored(now + Duration::days(i64::from(after_days))),
        }
    }

    pub fn next_due(&self) -> Option<Timestamp> {
        DateTime::parse_from_rfc3339(&self.next_due).ok().map(|t| t.with_timezone(&Local))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversations: Option<Armed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Armed>,
}

impl Schedule {
    fn slot(&mut self, kind: CleanupKind) -> &mut Option<Armed> {
        match kind {
            CleanupKind::Conversations => &mut self.conversations,
            CleanupKind::Files => &mut self.files,
        }
    }

    pub fn get(&self, kind: CleanupKind) -> Option<&Armed> {
        match kind {
            CleanupKind::Conversations => self.conversations.as_ref(),
            CleanupKind::Files => self.files.as_ref(),
        }
    }

    pub fn next_runs(&self) -> CleanupNextRuns {
        CleanupNextRuns {
            conversations: self.conversations.as_ref().and_then(Armed::next_due),
            files: self.files.as_ref().and_then(Armed::next_due),
        }
    }
}

/// Cleanups that stopped at their time limit with work left, carried on at the next check.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backlog {
    #[serde(default)]
    pub conversations: bool,
    #[serde(default)]
    pub files: bool,
}

impl Backlog {
    pub fn get(&self, kind: CleanupKind) -> bool {
        match kind {
            CleanupKind::Conversations => self.conversations,
            CleanupKind::Files => self.files,
        }
    }

    pub fn set(&mut self, kind: CleanupKind, value: bool) {
        match kind {
            CleanupKind::Conversations => self.conversations = value,
            CleanupKind::Files => self.files = value,
        }
    }
}

async fn load<T: serde::de::DeserializeOwned + Default>(storage: &VizierStorage, key: &str) -> Result<T> {
    Ok(match storage.get_state(key.to_string()).await? {
        // A value that can't be read starts over rather than stopping cleanup for good.
        Some(value) => serde_json::from_value(value).unwrap_or_default(),
        None => T::default(),
    })
}

pub async fn load_schedule(storage: &VizierStorage) -> Result<Schedule> {
    load(storage, SCHEDULE_KEY).await
}

pub async fn load_backlog(storage: &VizierStorage) -> Result<Backlog> {
    load(storage, BACKLOG_KEY).await
}

pub async fn save_backlog(storage: &VizierStorage, backlog: Backlog) -> Result<()> {
    storage.save_state(BACKLOG_KEY.to_string(), serde_json::to_value(backlog)?).await
}

/// The schedule `settings` call for at `now`, from the stored one: a cleanup turned on is armed
/// one period from now, a changed period re-arms from now, one turned off is dropped, and an
/// unchanged one keeps its countdown.
pub fn reconciled(mut schedule: Schedule, settings: CleanupSettings, now: Timestamp) -> Schedule {
    for kind in CleanupKind::ALL {
        let slot = schedule.slot(kind);
        match (settings.days(kind), slot.as_ref()) {
            (None, _) => *slot = None,
            (Some(days), Some(armed)) if armed.after_days == days && armed.next_due().is_some() => {}
            (Some(days), _) => *slot = Some(Armed::new(days, now)),
        }
    }
    schedule
}

/// [`reconciled`], saved when it changed.
pub async fn reconcile(storage: &VizierStorage, settings: CleanupSettings, now: Timestamp) -> Result<Schedule> {
    let stored = load_schedule(storage).await?;
    let schedule = reconciled(stored.clone(), settings, now);
    if schedule != stored {
        storage.save_state(SCHEDULE_KEY.to_string(), serde_json::to_value(&schedule)?).await?;
        // A cleanup turned off or re-armed has no work left over.
        let mut backlog = load_backlog(storage).await?;
        let before = backlog;
        for kind in CleanupKind::ALL {
            if schedule.get(kind) != stored.get(kind) {
                backlog.set(kind, false);
            }
        }
        if backlog != before {
            save_backlog(storage, backlog).await?;
        }
    }
    Ok(schedule)
}

/// The cleanups due at `now`. Several missed periods make one run.
pub fn due(schedule: &Schedule, now: Timestamp) -> Vec<CleanupKind> {
    CleanupKind::ALL
        .into_iter()
        .filter(|kind| {
            schedule
                .get(*kind)
                .and_then(Armed::next_due)
                .is_some_and(|next| next <= now)
        })
        .collect()
}

/// Move a cleanup that just ran to one period after `now`.
pub async fn advance(storage: &VizierStorage, kind: CleanupKind, now: Timestamp) -> Result<()> {
    let mut schedule = load_schedule(storage).await?;
    if let Some(armed) = schedule.slot(kind) {
        armed.next_due = crate::time::stored(now + Duration::days(i64::from(armed.after_days)));
        storage.save_state(SCHEDULE_KEY.to_string(), serde_json::to_value(&schedule)?).await?;
    }
    Ok(())
}
