//! Who is draining which agent: `drain.agent.{id}`, written by the worker letting the agent go.
//!
//! A drain is a planned move that lets the running turn finish: the old worker keeps the
//! agent's lease, starts no new turn, and releases once nothing runs or its deadline passes. The
//! record is there only so `vizier agent ps` can say so; it lives no longer than the lease it
//! describes, and nothing decides anything from it.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use vizier_schema::{BusError, SharedState, Subject};

/// The shared-state prefix every drain record lives under.
pub const DRAIN_PREFIX: &str = "drain.agent.";

/// The shared-state key of an agent's drain record.
pub fn drain_key(agent_id: &str) -> String {
    format!("{DRAIN_PREFIX}{}", Subject::encode_token(agent_id))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrainRecord {
    /// The worker draining the agent.
    pub from: String,
    /// Where placement moved it, when it names a worker.
    #[serde(default)]
    pub to: Option<String>,
    /// When the drain began, in the stored text form.
    pub started_at: String,
    /// When the running turns are cut if they have not ended, in the stored text form.
    pub deadline_at: String,
}

impl DrainRecord {
    /// A drain by `from` starting now, cut after `deadline`.
    pub fn starting(from: impl Into<String>, to: Option<String>, deadline: Duration) -> Self {
        let now = vizier_core::time::now();
        let cut = now + deadline;
        Self {
            from: from.into(),
            to,
            started_at: vizier_core::time::stored(now),
            deadline_at: vizier_core::time::stored(cut),
        }
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }

    pub fn encode(&self) -> Vec<u8> {
        // A struct of strings always serializes.
        serde_json::to_vec(self).unwrap_or_default()
    }
}

/// Write (or rewrite) the record, kept for `ttl`: a worker that dies mid-drain leaves nothing.
pub async fn write(
    state: &dyn SharedState,
    agent_id: &str,
    record: &DrainRecord,
    ttl: Duration,
) -> Result<(), BusError> {
    state.put_ttl(&drain_key(agent_id), record.encode(), ttl).await.map(|_| ())
}

pub async fn clear(state: &dyn SharedState, agent_id: &str) -> Result<(), BusError> {
    state.delete(&drain_key(agent_id)).await
}

/// The agent's drain record, if one is being drained.
pub async fn read(state: &dyn SharedState, agent_id: &str) -> Result<Option<DrainRecord>, BusError> {
    Ok(state.get(&drain_key(agent_id)).await?.and_then(|v| DrainRecord::decode(&v.value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_record_round_trips_and_clears() {
        let bus = vizier_schema::InProcess::new().bus();
        let record = DrainRecord::starting("w1", Some("w2".into()), Duration::from_secs(60));
        assert!(record.deadline_at > record.started_at);
        write(bus.state.as_ref(), "a.b", &record, Duration::from_secs(15)).await.unwrap();
        assert_eq!(read(bus.state.as_ref(), "a.b").await.unwrap(), Some(record));
        clear(bus.state.as_ref(), "a.b").await.unwrap();
        assert_eq!(read(bus.state.as_ref(), "a.b").await.unwrap(), None);
    }
}
