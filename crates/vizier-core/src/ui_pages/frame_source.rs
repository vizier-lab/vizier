//! What the frame route serves: a page drawn in a reply and
//! an app's page are loaded the same way, from `/api/v1/ui-frames/{ticket}`, so each keeper of
//! pages answers its own tickets and the route needs no branch on which kind it is.

use anyhow::Result;
use serde_json::{Value, json};

use super::UiPages;
use crate::storage::blob::BlobRef;

/// A page ready to be served in a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub html: String,
    /// What the kit runtime starts with (`window.__vizierBoot`).
    pub boot: Value,
    /// The page loads files of its own from beside its document, so the frame's policy lets it
    /// reach that folder and nothing else.
    pub assets: bool,
}

/// One file a frame loads.
pub struct FrameAsset {
    pub blob: BlobRef,
    pub media_type: String,
}

#[async_trait::async_trait]
pub trait FrameSource: Send + Sync {
    /// The page a ticket opens, or `None` when it is not this source's ticket, is forged or
    /// expired, or names a version that is gone. A ticket is signed with its source's own key,
    /// so one source never opens another's.
    async fn open_frame(&self, ticket: &str) -> Result<Option<Frame>>;

    /// A file of the page a ticket opens, by its path beside the document; `None` as for
    /// [`FrameSource::open_frame`], or when the page has no such file.
    async fn open_asset(&self, _ticket: &str, _path: &str) -> Result<Option<FrameAsset>> {
        Ok(None)
    }
}

#[async_trait::async_trait]
impl FrameSource for UiPages {
    async fn open_frame(&self, ticket: &str) -> Result<Option<Frame>> {
        Ok(self.open_ticket(ticket).await?.map(|(page, version, html)| Frame {
            html,
            // The saved state is there before any page script asks.
            boot: json!({ "pageId": page.id, "version": version, "state": page.state }),
            assets: false,
        }))
    }
}
