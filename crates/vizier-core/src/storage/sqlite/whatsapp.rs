use anyhow::{Result, bail};

use crate::encryption::fields;
use crate::storage::sql::{OptionalExtension, params};
use crate::storage::{
    sqlite::SqlStorage,
    whatsapp::{WhatsAppStorage, WhatsAppWrite},
};

#[async_trait::async_trait]
impl WhatsAppStorage for SqlStorage {
    async fn get_whatsapp_item(
        &self,
        integration_id: &str,
        space: &str,
        item: &str,
    ) -> Result<Option<String>> {
        let stored: Option<String> = self
            .conn
            .lock()?
            .query_row(
                "SELECT value FROM whatsapp_store \
                 WHERE integration_id = ?1 AND space = ?2 AND item = ?3",
                params![integration_id, space, item],
                |row| row.get(0),
            )
            .optional()?;
        stored
            .map(|value| {
                fields::decrypt_whatsapp_item(&self.cipher, integration_id, space, item, &value)
            })
            .transpose()
    }

    async fn list_whatsapp_items(&self, integration_id: &str, space: &str) -> Result<Vec<String>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare(
            "SELECT item FROM whatsapp_store WHERE integration_id = ?1 AND space = ?2 \
             ORDER BY item",
        )?;
        let items = stmt
            .query_map(params![integration_id, space], |row| row.get(0))?
            .collect::<crate::storage::sql::Result<Vec<String>>>()?;
        Ok(items)
    }

    async fn write_whatsapp(
        &self,
        integration_id: &str,
        writes: Vec<WhatsAppWrite>,
    ) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        let exists: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM integration WHERE id = ?1",
                [integration_id],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_none() {
            bail!("the WhatsApp connection {integration_id} no longer exists");
        }
        for write in writes {
            match write {
                WhatsAppWrite::Put { space, item, value } => {
                    let value = fields::protect_whatsapp_item(
                        &self.cipher,
                        integration_id,
                        space,
                        &item,
                        &value,
                    )?;
                    tx.execute(
                        "INSERT INTO whatsapp_store (integration_id, space, item, value) \
                         VALUES (?1, ?2, ?3, ?4) \
                         ON CONFLICT (integration_id, space, item) \
                         DO UPDATE SET value = excluded.value",
                        params![integration_id, space, item, value],
                    )?;
                }
                WhatsAppWrite::Delete { space, item } => {
                    tx.execute(
                        "DELETE FROM whatsapp_store \
                         WHERE integration_id = ?1 AND space = ?2 AND item = ?3",
                        params![integration_id, space, item],
                    )?;
                }
                WhatsAppWrite::Clear { space } => {
                    tx.execute(
                        "DELETE FROM whatsapp_store WHERE integration_id = ?1 AND space = ?2",
                        params![integration_id, space],
                    )?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    async fn clear_whatsapp(&self, integration_id: &str) -> Result<()> {
        self.conn.lock()?.execute(
            "DELETE FROM whatsapp_store WHERE integration_id = ?1",
            [integration_id],
        )?;
        Ok(())
    }
}
