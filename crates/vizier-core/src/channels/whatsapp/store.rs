//! The library's storage backend over vizier's own database (`storage::whatsapp`): one linked
//! device per integration, every record an item of a named space. Records are JSON, so binary
//! values are arrays or base64 strings.
//!
//! One reader owns a device at a time (`ChannelConnections`), so a read-then-write only has to
//! be safe against this process's own tasks: `rmw` serialises those.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Serialize;
use serde::de::DeserializeOwned;
use wacore::appstate::hash::HashState;
use wacore::appstate::processor::AppStateMutationMAC;
use wacore::store::Device;
use wacore::store::error::{Result, StoreError};
use wacore::store::traits::*;
use whatsapp_rust::bytes::Bytes;

use crate::storage::VizierStorage;
use crate::storage::whatsapp::{WhatsAppStorage, WhatsAppWrite};

const IDENTITY: &str = "identity";
const SESSION: &str = "session";
const PREKEY: &str = "prekey";
const SIGNED_PREKEY: &str = "signed_prekey";
const SENDER_KEY: &str = "sender_key";
const SYNC_KEY: &str = "sync_key";
const SYNC_META: &str = "sync_meta";
const VERSION: &str = "version";
const MAC: &str = "mac";
const SENDER_KEY_DEVICE: &str = "sender_key_device";
const LID: &str = "lid";
const PN: &str = "pn";
const BASE_KEY: &str = "base_key";
const DEVICES: &str = "devices";
const GROUP: &str = "group";
const TC_TOKEN: &str = "tc_token";
const SENT: &str = "sent";
const SECRET: &str = "secret";
const DEVICE: &str = "device";
/// What the reader itself remembers about the device.
pub(super) const META: &str = "meta";

/// Joins the parts of a compound item name. No JID or message id contains it.
const SEP: char = '\u{1f}';
const LATEST: &str = "latest";
const CURRENT: &str = "current";

