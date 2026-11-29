//! An app's page in a frame (`specs/072-agent-apps/contracts/frame-protocol.md`): the same host
//! and kit as a page in a reply, with the app's own abilities.

use anyhow::Result;
use serde_json::json;

use super::Apps;
use crate::ui_pages::frame_source::{Frame, FrameSource};

/// What an app page may use through `window.vizier`. A page in a reply gets none of `db` and
/// `conversation`.
pub const ABILITIES: &[&str] = &[
    "state", "send", "files", "worker", "db", "fn", "chat", "conversation", "tools",
];

#[async_trait::async_trait]
impl FrameSource for Apps {
    async fn open_frame(&self, ticket: &str) -> Result<Option<Frame>> {
        let Some((app, version, html)) = self.open_ticket(ticket).await? else {
            return Ok(None);
        };
        let state = self.state(&app.id).await?;
        Ok(Some(Frame {
            html,
            boot: json!({
                "pageId": app.id,
                "version": version,
                "state": state.value,
                "app": {
                    "id": app.id,
                    "abilities": ABILITIES,
                    // The host sends a `conversation` message when the person switches.
                    "conversation": app.last_topic,
                },
            }),
        }))
    }
}
