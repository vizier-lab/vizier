//! A person's API keys. All of it needs `settings:api_keys`.

use base64::Engine;
use chrono::{DateTime, Local};
use serde::Serialize;
use chrono::Duration;
use sha2::{Digest, Sha256};

use crate::{
    access,
    auth::Principal,
    service::{
        ServiceError, Services,
        page::{Listing, SortKey, SortOrder},
        users::fail,
    },
    storage::user::{ApiKey, UserStorage},
};

const NEEDS: &str = "settings:api_keys";

/// A new key: `(raw_key, key_hash)`. The raw key is shown once; only the hash is stored.
pub fn generate() -> (String, String) {
    let bytes: Vec<u8> = rand::random_iter::<u8>().take(32).collect();
    let raw = format!("vk_{}", base64::engine::general_purpose::URL_SAFE.encode(&bytes));
    let key_hash = hash(&raw);
    (raw, key_hash)
}

/// SHA-256 as lowercase hex.
pub fn hash(api_key: &str) -> String {
    Sha256::digest(api_key.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The capabilities a key may be scoped to.
///
/// One name, not `live_voice:start` / `live_voice:speak`: nothing needs that split yet, and adding
/// a finer name later is cheaper than withdrawing one a third party already holds.
pub const CAPABILITY_LIVE_VOICE: &str = "live_voice";

/// Every capability a key may name. A scope that names nothing, or a name not listed here, is
/// refused rather than stored as a key that can reach nothing.
pub const CAPABILITIES: &[&str] = &[CAPABILITY_LIVE_VOICE];

fn check_capabilities(capabilities: &[String]) -> Result<(), ServiceError> {
    if capabilities.is_empty() {
        return Err(ServiceError::invalid("capabilities: name at least one, or leave it out"));
    }
    match capabilities.iter().find(|c| !CAPABILITIES.contains(&c.as_str())) {
        Some(unknown) => Err(ServiceError::invalid(format!(
            "capabilities: unknown capability `{unknown}` (known: {})",
            CAPABILITIES.join(", ")
        ))),
        None => Ok(()),
    }
}

/// Returns the stored key and the raw key (shown once).
///
/// `capabilities: None` is a key that carries its owner's permissions — every key made before
/// scopes existed, and every key the settings page makes today. That is a deliberate choice, not an
/// accident: changing it would break keys already in someone's hands.
pub async fn create(
    services: &Services,
    principal: &Principal,
    name: &str,
    expires_in_days: Option<i64>,
) -> Result<(ApiKey, String), ServiceError> {
    create_scoped(services, principal, name, expires_in_days, None).await
}

/// The same, with the capabilities spelled out. `Some(list)` is a key that acts as its owner but
/// reaches only what the list names.
///
/// A separate name rather than a fifth parameter on `create`: every existing caller means "my own
/// permissions", and a defaulted argument at a call site is a decision nobody reads.
pub async fn create_scoped(
    services: &Services,
    principal: &Principal,
    name: &str,
    expires_in_days: Option<i64>,
    capabilities: Option<Vec<String>>,
) -> Result<(ApiKey, String), ServiceError> {
    access::require(principal, NEEDS)?;
    if let Some(capabilities) = &capabilities {
        check_capabilities(capabilities)?;
    }
    let (raw, key_hash) = generate();
    let expires_at = expires_in_days.map(|days| crate::time::now() + Duration::days(days));
    let key = services
        .deps()
        .storage
        .create_api_key(
            &principal.user_id,
            name,
            &key_hash,
            &raw[..raw.len().min(7)],
            expires_at,
            capabilities,
        )
        .await
        .map_err(|e| fail("Failed to create API key", e))?;
    Ok((key, raw))
}

pub async fn list(services: &Services, principal: &Principal) -> Result<Vec<ApiKey>, ServiceError> {
    access::require(principal, NEEDS)?;
    services
        .deps()
        .storage
        .list_api_keys(&principal.user_id)
        .await
        .map_err(|e| fail("Failed to list API keys", e))
}

pub async fn delete(services: &Services, principal: &Principal, key_id: &str) -> Result<(), ServiceError> {
    access::require(principal, NEEDS)?;
    let storage = &services.deps().storage;
    let keys = storage
        .list_api_keys(&principal.user_id)
        .await
        .map_err(|e| fail("Failed to verify API key ownership", e))?;
    if !keys.iter().any(|k| k.id == key_id) {
        return Err(ServiceError::NotFound("API key not found".into()));
    }
    storage
        .delete_api_key(key_id)
        .await
        .map_err(|e| fail("Failed to delete API key", e))?;
    // T110/FR-063: a session opened with this key ends with it. After the delete, never before —
    // a failed delete must not take a call down with it — and through the registry's own release
    // path, so the microphone is let go the way every other ending lets it go.
    {
        let ended = services
            .deps()
            .live_voice
            .end_owned_by_key(key_id, crate::live_voice::EndReason::KeyRevoked)
            .await;
        if ended > 0 {
            tracing::info!(key_id, ended, "a revoked API key ended its live voice session");
        }
    }
    Ok(())
}


/// One API key as its owner sees it: never the key itself.
#[derive(Debug, Serialize, Clone)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ApiKeyResponse {
    pub id: String,
    pub name: String,
    /// What the key may do; absent for a key that carries its owner's permissions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Vec<String>>,
    /// The first characters of the key; empty for a key made before they were kept.
    pub prefix: Option<String>,
    pub expires_at: Option<DateTime<Local>>,
    pub created_at: DateTime<Local>,
    pub last_used_at: Option<DateTime<Local>>,
}

impl From<ApiKey> for ApiKeyResponse {
    fn from(k: ApiKey) -> Self {
        Self {
            id: k.id,
            name: k.name,
            capabilities: k.capabilities,
            prefix: k.prefix,
            expires_at: k.expires_at,
            created_at: k.created_at,
            last_used_at: k.last_used_at,
        }
    }
}

/// Sorts `created` and `last_used`, newest first; no filters.
pub struct ApiKeyListing;

impl Listing<ApiKeyResponse> for ApiKeyListing {
    fn matches(&self, item: &ApiKeyResponse, q: &str) -> bool {
        item.name.to_lowercase().contains(q)
    }

    fn filter_keys(&self, _: &[ApiKeyResponse]) -> Vec<String> {
        vec![]
    }

    fn in_filter(&self, _: &str, _: &ApiKeyResponse) -> bool {
        false
    }

    fn sort_key(&self, item: &ApiKeyResponse, sort: &str) -> SortKey {
        match sort {
            "last_used" => SortKey::Num(item.last_used_at.map_or(0, |t| t.timestamp_millis())),
            _ => SortKey::Num(item.created_at.timestamp_millis()),
        }
    }

    fn sorts(&self) -> &'static [&'static str] {
        &["created", "last_used"]
    }

    fn default_order(&self, _: &str) -> SortOrder {
        SortOrder::Desc
    }
}

#[cfg(test)]
mod tests {
    use super::check_capabilities;

    #[test]
    fn only_known_capabilities_make_a_scope() {
        assert!(check_capabilities(&["live_voice".into()]).is_ok());
        assert!(check_capabilities(&[]).is_err(), "an empty scope reaches nothing");
        assert!(check_capabilities(&["users:manage".into()]).is_err());
    }
}
