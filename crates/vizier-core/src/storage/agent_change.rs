//! The record of what agents did to other agents on a person's behalf.

use anyhow::Result;

use crate::schema::agent_change::AgentChange;
use crate::time::Timestamp;

#[async_trait::async_trait]
pub trait AgentChangeStorage {
    async fn record_agent_change(&self, change: &AgentChange) -> Result<()>;

    /// Newest first: the changes `viewer` asked for and those to agents `viewer` owned at the
    /// time, or everyone's when `all`. `before` is the time and id of the last row already read.
    async fn list_agent_changes(
        &self,
        viewer: &str,
        all: bool,
        agent_id: Option<&str>,
        before: Option<(Timestamp, String)>,
        limit: usize,
    ) -> Result<Vec<AgentChange>>;
}
