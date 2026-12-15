//! Pending OAuth authorizations: inserted per started flow, taken single-use on callback.

use anyhow::Result;

use crate::{
    schema::oauth::OAuthPending,
    storage::VizierStorage,
};

#[async_trait::async_trait]
pub trait OAuthStorage {
    async fn insert(&self, pending: &OAuthPending) -> Result<()>;

    /// Consume one unexpired row: sets `used_at` and returns it, or `None` when unknown, used
    /// or expired. One statement, so two callbacks cannot both win.
    async fn take(&self, state_hash: &str, now_ms: i64) -> Result<Option<OAuthPending>>;

    /// Remove rows expiring before `before_ms`; returns how many were removed.
    async fn purge_before(&self, before_ms: i64) -> Result<usize>;
}

#[async_trait::async_trait]
impl OAuthStorage for VizierStorage {
    async fn insert(&self, pending: &OAuthPending) -> Result<()> {
        self.0.insert(pending).await
    }

    async fn take(&self, state_hash: &str, now_ms: i64) -> Result<Option<OAuthPending>> {
        self.0.take(state_hash, now_ms).await
    }

    async fn purge_before(&self, before_ms: i64) -> Result<usize> {
        self.0.purge_before(before_ms).await
    }
}