fn join(parts: &[&str]) -> String {
    parts.join(&SEP.to_string())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn failed(error: anyhow::Error) -> StoreError {
    StoreError::Database(error.into())
}

fn corrupt(error: impl std::error::Error + Send + Sync + 'static) -> StoreError {
    StoreError::Serialization(Box::new(error))
}

fn put<T: Serialize + ?Sized>(
    space: &'static str,
    item: impl Into<String>,
    value: &T,
) -> Result<WhatsAppWrite> {
    Ok(WhatsAppWrite::Put {
        space,
        item: item.into(),
        value: serde_json::to_string(value).map_err(corrupt)?,
    })
}

fn put_bytes(space: &'static str, item: impl Into<String>, value: &[u8]) -> Result<WhatsAppWrite> {
    put(space, item, &BASE64.encode(value))
}

fn delete(space: &'static str, item: impl Into<String>) -> WhatsAppWrite {
    WhatsAppWrite::Delete {
        space,
        item: item.into(),
    }
}

pub struct DeviceBackend {
    storage: Arc<VizierStorage>,
    integration_id: String,
    rmw: tokio::sync::Mutex<()>,
}

impl DeviceBackend {
    pub fn new(storage: Arc<VizierStorage>, integration_id: impl Into<String>) -> Self {
        Self {
            storage,
            integration_id: integration_id.into(),
            rmw: tokio::sync::Mutex::new(()),
        }
    }

    async fn get<T: DeserializeOwned>(&self, space: &str, item: &str) -> Result<Option<T>> {
        self.storage
            .get_whatsapp_item(&self.integration_id, space, item)
            .await
            .map_err(failed)?
            .map(|value| serde_json::from_str(&value).map_err(corrupt))
            .transpose()
    }

    async fn get_bytes(&self, space: &str, item: &str) -> Result<Option<Vec<u8>>> {
        self.get::<String>(space, item)
            .await?
            .map(|value| BASE64.decode(value).map_err(corrupt))
            .transpose()
    }

    async fn items(&self, space: &str) -> Result<Vec<String>> {
        self.storage
            .list_whatsapp_items(&self.integration_id, space)
            .await
            .map_err(failed)
    }

    async fn write(&self, writes: Vec<WhatsAppWrite>) -> Result<()> {
        if writes.is_empty() {
            return Ok(());
        }
        self.storage
            .write_whatsapp(&self.integration_id, writes)
            .await
            .map_err(failed)
    }

    /// Delete every record of `space` that `expired` says is over, and count them.
    async fn sweep<T: DeserializeOwned>(
        &self,
        space: &'static str,
        expired: impl Fn(&T) -> bool + Send,
    ) -> Result<u32> {
        let _guard = self.rmw.lock().await;
        let mut writes = Vec::new();
        for item in self.items(space).await? {
            if let Some(record) = self.get::<T>(space, &item).await?
                && expired(&record)
            {
                writes.push(delete(space, item));
            }
        }
        let count = writes.len() as u32;
        self.write(writes).await?;
        Ok(count)
    }
}

#[async_trait]
impl SignalStore for DeviceBackend {
    async fn put_identity(&self, address: &str, key: [u8; 32]) -> Result<()> {
        self.write(vec![put(IDENTITY, address, &key)?]).await
    }

    async fn put_identities_batch(&self, identities: &[(Arc<str>, [u8; 32])]) -> Result<()> {
        let writes = identities
            .iter()
            .map(|(address, key)| put(IDENTITY, address.as_ref(), key))
            .collect::<Result<_>>()?;
        self.write(writes).await
    }

    async fn load_identity(&self, address: &str) -> Result<Option<[u8; 32]>> {
        self.get(IDENTITY, address).await
    }

    async fn delete_identity(&self, address: &str) -> Result<()> {
        self.write(vec![delete(IDENTITY, address)]).await
    }

    async fn get_session(&self, address: &str) -> Result<Option<Bytes>> {
        Ok(self.get_bytes(SESSION, address).await?.map(Bytes::from))
    }

    async fn put_session(&self, address: &str, session: &[u8]) -> Result<()> {
        self.write(vec![put_bytes(SESSION, address, session)?]).await
    }

    async fn put_sessions_batch(&self, sessions: &[(Arc<str>, Bytes)]) -> Result<()> {
        let writes = sessions
            .iter()
            .map(|(address, session)| put_bytes(SESSION, address.as_ref(), session))
            .collect::<Result<_>>()?;
        self.write(writes).await
    }

    async fn delete_session(&self, address: &str) -> Result<()> {
        self.write(vec![delete(SESSION, address)]).await
    }

    async fn has_signal_state_for_user(&self, user: &str) -> Result<bool> {
        let of_user = |address: &String| {
            address
                .strip_prefix(user)
                .is_some_and(|rest| rest.starts_with('@') || rest.starts_with(':'))
        };
        Ok(self.items(SESSION).await?.iter().any(of_user)
            || self.items(IDENTITY).await?.iter().any(of_user))
    }

    // Whether a prekey was uploaded is not kept: the library tracks that on the device record.
    async fn store_prekey(&self, id: u32, record: &[u8], _uploaded: bool) -> Result<()> {
        self.write(vec![put_bytes(PREKEY, id.to_string(), record)?])
            .await
    }

    async fn store_prekeys_batch(&self, keys: &[(u32, Bytes)], _uploaded: bool) -> Result<()> {
        let writes = keys
            .iter()
            .map(|(id, record)| put_bytes(PREKEY, id.to_string(), record))
            .collect::<Result<_>>()?;
        self.write(writes).await
    }

    async fn load_prekey(&self, id: u32) -> Result<Option<Bytes>> {
        Ok(self
            .get_bytes(PREKEY, &id.to_string())
            .await?
            .map(Bytes::from))
    }

    // Nothing to mark, and so a consumed key is never written back.
    async fn mark_prekeys_uploaded(&self, _ids: &[u32]) -> Result<()> {
        Ok(())
    }

    async fn remove_prekey(&self, id: u32) -> Result<()> {
        self.write(vec![delete(PREKEY, id.to_string())]).await
    }

    async fn get_max_prekey_id(&self) -> Result<u32> {
        Ok(self
            .items(PREKEY)
            .await?
            .iter()
            .filter_map(|item| item.parse().ok())
            .max()
            .unwrap_or(0))
    }

    async fn store_signed_prekey(&self, id: u32, record: &[u8]) -> Result<()> {
        self.write(vec![put_bytes(SIGNED_PREKEY, id.to_string(), record)?])
            .await
    }

    async fn load_signed_prekey(&self, id: u32) -> Result<Option<Vec<u8>>> {
        self.get_bytes(SIGNED_PREKEY, &id.to_string()).await
    }

    async fn load_all_signed_prekeys(&self) -> Result<Vec<(u32, Vec<u8>)>> {
        let mut keys = Vec::new();
        for item in self.items(SIGNED_PREKEY).await? {
            if let Ok(id) = item.parse()
                && let Some(record) = self.get_bytes(SIGNED_PREKEY, &item).await?
            {
                keys.push((id, record));
            }
        }
        Ok(keys)
    }

    async fn remove_signed_prekey(&self, id: u32) -> Result<()> {
        self.write(vec![delete(SIGNED_PREKEY, id.to_string())])
            .await
    }

    async fn put_sender_key(&self, address: &str, record: &[u8]) -> Result<()> {
        self.write(vec![put_bytes(SENDER_KEY, address, record)?])
            .await
    }

    async fn put_sender_keys_batch(&self, sender_keys: &[(Arc<str>, Bytes)]) -> Result<()> {
        let writes = sender_keys
            .iter()
            .map(|(address, record)| put_bytes(SENDER_KEY, address.as_ref(), record))
            .collect::<Result<_>>()?;
        self.write(writes).await
    }

    async fn get_sender_key(&self, address: &str) -> Result<Option<Vec<u8>>> {
        self.get_bytes(SENDER_KEY, address).await
    }

    async fn delete_sender_key(&self, address: &str) -> Result<()> {
        self.write(vec![delete(SENDER_KEY, address)]).await
    }
}

#[async_trait]
impl AppSyncStore for DeviceBackend {
    async fn get_sync_key(&self, key_id: &[u8]) -> Result<Option<AppStateSyncKey>> {
        self.get(SYNC_KEY, &hex(key_id)).await
    }

    async fn set_sync_key(&self, key_id: &[u8], key: AppStateSyncKey) -> Result<()> {
        self.write(vec![
            put(SYNC_KEY, hex(key_id), &key)?,
            put(SYNC_META, LATEST, key_id)?,
        ])
        .await
    }

    async fn get_version(&self, name: &str) -> Result<HashState> {
        Ok(self.get(VERSION, name).await?.unwrap_or_default())
    }

    async fn set_version(&self, name: &str, state: HashState) -> Result<()> {
        self.write(vec![put(VERSION, name, &state)?]).await
    }

    async fn put_mutation_macs(
        &self,
        name: &str,
        _version: u64,
        mutations: &[AppStateMutationMAC],
    ) -> Result<()> {
        let writes = mutations
            .iter()
            .map(|m| put_bytes(MAC, join(&[name, &hex(&m.index_mac)]), &m.value_mac))
            .collect::<Result<_>>()?;
        self.write(writes).await
    }

    async fn get_mutation_mac(&self, name: &str, index_mac: &[u8]) -> Result<Option<Vec<u8>>> {
        self.get_bytes(MAC, &join(&[name, &hex(index_mac)])).await
    }

    async fn delete_mutation_macs(&self, name: &str, index_macs: &[Vec<u8>]) -> Result<()> {
        let writes = index_macs
            .iter()
            .map(|mac| delete(MAC, join(&[name, &hex(mac)])))
            .collect();
        self.write(writes).await
    }

    async fn clear_mutation_macs(&self, name: &str) -> Result<()> {
        let prefix = join(&[name, ""]);
        let writes = self
            .items(MAC)
            .await?
            .into_iter()
            .filter(|item| item.starts_with(&prefix))
            .map(|item| delete(MAC, item))
            .collect();
        self.write(writes).await
    }

    async fn get_latest_sync_key_id(&self) -> Result<Option<Vec<u8>>> {
        self.get(SYNC_META, LATEST).await
    }
}

/// A message kept for a retry request: when it was sent, and its encoded payload.
type Sent = (i64, String);

#[async_trait]
impl ProtocolStore for DeviceBackend {
    async fn get_sender_key_devices(&self, group_jid: &str) -> Result<Vec<(String, bool)>> {
        let prefix = join(&[group_jid, ""]);
        let mut devices = Vec::new();
        for item in self.items(SENDER_KEY_DEVICE).await? {
            if let Some(device) = item.strip_prefix(&prefix)
                && let Some(has_key) = self.get(SENDER_KEY_DEVICE, &item).await?
            {
                devices.push((device.to_string(), has_key));
            }
        }
        Ok(devices)
    }

    async fn set_sender_key_status(&self, group_jid: &str, entries: &[(&str, bool)]) -> Result<()> {
        let writes = entries
            .iter()
            .map(|(device, has_key)| {
                put(SENDER_KEY_DEVICE, join(&[group_jid, device]), has_key)
            })
            .collect::<Result<_>>()?;
        self.write(writes).await
    }

    async fn clear_sender_key_devices(&self, group_jid: &str) -> Result<()> {
        let prefix = join(&[group_jid, ""]);
        let writes = self
            .items(SENDER_KEY_DEVICE)
            .await?
            .into_iter()
            .filter(|item| item.starts_with(&prefix))
            .map(|item| delete(SENDER_KEY_DEVICE, item))
            .collect();
        self.write(writes).await
    }

    async fn delete_sender_key_device_rows(&self, device_jids: &[&str]) -> Result<()> {
        if device_jids.is_empty() {
            return Ok(());
        }
        let writes = self
            .items(SENDER_KEY_DEVICE)
            .await?
            .into_iter()
            .filter(|item| {
                item.split_once(SEP)
                    .is_some_and(|(_, device)| device_jids.contains(&device))
            })
            .map(|item| delete(SENDER_KEY_DEVICE, item))
            .collect();
        self.write(writes).await
    }

    async fn clear_all_sender_key_devices(&self) -> Result<()> {
        self.write(vec![WhatsAppWrite::Clear {
            space: SENDER_KEY_DEVICE,
        }])
        .await
    }

    async fn get_lid_mapping(&self, lid: &str) -> Result<Option<LidPnMappingEntry>> {
        self.get(LID, lid).await
    }

    async fn get_pn_mapping(&self, phone: &str) -> Result<Option<LidPnMappingEntry>> {
        match self.get::<String>(PN, phone).await? {
            Some(lid) => self.get(LID, &lid).await,
            None => Ok(None),
        }
    }

    async fn put_lid_mapping(&self, entry: &LidPnMappingEntry) -> Result<()> {
        let _guard = self.rmw.lock().await;
        let mut writes = Vec::new();
        // The reverse index of a number this LID no longer has.
        if let Some(old) = self.get::<LidPnMappingEntry>(LID, &entry.lid).await?
            && old.phone_number != entry.phone_number
        {
            writes.push(delete(PN, old.phone_number));
        }
        writes.push(put(PN, entry.phone_number.clone(), &entry.lid)?);
        writes.push(put(LID, entry.lid.clone(), entry)?);
        self.write(writes).await
    }

    async fn get_all_lid_mappings(&self) -> Result<Vec<LidPnMappingEntry>> {
        let mut entries = Vec::new();
        for item in self.items(LID).await? {
            entries.extend(self.get(LID, &item).await?);
        }
        Ok(entries)
    }

    async fn save_base_key(&self, address: &str, message_id: &str, base_key: &[u8]) -> Result<()> {
        self.write(vec![put_bytes(
            BASE_KEY,
            join(&[address, message_id]),
            base_key,
        )?])
        .await
    }

    async fn has_same_base_key(
        &self,
        address: &str,
        message_id: &str,
        current_base_key: &[u8],
    ) -> Result<bool> {
        Ok(self
            .get_bytes(BASE_KEY, &join(&[address, message_id]))
            .await?
            .is_some_and(|stored| stored == current_base_key))
    }

    async fn delete_base_key(&self, address: &str, message_id: &str) -> Result<()> {
        self.write(vec![delete(BASE_KEY, join(&[address, message_id]))])
            .await
    }

    async fn update_device_list(&self, record: DeviceListRecord) -> Result<()> {
        self.write(vec![put(DEVICES, record.user.clone(), &record)?])
            .await
    }

    async fn update_device_lists(&self, records: Vec<DeviceListRecord>) -> Result<()> {
        let writes = records
            .iter()
            .map(|record| put(DEVICES, record.user.clone(), record))
            .collect::<Result<_>>()?;
        self.write(writes).await
    }

    async fn get_devices(&self, user: &str) -> Result<Option<DeviceListRecord>> {
        self.get(DEVICES, user).await
    }

    async fn delete_devices(&self, user: &str) -> Result<()> {
        self.write(vec![delete(DEVICES, user)]).await
    }

    async fn get_group_metadata(&self, group_jid: &str) -> Result<Option<Vec<u8>>> {
        self.get_bytes(GROUP, group_jid).await
    }

    async fn put_group_metadata(&self, group_jid: &str, blob: &[u8]) -> Result<()> {
        self.write(vec![put_bytes(GROUP, group_jid, blob)?]).await
    }

    async fn delete_group_metadata(&self, group_jid: &str) -> Result<()> {
        self.write(vec![delete(GROUP, group_jid)]).await
    }

    async fn get_tc_token(&self, jid: &str) -> Result<Option<TcTokenEntry>> {
        self.get(TC_TOKEN, jid).await
    }

    async fn put_tc_token(&self, jid: &str, entry: &TcTokenEntry) -> Result<()> {
        let _guard = self.rmw.lock().await;
        self.write(vec![put(TC_TOKEN, jid, entry)?]).await
    }

    async fn delete_tc_token(&self, jid: &str) -> Result<()> {
        self.write(vec![delete(TC_TOKEN, jid)]).await
    }

    async fn get_all_tc_token_jids(&self) -> Result<Vec<String>> {
        self.items(TC_TOKEN).await
    }

    async fn delete_expired_tc_tokens(&self, token_cutoff: i64, sender_cutoff: i64) -> Result<u32> {
        self.sweep(TC_TOKEN, move |entry: &TcTokenEntry| {
            let token_live = !entry.token.is_empty() && entry.token_timestamp >= token_cutoff;
            let sender_live = entry.sender_timestamp.is_some_and(|at| at >= sender_cutoff);
            !token_live && !sender_live
        })
        .await
    }

    async fn touch_tc_token_sender_timestamp(
        &self,
        jid: &str,
        sender_timestamp: i64,
    ) -> Result<()> {
        let _guard = self.rmw.lock().await;
        let entry = match self.get::<TcTokenEntry>(TC_TOKEN, jid).await? {
            Some(mut entry) => {
                entry.sender_timestamp = Some(
                    entry
                        .sender_timestamp
                        .map_or(sender_timestamp, |at| at.max(sender_timestamp)),
                );
                entry
            }
            None => TcTokenEntry {
                token: Vec::new(),
                token_timestamp: sender_timestamp,
                sender_timestamp: Some(sender_timestamp),
            },
        };
        self.write(vec![put(TC_TOKEN, jid, &entry)?]).await
    }

    async fn store_received_tc_token(
        &self,
        jid: &str,
        token: &[u8],
        token_timestamp: i64,
    ) -> Result<()> {
        let _guard = self.rmw.lock().await;
        let existing = self.get::<TcTokenEntry>(TC_TOKEN, jid).await?;
        // Newer wins; a placeholder never blocks the first real token.
        if existing
            .as_ref()
            .is_some_and(|e| !e.token.is_empty() && token_timestamp < e.token_timestamp)
        {
            return Ok(());
        }
        let entry = TcTokenEntry {
            token: token.to_vec(),
            token_timestamp,
            sender_timestamp: existing.and_then(|e| e.sender_timestamp),
        };
        self.write(vec![put(TC_TOKEN, jid, &entry)?]).await
    }

    async fn store_sent_message(
        &self,
        chat_jid: &str,
        message_id: &str,
        payload: &[u8],
    ) -> Result<()> {
        let record: Sent = (crate::time::now().timestamp(), BASE64.encode(payload));
        self.write(vec![put(SENT, join(&[chat_jid, message_id]), &record)?])
            .await
    }

    async fn take_sent_message(&self, chat_jid: &str, message_id: &str) -> Result<Option<Vec<u8>>> {
        let _guard = self.rmw.lock().await;
        let item = join(&[chat_jid, message_id]);
        let Some((_, payload)) = self.get::<Sent>(SENT, &item).await? else {
            return Ok(None);
        };
        self.write(vec![delete(SENT, item)]).await?;
        BASE64.decode(payload).map(Some).map_err(corrupt)
    }

    async fn delete_expired_sent_messages(&self, cutoff_timestamp: i64) -> Result<u32> {
        self.sweep(SENT, move |(at, _): &Sent| *at < cutoff_timestamp)
            .await
    }
}

/// A message secret: its bytes, when it expires (0 = never) and its parent's time (0 = unknown).
type Secret = (String, i64, i64);

#[async_trait]
impl MsgSecretStore for DeviceBackend {
    async fn put_msg_secrets(&self, entries: Vec<MsgSecretEntry>) -> Result<usize> {
        let _guard = self.rmw.lock().await;
        let stored = entries.len();
        // Merged here first: one batch may name a message twice.
        let mut merged: HashMap<String, Secret> = HashMap::new();
        for entry in entries {
            let item = join(&[&entry.chat, &entry.sender, &entry.msg_id]);
            let previous = match merged.get(&item) {
                Some(secret) => Some(secret.clone()),
                None => self.get::<Secret>(SECRET, &item).await?,
            };
            let (expires_at, message_ts) = match previous {
                Some((_, expires_at, message_ts)) => (
                    merge_msg_secret_expiry(expires_at, entry.expires_at),
                    merge_msg_secret_message_ts(message_ts, entry.message_ts),
                ),
                None => (entry.expires_at, entry.message_ts),
            };
            merged.insert(item, (BASE64.encode(entry.secret), expires_at, message_ts));
        }
        let writes = merged
            .into_iter()
            .map(|(item, secret)| put(SECRET, item, &secret))
            .collect::<Result<_>>()?;
        self.write(writes).await?;
        Ok(stored)
    }

    async fn get_msg_secret(
        &self,
        chat: &str,
        sender: &str,
        msg_id: &str,
    ) -> Result<Option<Vec<u8>>> {
        Ok(self
            .get_msg_secret_with_ts(chat, sender, msg_id)
            .await?
            .map(|(secret, _)| secret))
    }

    async fn get_msg_secret_with_ts(
        &self,
        chat: &str,
        sender: &str,
        msg_id: &str,
    ) -> Result<Option<(Vec<u8>, i64)>> {
        let Some((secret, _, message_ts)) = self
            .get::<Secret>(SECRET, &join(&[chat, sender, msg_id]))
            .await?
        else {
            return Ok(None);
        };
        Ok(Some((
            BASE64.decode(secret).map_err(corrupt)?,
            message_ts,
        )))
    }

    async fn delete_expired_msg_secrets(&self, cutoff_timestamp: i64) -> Result<u32> {
        self.sweep(SECRET, move |(_, expires_at, _): &Secret| {
            *expires_at != 0 && *expires_at <= cutoff_timestamp
        })
        .await
    }
}

#[async_trait]
impl DeviceStore for DeviceBackend {
    async fn save(&self, device: &Device) -> Result<()> {
        self.write(vec![put(DEVICE, CURRENT, device)?]).await
    }

    async fn load(&self) -> Result<Option<Device>> {
        Ok(self.get::<Device>(DEVICE, CURRENT).await?.map(|mut device| {
            // Not serialised: how the device describes itself, the same at every start.
            let fresh = Device::new();
            device.device_props = fresh.device_props;
            device.client_profile = fresh.client_profile;
            device
        }))
    }

    async fn exists(&self) -> Result<bool> {
        Ok(!self.items(DEVICE).await?.is_empty())
    }

    async fn create(&self) -> Result<i32> {
        let _guard = self.rmw.lock().await;
        if !self.exists().await? {
            self.save(&Device::new()).await?;
        }
        Ok(1)
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
