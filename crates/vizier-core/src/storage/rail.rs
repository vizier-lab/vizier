//! A person's rail order (`specs/071-agent-apps` data-model `rail_order`): the order of their
//! agents and apps. It only orders; it grants nothing.

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::storage::VizierStorage;

/// One rail tile, by what it is and its id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum RailEntry {
    Agent(String),
    App(String),
}

#[async_trait::async_trait]
pub trait RailOrderStorage {
    /// The stored order, `None` when the person never saved one.
    async fn get_rail_order(&self, user_id: &str) -> Result<Option<Vec<RailEntry>>>;
    async fn set_rail_order(&self, user_id: &str, items: &[RailEntry]) -> Result<()>;
}

#[async_trait::async_trait]
impl RailOrderStorage for VizierStorage {
    async fn get_rail_order(&self, user_id: &str) -> Result<Option<Vec<RailEntry>>> {
        self.0.get_rail_order(user_id).await
    }

    async fn set_rail_order(&self, user_id: &str, items: &[RailEntry]) -> Result<()> {
        self.0.set_rail_order(user_id, items).await
    }
}
