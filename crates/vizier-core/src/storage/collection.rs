use anyhow::Result;

use crate::config::provider::ProviderId;
use crate::schema::Collection;

/// Stored model collections (`model_collection`).
#[async_trait::async_trait]
pub trait CollectionStorage {
    async fn list_collections(&self) -> Result<Vec<Collection>>;
    async fn get_collection(&self, id: &ProviderId) -> Result<Option<Collection>>;
    async fn upsert_collection(&self, collection: &Collection) -> Result<()>;
    async fn delete_collection(&self, id: &ProviderId) -> Result<()>;
}
