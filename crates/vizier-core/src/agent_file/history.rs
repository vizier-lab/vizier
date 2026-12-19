//! Conversations in and out of an archive.

use anyhow::{Result, anyhow};

use crate::dependencies::VizierDependencies;
use crate::storage::session::SessionStorage;

use super::PartSize;
use super::archive::ArchiveWriter;

pub async fn write(_deps: &VizierDependencies, _agent_id: &str, _writer: &mut ArchiveWriter) -> Result<()> {
    Err(anyhow!("chat history can't be exported yet"))
}

pub async fn size(deps: &VizierDependencies, agent_id: &str) -> Result<PartSize> {
    let rows = deps.storage.conversation_rows(agent_id, None).await?;
    Ok(PartSize { count: rows.iter().map(|r| r.topics.max(1)).sum(), bytes: 0 })
}

/// How many people other than `user_id` wrote in the agent's conversations.
pub async fn other_authors(_deps: &VizierDependencies, _agent_id: &str, _user_id: &str) -> Result<u64> {
    Ok(0)
}

/// Writes the file's conversations under `agent_id`.
pub async fn import(
    _deps: &VizierDependencies,
    _who: &crate::auth::Principal,
    _agent_id: &str,
    _file: &mut super::archive::AgentFile,
) -> Result<()> {
    Err(anyhow!("chat history can't be imported yet"))
}
