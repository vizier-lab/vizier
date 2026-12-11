//! Each person's arrangement of the rail: the order of their agent tiles and app tiles, and the
//! folders they grouped them into.

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// One place in a rail section: a tile, or a folder of tiles of the same kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RailEntry {
    /// An agent (in the agents section) or an app (in the apps section), by its id.
    Tile { id: String },
    /// A grouping with no name. The folder's id is the client's own, only to tell folders apart.
    Folder { id: String, tiles: Vec<String> },
}

/// The rail's two sections, each top to bottom.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RailArrangement {
    pub agents: Vec<RailEntry>,
    pub apps: Vec<RailEntry>,
}

#[async_trait::async_trait]
pub trait RailStorage {
    /// What the person saved, or `None` if they never did.
    async fn get_rail(&self, user_id: &str) -> Result<Option<RailArrangement>>;

    /// Replace the sections given and keep the others, in one transaction. Returns what is now
    /// stored. The caller has already checked the entries.
    async fn update_rail(
        &self,
        user_id: &str,
        agents: Option<Vec<RailEntry>>,
        apps: Option<Vec<RailEntry>>,
    ) -> Result<RailArrangement>;
}
