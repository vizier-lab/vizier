use crate::time::Timestamp;
use anyhow::Result;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

pub const AVAILABLE_PERMISSIONS: &[&str] = &[
    "all_agents:view",
    "owned_agents:view",
    "all_agents:create",
    "all_agents:edit",
    "owned_agents:edit",
    "all_agents:delete",
    "owned_agents:delete",
    "settings:providers",
    "model_override",
    "all_agents:integrations:manage",
    "owned_agents:integrations:manage",
    "all_agents:secret",
    "owned_agents:secret",
    "all_agents:view_artifacts",
    "owned_agents:view_artifacts",
    "all_agents:manage_artifacts",
    "owned_agents:manage_artifacts",
    "all_agents:manage_functions",
    "owned_agents:manage_functions",
    "all_agents:view_triggers",
    "owned_agents:view_triggers",
    "all_agents:manage_triggers",
    "owned_agents:manage_triggers",
    "all_agents:public_webhooks",
    "owned_agents:public_webhooks",
    "all_agents:projects",
    "owned_agents:projects",
    "all_agents:share_conversations",
    "owned_agents:share_conversations",
    "all_agents:show_discord_chats",
    "owned_agents:show_discord_chats",
    "all_agents:show_telegram_chats",
    "owned_agents:show_telegram_chats",
    "all_agents:show_whatsapp_chats",
    "owned_agents:show_whatsapp_chats",
    "agents:shell_config",
    "settings:password",
    "settings:api_keys",
    "users:manage",
    "roles:manage",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Role {
    pub role_id: String,
    pub name: String,
    pub permissions: Vec<String>,
    pub is_system: bool,
    pub created_at: Timestamp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub user_id: String,
    pub username: String,
    pub password_hash: String,
    pub role_id: String,
    pub created_at: Timestamp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    pub user_id: String,
    pub discord_id: Option<String>,
    pub discord_username: Option<String>,
    pub telegram_id: Option<String>,
    pub telegram_username: Option<String>,
    #[serde(default)]
    pub alias: Vec<String>,
}

impl UserProfile {
    /// Forget the id and username typed by hand for `platform`, which a proven link replaces
    /// (spec 069); `false` when there were none. Tracked for removal in #82.
    pub fn clear_platform(&mut self, platform: crate::schema::ChannelPlatform) -> bool {
        use crate::schema::ChannelPlatform;
        let (id, username) = match platform {
            ChannelPlatform::Discord => (&mut self.discord_id, &mut self.discord_username),
            ChannelPlatform::Telegram => (&mut self.telegram_id, &mut self.telegram_username),
            // Never typed by hand: WhatsApp accounts are only ever proven.
            ChannelPlatform::WhatsApp => return false,
        };
        let had_id = id.take().is_some();
        let had_username = username.take().is_some();
        had_id || had_username
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKey {
    pub id: String,
    pub user_id: String,
    pub name: String,
    pub key_hash: String,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
    /// The first characters of the key, kept to tell keys apart on the API keys page. Keys made
    /// before it was kept have none.
    #[serde(default)]
    pub prefix: Option<String>,
    /// Where this key may go (T109, FR-062). `None` is a key made before scopes existed and behaves
    /// exactly as it always has. `Some(list)` acts as its owner but reaches only the surfaces the
    /// list names (`vizier_http::auth::middleware::scoped_key_may_reach`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Vec<String>>,
}

/// When a person was last seen, and when they were here before that (spec 024: "Since you were
/// away" starts from `previous_visit_at`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visit {
    pub last_seen_at: Option<Timestamp>,
    pub previous_visit_at: Option<Timestamp>,
}

/// A gap longer than this between two requests starts a new visit.
pub const VISIT_GAP_MINUTES: i64 = 30;

impl Visit {
    /// The visit after a request at `now`: within [`VISIT_GAP_MINUTES`] of the last one it is the
    /// same visit and only `last_seen_at` moves; after a longer gap `last_seen_at` becomes the
    /// previous visit first.
    pub fn seen_at(&self, now: Timestamp) -> Visit {
        let new_visit = self
            .last_seen_at
            .is_some_and(|last| now - last > chrono::Duration::minutes(VISIT_GAP_MINUTES));
        Visit {
            last_seen_at: Some(now),
            previous_visit_at: if new_visit {
                self.last_seen_at
            } else {
                self.previous_visit_at
            },
        }
    }
}

#[async_trait::async_trait]
pub trait UserStorage {
    async fn get_user(&self, username: &str) -> Result<Option<User>>;
    async fn get_user_by_id(&self, user_id: &str) -> Result<Option<User>>;
    async fn create_user(&self, username: &str, password_hash: &str, role_id: &str)
    -> Result<User>;
    async fn update_user(
        &self,
        user_id: &str,
        username: Option<&str>,
        role_id: Option<&str>,
    ) -> Result<()>;
    async fn delete_user(&self, user_id: &str) -> Result<()>;
    async fn list_users(&self) -> Result<Vec<User>>;
    async fn update_password(&self, user_id: &str, password_hash: &str) -> Result<()>;
    async fn user_exists(&self) -> Result<bool>;

    /// Notes that `user_id` made a request at `now` and returns the visit as it now stands.
    async fn record_visit(&self, user_id: &str, now: Timestamp) -> Result<Visit>;
    async fn get_visit(&self, user_id: &str) -> Result<Visit>;

    async fn create_role(
        &self,
        name: &str,
        permissions: Vec<String>,
        is_system: bool,
    ) -> Result<Role>;
    async fn get_role(&self, role_id: &str) -> Result<Option<Role>>;
    async fn list_roles(&self) -> Result<Vec<Role>>;
    async fn update_role(&self, role_id: &str, name: &str, permissions: Vec<String>) -> Result<()>;
    async fn delete_role(&self, role_id: &str) -> Result<()>;
    async fn get_system_role(&self) -> Result<Option<Role>>;

    async fn get_user_profile(&self, user_id: &str) -> Result<Option<UserProfile>>;
    async fn upsert_user_profile(&self, user_id: &str, profile: &UserProfile) -> Result<()>;

    async fn create_api_key(
        &self,
        user_id: &str,
        name: &str,
        key_hash: &str,
        prefix: &str,
        expires_at: Option<Timestamp>,
        capabilities: Option<Vec<String>>,
    ) -> Result<ApiKey>;
    async fn get_api_key_by_hash(&self, key_hash: &str) -> Result<Option<ApiKey>>;
    async fn list_api_keys(&self, user_id: &str) -> Result<Vec<ApiKey>>;
    async fn delete_api_key(&self, key_id: &str) -> Result<()>;
    async fn update_api_key_last_used(&self, key_id: &str) -> Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minutes: i64) -> Timestamp {
        DateTime::parse_from_rfc3339("2026-10-23T09:00:00Z")
            .unwrap()
            .with_timezone(&Local)
            + chrono::Duration::minutes(minutes)
    }

    /// The permission catalogue is the single list roles, the system role and the WebUI read;
    /// adding a project permission is a catalogue change, not a migration (spec 040 FR-019).
    #[test]
    fn model_override_is_one_unscoped_permission() {
        assert!(AVAILABLE_PERMISSIONS.contains(&"model_override"));
        assert!(!AVAILABLE_PERMISSIONS.contains(&"all_agents:model_override"));
        assert!(!AVAILABLE_PERMISSIONS.contains(&"owned_agents:model_override"));
    }

    #[test]
    fn the_project_permissions_are_pinned() {
        assert!(AVAILABLE_PERMISSIONS.contains(&"all_agents:projects"));
        assert!(AVAILABLE_PERMISSIONS.contains(&"owned_agents:projects"));
    }

    /// Spec 064: Workspaces were removed with their permissions.
    #[test]
    fn the_share_permissions_are_pinned() {
        assert!(AVAILABLE_PERMISSIONS.contains(&"all_agents:share_conversations"));
        assert!(AVAILABLE_PERMISSIONS.contains(&"owned_agents:share_conversations"));
    }

    #[test]
    fn the_workspace_permissions_are_gone() {
        assert!(!AVAILABLE_PERMISSIONS.contains(&"workspaces:create"));
        assert!(!AVAILABLE_PERMISSIONS.contains(&"all_workspaces:manage"));
    }

    #[test]
    fn a_first_request_has_no_previous_visit() {
        let v = Visit::default().seen_at(at(0));
        assert_eq!(
            v,
            Visit {
                last_seen_at: Some(at(0)),
                previous_visit_at: None
            }
        );
    }

    #[test]
    fn requests_within_the_gap_are_one_visit() {
        let v = Visit::default()
            .seen_at(at(0))
            .seen_at(at(20))
            .seen_at(at(49));
        assert_eq!(v.last_seen_at, Some(at(49)));
        assert_eq!(v.previous_visit_at, None);
    }

    #[test]
    fn a_long_gap_starts_a_new_visit_and_keeps_where_the_last_one_ended() {
        let v = Visit::default()
            .seen_at(at(0))
            .seen_at(at(10))
            .seen_at(at(200));
        assert_eq!(v.previous_visit_at, Some(at(10)));
        assert_eq!(v.last_seen_at, Some(at(200)));
        // And the next request in the same visit leaves the previous one alone.
        assert_eq!(v.seen_at(at(210)).previous_visit_at, Some(at(10)));
    }
}
