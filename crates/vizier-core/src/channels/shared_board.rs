//! The channel board across a cluster. Readers run on channels nodes, but a reader's health is
//! read wherever an agent's health or an integration's status is asked for: on a worker or a
//! gateway. The node running a reader publishes it under `reader.{integration}` with an expiry,
//! and every other node mirrors those keys into its own board, so each reader of the board works
//! the same on every node.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use vizier_schema::StateEvent;

use crate::channels::connections::BoardEntry;
use crate::dependencies::VizierDependencies;
use crate::schema::{AgentId, ChannelHealth};

/// Where a reader is published: `reader.{integration id}`.
pub const READER_PREFIX: &str = "reader.";

/// How often the node running readers writes them again.
const PUBLISH_EVERY: Duration = Duration::from_secs(10);

/// How long a published reader lasts unless written again: three missed writes, so one slow
/// write never makes a running reader look gone.
const READER_TTL: Duration = Duration::from_secs(30);

#[derive(Debug, Serialize, Deserialize)]
struct PublishedReader {
    node: String,
    agent_id: AgentId,
    health: ChannelHealth,
}

/// Publish this node's readers until the process stops. Never returns while healthy.
pub async fn publish(deps: VizierDependencies, node: String) -> Result<()> {
    let state = deps.transport.bus().state.clone();
    let mut published: Vec<String> = Vec::new();
    let mut tick = tokio::time::interval(PUBLISH_EVERY);
    loop {
        tick.tick().await;
        let readers: Vec<(String, PublishedReader)> = {
            let board = deps.channel_board.read().unwrap_or_else(|p| p.into_inner());
            board
                .iter()
                .map(|(id, entry)| {
                    let health = entry.health.read().unwrap_or_else(|p| p.into_inner()).clone();
                    let reader = PublishedReader { node: node.clone(), agent_id: entry.agent_id.clone(), health };
                    (id.clone(), reader)
                })
                .collect()
        };
        // A reader stopped here since the last round is taken down at once rather than left to
        // expire, so the next holder's entry is the only one.
        for gone in published.iter().filter(|id| !readers.iter().any(|(held, _)| held == *id)) {
            if let Err(e) = state.delete(&format!("{READER_PREFIX}{gone}")).await {
                tracing::debug!(integration = %gone, "could not take down a stopped reader: {e}");
            }
        }
        published = readers.iter().map(|(id, _)| id.clone()).collect();
        for (id, reader) in readers {
            let Ok(bytes) = serde_json::to_vec(&reader) else { continue };
            if let Err(e) = state.put_ttl(&format!("{READER_PREFIX}{id}"), bytes, READER_TTL).await {
                tracing::warn!(integration = %id, "could not publish a reader's health: {e}");
            }
        }
    }
}

/// Keep this node's board in step with the readers other nodes publish, until the process
/// stops. Never returns while healthy.
pub async fn mirror(deps: VizierDependencies) -> Result<()> {
    let mut events = deps
        .transport
        .bus()
        .state
        .watch(READER_PREFIX)
        .await
        .map_err(|e| anyhow!("cannot watch the published readers: {e}"))?;
    while let Some(event) = events.recv().await {
        let mut board = deps.channel_board.write().unwrap_or_else(|p| p.into_inner());
        match event {
            StateEvent::Put { key, value } => {
                let Some(id) = key.strip_prefix(READER_PREFIX) else { continue };
                match serde_json::from_slice::<PublishedReader>(&value.value) {
                    Ok(reader) => {
                        let entry = BoardEntry { agent_id: reader.agent_id, health: Arc::new(RwLock::new(reader.health)) };
                        board.insert(id.to_string(), entry);
                    }
                    Err(e) => tracing::warn!(integration = %id, "a published reader is unreadable: {e}"),
                }
            }
            StateEvent::Delete { key } => {
                if let Some(id) = key.strip_prefix(READER_PREFIX) {
                    board.remove(id);
                }
            }
        }
    }
    Err(anyhow!("the published readers' watch ended"))
}
