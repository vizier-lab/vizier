//! What the frame route serves (`specs/071-agent-apps` research D5): a page drawn in a reply and
//! an app's page are loaded the same way, from `/api/v1/ui-frames/{ticket}`, so each keeper of
//! pages answers its own tickets and the route needs no branch on which kind it is.

use anyhow::Result;
use serde_json::{Value, json};

use super::UiPages;

/// A page ready to be served in a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub html: String,
    /// What the kit runtime starts with (`window.__vizierBoot`).
    pub boot: Value,
}

#[async_trait::async_trait]
pub trait FrameSource: Send + Sync {
    /// The page a ticket opens, or `None` when it is not this source's ticket, is forged or
    /// expired, or names a version that is gone. A ticket is signed with its source's own key,
    /// so one source never opens another's.
    async fn open_frame(&self, ticket: &str) -> Result<Option<Frame>>;
}

#[async_trait::async_trait]
impl FrameSource for UiPages {
    async fn open_frame(&self, ticket: &str) -> Result<Option<Frame>> {
        Ok(self.open_ticket(ticket).await?.map(|(page, version, html)| Frame {
            html,
            // The saved state is there before any page script asks.
            boot: json!({ "pageId": page.id, "version": version, "state": page.state }),
        }))
    }
}
