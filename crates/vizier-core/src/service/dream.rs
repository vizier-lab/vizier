//! The dream cycle: trigger, status, journal, nights and cycles. Every operation needs
//! permission to edit the agent.

use chrono::{DateTime, Local};
use serde::Serialize;

use super::{ServiceError, Services};
use crate::{
    access::{AgentAction, allows},
    auth::Principal,
    schema::{
        AgentConfig, DreamStatus,
        dream_journal::{self, DreamCycle, DreamJournalEntry, DreamNights},
    },
    storage::{
        agent::AgentStorage, dream::DreamStorage, dream_journal::DreamJournalStorage,
        learning::LearningStorage,
    },
    transport::DreamCommand,
};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct DreamStatusResponse {
    pub status: String,
    /// Journal entries the running dream works through, and how many it has.
    pub total_entries: Option<usize>,
    pub reviewed_entries: Option<usize>,
    /// Journal entries waiting for a dream.
    pub unreviewed: usize,
    pub last_dream: Option<DateTime<Local>>,
    pub next_dream: Option<String>,
    pub dream_provider: Option<String>,
    pub dream_model: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct DreamCycles {
    pub cycles: Vec<DreamCycle>,
    /// Pass as `before` for the next page; `null` at the end.
    pub next: Option<DateTime<Local>>,
}

fn internal(e: impl std::fmt::Display) -> ServiceError {
    ServiceError::Internal(e.to_string())
}

/// The agent, when it exists and the caller may edit it.
pub(crate) async fn editable_agent(s: &Services, who: &Principal, agent_id: &str) -> Result<AgentConfig, ServiceError> {
    match s.deps().storage.get_agent(agent_id).await {
        Ok(Some(config)) if allows(who, &config, AgentAction::EditConfig) => Ok(config),
        Ok(Some(_)) => Err(ServiceError::Forbidden("Access denied".into())),
        Ok(None) => Err(ServiceError::NotFound(format!("agent {agent_id} not found"))),
        Err(e) => Err(internal(e)),
    }
}

/// Said by "Dream now" and `/dream` instead of starting.
pub(crate) const NOTHING_TO_REVIEW: &str = "There is nothing new to review";

pub async fn trigger(s: &Services, who: &Principal, agent_id: &str) -> Result<String, ServiceError> {
    let config = editable_agent(s, who, agent_id).await?;

    if !config.dream_enabled {
        return Err(ServiceError::invalid("Dreaming is not enabled for this agent"));
    }
    let waiting = s.deps().storage.learning_unreviewed_count(agent_id).await;
    if waiting.map_err(internal)? == 0 {
        return Err(ServiceError::invalid(NOTHING_TO_REVIEW));
    }

    s.deps()
        .transport
        .send_dream_command(DreamCommand {
            agent_id: agent_id.to_string(),
            cycle_id: None,
        })
        .await
        .map_err(internal)?;
    Ok("Dream cycle started".to_string())
}

pub async fn status(s: &Services, who: &Principal, agent_id: &str) -> Result<DreamStatusResponse, ServiceError> {
    let config = editable_agent(s, who, agent_id).await?;

    let status = s
        .deps()
        .storage
        .get_dream_status(agent_id)
        .await
        .unwrap_or(None)
        .unwrap_or(DreamStatus::Idle);

    // The schedule's anchor moves even when there was nothing to review, so what ran last is
    // read from the journal.
    let anchor = s.deps().storage.get_last_dream_time(agent_id).await.unwrap_or(None);
    let latest = s
        .deps()
        .storage
        .list_dream_entries(agent_id.to_string(), Some(1), None)
        .await
        .unwrap_or_default();
    let last_dream = latest.first().map(|entry| entry.timestamp);
    let unreviewed = s.deps().storage.learning_unreviewed_count(agent_id).await;

    // Compute next scheduled dream from cron
    let next_dream = if let Some(ref cron_str) = config.dream_schedule {
        use croner::Cron;
        use std::str::FromStr;
        if let Ok(cron) = Cron::from_str(cron_str) {
            let from = anchor.unwrap_or(crate::time::now());
            cron.find_next_occurrence(&from, true).ok().map(|dt| dt.to_rfc3339())
        } else {
            None
        }
    } else {
        None
    };

    let (status_str, total_entries, reviewed_entries) = match &status {
        DreamStatus::Idle => ("idle".to_string(), None, None),
        DreamStatus::Reviewing {
            total_entries,
            reviewed_entries,
            ..
        } => (
            "reviewing".to_string(),
            Some(*total_entries),
            Some(*reviewed_entries),
        ),
    };

    Ok(DreamStatusResponse {
        status: status_str,
        total_entries,
        reviewed_entries,
        unreviewed: unreviewed.map_err(internal)?,
        last_dream,
        next_dream,
        dream_provider: config.activities.learning.provider.map(|p| p.to_string()),
        dream_model: config.activities.learning.model,
    })
}

pub async fn journal(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<DreamJournalEntry>, ServiceError> {
    editable_agent(s, who, agent_id).await?;

    s.deps()
        .storage
        .list_dream_entries(agent_id.to_string(), limit, offset)
        .await
        .map_err(internal)
}

pub async fn entry(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    entry_id: &str,
) -> Result<DreamJournalEntry, ServiceError> {
    editable_agent(s, who, agent_id).await?;

    match s
        .deps()
        .storage
        .get_dream_entry(agent_id.to_string(), entry_id.to_string())
        .await
    {
        Ok(Some(entry)) => Ok(entry),
        Ok(None) => Err(ServiceError::NotFound(format!("entry {entry_id} not found"))),
        Err(e) => Err(internal(e)),
    }
}

/// The cycle in progress, from the stored status.
async fn running_cycle(s: &Services, agent_id: &str) -> Option<(String, DateTime<Local>)> {
    match s.deps().storage.get_dream_status(agent_id).await.ok().flatten()? {
        DreamStatus::Reviewing {
            cycle_id,
            started_at,
            ..
        } => Some((cycle_id, started_at)),
        DreamStatus::Idle => None,
    }
}

/// What each cycle in `cycles` cost, from the usage rows its conversations wrote.
pub(crate) async fn price_cycles(s: &Services, agent_id: &str, cycles: &mut [DreamCycle]) {
    use crate::{
        schema::usage::UsageActivity,
        storage::usage::{UsageGrouping, UsageQuery, UsageStorage},
        usage::{Pricer, saved_entries},
    };
    let Some(from) = cycles.iter().map(|c| c.started_at).min() else {
        return;
    };
    let query = UsageQuery {
        agent_id: agent_id.to_string(),
        start: from - chrono::Duration::hours(1),
        end: crate::time::now() + chrono::Duration::minutes(1),
        activity: Some(UsageActivity::Dreams),
        kind: None,
        conversation: None,
    };
    let Ok(groups) = s.deps().storage.usage_groups(&query, UsageGrouping::Conversation).await else {
        return;
    };
    let mut pricer =
        Pricer::with_entries(&s.deps().catalogue, saved_entries(&s.deps().storage).await);
    for cycle in cycles {
        let mut total: Option<f64> = None;
        for g in groups.iter().filter(|g| g.topic.as_deref() == Some(cycle.cycle_id.as_str())) {
            if let Some(c) = pricer.group_cost(g) {
                *total.get_or_insert(0.0) += c;
            }
        }
        cycle.cost_usd = total;
    }
}

/// One entry per night, oldest first, with what each dream changed.
pub async fn nights(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    days: Option<u32>,
) -> Result<DreamNights, ServiceError> {
    editable_agent(s, who, agent_id).await?;
    let days = days.unwrap_or(30).clamp(1, 90);
    let now = crate::time::now();
    // A day of slack either side, so a night near the edge of the range is whole.
    let since = now - chrono::Duration::days(days as i64 + 1);

    let stubs = s
        .deps()
        .storage
        .list_dream_entry_stubs(agent_id.to_string(), since)
        .await
        .unwrap_or_default();
    let revisions = s
        .deps()
        .storage
        .list_dream_revisions(agent_id.to_string(), since)
        .await
        .unwrap_or_default();
    let running = running_cycle(s, agent_id).await;
    let (cycles, unattributed) =
        dream_journal::assemble_cycles(&stubs, &revisions, running.as_ref().map(|(id, at)| (id.as_str(), *at)));

    Ok(DreamNights {
        nights: dream_journal::build_nights(&cycles, days, dream_journal::night_of(now)),
        unattributed,
    })
}

/// Every cycle of the agent, newest first, without costs.
pub(crate) async fn all_cycles(s: &Services, agent_id: &str) -> Vec<DreamCycle> {
    let since = crate::time::epoch();
    let stubs = s
        .deps()
        .storage
        .list_dream_entry_stubs(agent_id.to_string(), since)
        .await
        .unwrap_or_default();
    let revisions = s
        .deps()
        .storage
        .list_dream_revisions(agent_id.to_string(), since)
        .await
        .unwrap_or_default();
    let running = running_cycle(s, agent_id).await;
    let running = running.as_ref().map(|(id, at)| (id.as_str(), *at));
    dream_journal::assemble_cycles(&stubs, &revisions, running).0
}

/// Cycles, newest first, with their changes and cost.
pub async fn cycles(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    before: Option<DateTime<Local>>,
    limit: Option<usize>,
) -> Result<DreamCycles, ServiceError> {
    editable_agent(s, who, agent_id).await?;
    let limit = limit.unwrap_or(20).clamp(1, 50);
    let mut cycles = all_cycles(s, agent_id).await;

    if let Some(before) = before {
        cycles.retain(|c| c.started_at < before);
    }
    let next = (cycles.len() > limit).then(|| cycles[limit - 1].started_at);
    cycles.truncate(limit);
    price_cycles(s, agent_id, &mut cycles).await;

    Ok(DreamCycles { cycles, next })
}
