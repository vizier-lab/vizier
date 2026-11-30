//! A linked WhatsApp device's protocol state (`channels::whatsapp`): the device record, the
//! Signal sessions and keys, and the sync bookkeeping the library needs between restarts.
//!
//! One key-value table, scoped by the integration that owns the device, so the state goes with
//! the connection (and the agent) and lives in whichever database vizier runs on. Every value is
//! a credential and is encrypted at rest like any other secret.

use anyhow::Result;

use crate::storage::VizierStorage;

/// One change to a device's state. A batch is applied in one transaction.
#[derive(Debug, Clone)]
pub enum WhatsAppWrite {
    Put {
        space: &'static str,
        item: String,
        value: String,
    },
    Delete {
        space: &'static str,
        item: String,
    },
    /// Remove every item of one space.
    Clear { space: &'static str },
}

#[async_trait::async_trait]
pub trait WhatsAppStorage {
    async fn get_whatsapp_item(
        &self,
        integration_id: &str,
        space: &str,
        item: &str,
    ) -> Result<Option<String>>;
    /// The item names of a space, without reading (or decrypting) any value.
    async fn list_whatsapp_items(&self, integration_id: &str, space: &str) -> Result<Vec<String>>;
    /// Apply `writes` in order. Refused when the integration no longer exists, so a reader that
    /// is still closing cannot leave keys behind a deleted connection.
    async fn write_whatsapp(&self, integration_id: &str, writes: Vec<WhatsAppWrite>)
    -> Result<()>;
    /// Forget the whole device.
    async fn clear_whatsapp(&self, integration_id: &str) -> Result<()>;
}

#[async_trait::async_trait]
impl WhatsAppStorage for VizierStorage {
    async fn get_whatsapp_item(
        &self,
        integration_id: &str,
        space: &str,
        item: &str,
    ) -> Result<Option<String>> {
        self.0.get_whatsapp_item(integration_id, space, item).await
    }

    async fn list_whatsapp_items(&self, integration_id: &str, space: &str) -> Result<Vec<String>> {
        self.0.list_whatsapp_items(integration_id, space).await
    }

    async fn write_whatsapp(
        &self,
        integration_id: &str,
        writes: Vec<WhatsAppWrite>,
    ) -> Result<()> {
        self.0.write_whatsapp(integration_id, writes).await
    }

    async fn clear_whatsapp(&self, integration_id: &str) -> Result<()> {
        self.0.clear_whatsapp(integration_id).await
    }
}
