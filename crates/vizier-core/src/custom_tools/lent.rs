//! The tools a client has lent an agent. They exist only in the conversations of that client, so
//! the agent's own tools never list them, and a custom tool that calls one would look broken
//! anywhere else. Their names are remembered to tell the two apart.

use crate::storage::{VizierStorage, state::StateStorage};

/// Names kept for one agent. A client that makes names up must not fill the row.
const MAX: usize = 500;

pub(crate) fn key(agent_id: &str) -> String {
    format!("agent.{agent_id}.lent_tools")
}

/// The names lent to this agent so far. Empty when they cannot be read, which only brings back
/// the refusal there was without them.
pub async fn names(storage: &VizierStorage, agent_id: &str) -> Vec<String> {
    match storage.get_state(key(agent_id)).await {
        Ok(value) => value.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default(),
        Err(err) => {
            tracing::warn!(agent_id, "could not read the tools lent to the agent: {err}");
            vec![]
        }
    }
}

/// Remembers `offered`, writing only when one is new. Two turns at once may lose a name, which
/// the next turn that is lent it puts back.
pub async fn remember(storage: &VizierStorage, agent_id: &str, offered: Vec<String>) {
    let mut kept = names(storage, agent_id).await;
    let before = kept.len();
    for name in offered {
        if kept.len() < MAX && !kept.contains(&name) {
            kept.push(name);
        }
    }
    if kept.len() == before {
        return;
    }
    if let Err(err) = storage.save_state(key(agent_id), serde_json::json!(kept)).await {
        tracing::warn!(agent_id, "could not remember the tools lent to the agent: {err}");
    }
}

/// What a call answers in a conversation that does not have the tool.
pub fn not_here(name: &str) -> String {
    format!(
        "{name} is available only in some conversations: the person's app offers it, and this conversation doesn't have it."
    )
}
