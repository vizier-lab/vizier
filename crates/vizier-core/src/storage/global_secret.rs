//! The install's own secrets, for global MCP servers to refer to. No agent reads them: only
//! [`crate::integrations::resolve`] asks for a value.
//!
//! Each change is recorded in the install's change log, so it moves the revision agents compare
//! their tools with ([`super::install_integration`]).

use anyhow::Result;

use crate::{
    schema::InstallEvent,
    storage::{
        VizierStorage,
        secret::{SecretRecord, SecretWrite},
    },
};

#[async_trait::async_trait]
pub trait GlobalSecretStorage {
    /// Create or replace one value and record it, in one transaction. `by` is a user id.
    async fn set_global_secret(&self, name: &str, value: &str, by: &str) -> Result<SecretWrite>;

    /// The only method that returns a value.
    async fn get_global_secret(&self, name: &str) -> Result<Option<String>>;

    /// Every global secret by name, without values.
    async fn list_global_secrets(&self) -> Result<Vec<SecretRecord>>;

    /// Delete one and record it. Whether there was one.
    async fn delete_global_secret(&self, name: &str, by: &str) -> Result<bool>;

    /// The changes to global secrets, newest first.
    async fn list_global_secret_events(&self, limit: usize) -> Result<Vec<InstallEvent>>;
}

#[async_trait::async_trait]
impl GlobalSecretStorage for VizierStorage {
    async fn set_global_secret(&self, name: &str, value: &str, by: &str) -> Result<SecretWrite> {
        self.0.set_global_secret(name, value, by).await
    }

    async fn get_global_secret(&self, name: &str) -> Result<Option<String>> {
        self.0.get_global_secret(name).await
    }

    async fn list_global_secrets(&self) -> Result<Vec<SecretRecord>> {
        self.0.list_global_secrets().await
    }

    async fn delete_global_secret(&self, name: &str, by: &str) -> Result<bool> {
        self.0.delete_global_secret(name, by).await
    }

    async fn list_global_secret_events(&self, limit: usize) -> Result<Vec<InstallEvent>> {
        self.0.list_global_secret_events(limit).await
    }
}
