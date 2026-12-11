//! What agents did to other agents on people's behalf, for the people it concerns.

use std::collections::HashSet;

use serde::Serialize;

use super::{
    Services,
    error::ServiceError,
    integrations::{cursor, parse_cursor},
};
use crate::{
    access::Caller,
    auth::Principal,
    schema::{AgentId, agent_change::AgentChangeAction},
    storage::{agent::AgentStorage, agent_change::AgentChangeStorage},
    time::Timestamp,
};

/// One change. The names are the ones used at the time.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentChangeItem {
    pub id: String,
    pub agent_id: AgentId,
    pub agent_name: String,
    /// Whether there is still an agent with this id.
    pub agent_exists: bool,
    pub asked_by_name: String,
    /// The agent that made the change.
    pub via_agent_id: AgentId,
    pub via_agent_name: String,
    pub action: AgentChangeAction,
    /// The integration's name, for the integration actions.
    pub target: Option<String>,
    /// Names of the settings changed, never their values.
    pub fields: Vec<String>,
    #[cfg_attr(feature = "utoipa", schema(value_type = String, format = DateTime))]
    pub at: Timestamp,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentChangePage {
    pub items: Vec<AgentChangeItem>,
    /// Pass as `before` for the next page; absent on the last one.
    pub next: Option<String>,
}

/// Newest first: the changes `who` asked for and those to agents they owned, or everyone's for
/// someone who manages every agent. An agent they have no change of is an empty list.
pub async fn list(
    s: &Services,
    who: &Principal,
    agent_id: Option<&str>,
    before: Option<&str>,
    limit: Option<usize>,
) -> Result<AgentChangePage, ServiceError> {
    let limit = limit.unwrap_or(50).clamp(1, 100);
    let before = before.map(parse_cursor).transpose()?;
    let storage = &s.deps().storage;
    let failed = |e: anyhow::Error| ServiceError::Internal(format!("could not read the agent changes: {e}"));
    let all = Caller::from(who).manages_all();
    // One more than asked, to know whether there is a next page.
    let mut changes =
        storage.list_agent_changes(&who.user_id, all, agent_id, before, limit + 1).await.map_err(failed)?;
    let more = changes.len() > limit;
    changes.truncate(limit);
    let next = changes.last().filter(|_| more).map(|last| cursor(last.at, &last.id));

    let existing: HashSet<AgentId> =
        storage.list_agents().await.map_err(failed)?.into_iter().map(|(id, _)| id).collect();
    let items = changes
        .into_iter()
        .map(|change| AgentChangeItem {
            agent_exists: existing.contains(&change.agent_id),
            id: change.id,
            agent_id: change.agent_id,
            agent_name: change.agent_name,
            asked_by_name: change.asked_by_name,
            via_agent_id: change.via_agent_id,
            via_agent_name: change.via_agent_name,
            action: change.action,
            target: change.target,
            fields: change.fields,
            at: change.at,
        })
        .collect();
    Ok(AgentChangePage { items, next })
}
