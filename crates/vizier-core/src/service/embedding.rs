//! The local embedding models an agent can choose from.

use serde::Serialize;

use crate::config::embedding::LOCAL_EMBEDDING_MODELS;

/// One local embedding model. `variant` is what an agent's config names; today it is the name.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct LocalEmbeddingModel {
    pub variant: String,
    pub name: String,
    pub tier: String,
}

/// `(name, tier)` of every local embedding model.
pub fn local_models() -> Vec<(String, String)> {
    LOCAL_EMBEDDING_MODELS
        .iter()
        .map(|(name, tier)| (name.to_string(), tier.to_string()))
        .collect()
}

/// Every local embedding model, as the model picker lists them.
pub fn list_local_models() -> Vec<LocalEmbeddingModel> {
    local_models()
        .into_iter()
        .map(|(name, tier)| LocalEmbeddingModel { variant: name.clone(), name, tier })
        .collect()
}
