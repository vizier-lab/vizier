use crate::config::provider::ProviderId;
use crate::time::Timestamp;
use anyhow::Result;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

/// Every permission a role can hold, in the order the Roles page lists them: admin, basics,
/// then feature limits, which cap what anyone holding the role may do on any agent, their own
/// included. Everything else about an agent comes from owning it or from its share.
pub const AVAILABLE_PERMISSIONS: &[&str] = &[
    "users:manage",
    "roles:manage",
    "settings:providers",
    "settings:integrations",
    "settings:secrets",
    "settings:cleanup",
    "agents:view_all",
    "agents:manage_all",
    "agents:create",
    "settings:api_keys",
    "settings:password",
    "agents:secrets",
    "agents:integrations",
    "agents:functions",
    "agents:public_webhooks",
    "agents:shell",
    "agents:model_override",
    "agents:share_conversations",
    "metavizier",
];

/// What became of a permission roles used to hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retired {
    /// Renamed: a stored role is rewritten to the new name.
    Replaced(&'static str),
    /// Now part of `agents:manage_all`; dropped from stored roles unless they had `all_agents:edit`.
    ManageAll,
    /// Now part of owning an agent; dropped from stored roles.
    Owning,
}

/// The permissions of the `all_agents:` / `owned_agents:` model and the old unscoped names.
/// Read by the startup migration and by role saves, which refuse them with their replacement.
pub const RETIRED_PERMISSIONS: &[(&str, Retired)] = &[
    ("all_agents:view", Retired::Replaced("agents:view_all")),
    ("owned_agents:view", Retired::Owning),
    ("all_agents:create", Retired::Replaced("agents:create")),
    ("all_agents:edit", Retired::Replaced("agents:manage_all")),
    ("owned_agents:edit", Retired::Owning),
    ("all_agents:delete", Retired::ManageAll),
    ("owned_agents:delete", Retired::Owning),
    ("all_agents:secret", Retired::Replaced("agents:secrets")),
    ("owned_agents:secret", Retired::Replaced("agents:secrets")),
    ("all_agents:integrations:manage", Retired::Replaced("agents:integrations")),
    ("owned_agents:integrations:manage", Retired::Replaced("agents:integrations")),
    ("all_agents:manage_functions", Retired::Replaced("agents:functions")),
    ("owned_agents:manage_functions", Retired::Replaced("agents:functions")),
    ("all_agents:public_webhooks", Retired::Replaced("agents:public_webhooks")),
    ("owned_agents:public_webhooks", Retired::Replaced("agents:public_webhooks")),
    ("model_override", Retired::Replaced("agents:model_override")),
    ("all_agents:model_override", Retired::Replaced("agents:model_override")),
    ("owned_agents:model_override", Retired::Replaced("agents:model_override")),
    ("all_agents:share_conversations", Retired::Replaced("agents:share_conversations")),
    ("owned_agents:share_conversations", Retired::Replaced("agents:share_conversations")),
    ("agents:shell_config", Retired::Replaced("agents:shell")),
    ("all_agents:view_artifacts", Retired::ManageAll),
    ("owned_agents:view_artifacts", Retired::Owning),
    ("all_agents:manage_artifacts", Retired::ManageAll),
    ("owned_agents:manage_artifacts", Retired::Owning),
    ("all_agents:view_triggers", Retired::ManageAll),
    ("owned_agents:view_triggers", Retired::Owning),
    ("all_agents:manage_triggers", Retired::ManageAll),
    ("owned_agents:manage_triggers", Retired::Owning),
    ("all_agents:show_discord_chats", Retired::ManageAll),
    ("owned_agents:show_discord_chats", Retired::Owning),
    ("all_agents:show_telegram_chats", Retired::ManageAll),
    ("owned_agents:show_telegram_chats", Retired::Owning),
    ("all_agents:show_whatsapp_chats", Retired::ManageAll),
    ("owned_agents:show_whatsapp_chats", Retired::Owning),
];

pub fn retired(permission: &str) -> Option<Retired> {
    RETIRED_PERMISSIONS.iter().find(|(old, _)| *old == permission).map(|(_, r)| *r)
}

/// A stored role's permissions in the current catalogue: renamed ones rewritten, the rest of
/// the old model and anything unknown dropped, without duplicates, in catalogue order.
pub fn current_permissions(stored: &[String]) -> Vec<String> {
    let kept: Vec<&str> = stored
        .iter()
        .filter_map(|p| match retired(p) {
            Some(Retired::Replaced(new)) => Some(new),
            Some(_) => None,
            None => AVAILABLE_PERMISSIONS.iter().copied().find(|a| a == p),
        })
        .collect();
    AVAILABLE_PERMISSIONS.iter().filter(|p| kept.contains(p)).map(|p| p.to_string()).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Role {
    pub role_id: String,
    pub name: String,
    pub permissions: Vec<String>,
    pub is_system: bool,
    pub created_at: Timestamp,
    /// `None`: every provider, including ones added later. `Some(list)`: only these collections
    /// and providers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<Vec<ProviderId>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub user_id: String,
    pub username: String,
    pub password_hash: String,
    pub role_id: String,
    pub created_at: Timestamp,
}

/// A drawn face: the name of every part and color, so a later change to how a face is picked
/// never changes one that was saved. Which parts exist is the client's knowledge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Look {
    pub hair: String,
    pub eyes: String,
    pub eyebrows: String,
    pub mouth: String,
    pub head: String,
    pub nose: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glasses: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beard: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earrings: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freckles: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hair_accessories: Option<String>,
    /// The color behind the face, as `#rrggbb`.
    pub ground: String,
    /// `#rrggbb`.
    pub hair_color: String,
    /// `#rrggbb`.
    pub skin: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserProfile {
    pub user_id: String,
    pub discord_id: Option<String>,
    pub discord_username: Option<String>,
    pub telegram_id: Option<String>,
    pub telegram_username: Option<String>,
    #[serde(default)]
    pub alias: Vec<String>,
    /// Shown instead of the username.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    /// For the person and the agents they talk to. Never shown to another person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// The saved drawn face; `None` is the one drawn from the account's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// The upload id of the photo shown instead of the drawn face.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
    /// The new account has not answered "This is you" yet.
    #[serde(default)]
    pub welcome: bool,
}

/// What to change of a profile; `None` keeps the stored value.
#[derive(Debug, Clone, Default)]
pub struct ProfilePatch {
    pub alias: Option<Vec<String>>,
    pub display_name: Option<Option<String>>,
    pub bio: Option<Option<String>>,
    pub notes: Option<Option<String>>,
    pub look: Option<Look>,
    pub photo: Option<Option<String>>,
    pub welcome: Option<bool>,
    /// Forget what was typed by hand for this platform (#82).
    pub clear_platform: Option<crate::schema::ChannelPlatform>,
}

/// A profile on both sides of a change.
#[derive(Debug, Clone)]
pub struct ProfileChange {
    pub before: UserProfile,
    pub after: UserProfile,
}

impl UserProfile {
    pub fn blank(user_id: &str) -> Self {
        Self { user_id: user_id.to_string(), ..Default::default() }
    }

    pub fn apply(&mut self, patch: ProfilePatch) {
        let ProfilePatch { alias, display_name, bio, notes, look, photo, welcome, clear_platform } = patch;
        if let Some(alias) = alias {
            self.alias = alias;
        }
        if let Some(display_name) = display_name {
            self.display_name = display_name;
        }
        if let Some(bio) = bio {
            self.bio = bio;
        }
        if let Some(notes) = notes {
            self.notes = notes;
        }
        if let Some(look) = look {
            self.look = Some(look);
        }
        if let Some(photo) = photo {
            self.photo = photo;
        }
        if let Some(welcome) = welcome {
            self.welcome = welcome;
        }
        if let Some(platform) = clear_platform {
            self.clear_platform(platform);
        }
    }

    /// Forget the id and username typed by hand for `platform`, which a proven link replaces;
    /// `false` when there were none. Tracked for removal in #82.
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
    /// Where this key may go. `None` is a key made before scopes existed and behaves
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
    /// Replace the role's model limit: `None` allows every provider, `Some(list)` only those.
    async fn update_role_models(
        &self,
        role_id: &str,
        models: Option<Vec<ProviderId>>,
    ) -> Result<()>;
    async fn delete_role(&self, role_id: &str) -> Result<()>;
    async fn get_system_role(&self) -> Result<Option<Role>>;

    async fn get_user_profile(&self, user_id: &str) -> Result<Option<UserProfile>>;
    async fn upsert_user_profile(&self, user_id: &str, profile: &UserProfile) -> Result<()>;
    /// Apply `patch` to the stored profile in one transaction, so two changes of different fields
    /// both stay. An error when the account is gone: a late save must not bring its data back.
    async fn change_user_profile(&self, user_id: &str, patch: ProfilePatch) -> Result<ProfileChange>;
    /// People with their profiles: those of `ids` that exist, or everyone.
    async fn people(&self, ids: Option<&[String]>) -> Result<Vec<(User, Option<UserProfile>)>>;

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

    #[test]
    fn the_catalogue_is_install_wide_only() {
        assert_eq!(AVAILABLE_PERMISSIONS.len(), 19);
        assert!(!AVAILABLE_PERMISSIONS.iter().any(|p| p.starts_with("all_agents:") || p.starts_with("owned_agents:")));
        assert!(!AVAILABLE_PERMISSIONS.contains(&"all_agents:projects"));
        for (old, r) in RETIRED_PERMISSIONS {
            assert!(!AVAILABLE_PERMISSIONS.contains(old), "{old}");
            if let Retired::Replaced(new) = r {
                assert!(AVAILABLE_PERMISSIONS.contains(new), "{new}");
            }
        }
    }

    #[test]
    fn no_stored_role_gains_install_integrations() {
        let held: Vec<String> = RETIRED_PERMISSIONS
            .iter()
            .map(|(old, _)| *old)
            .chain(AVAILABLE_PERMISSIONS.iter().copied().filter(|p| *p != "settings:integrations"))
            .map(String::from)
            .collect();
        assert!(!current_permissions(&held).contains(&"settings:integrations".to_string()));
    }

    #[test]
    fn no_stored_role_gains_cleanup() {
        let held: Vec<String> = RETIRED_PERMISSIONS
            .iter()
            .map(|(old, _)| *old)
            .chain(AVAILABLE_PERMISSIONS.iter().copied().filter(|p| *p != "settings:cleanup"))
            .map(String::from)
            .collect();
        assert!(!current_permissions(&held).contains(&"settings:cleanup".to_string()));
    }

    #[test]
    fn no_stored_role_gains_metavizier() {
        let held: Vec<String> = RETIRED_PERMISSIONS
            .iter()
            .map(|(old, _)| *old)
            .chain(AVAILABLE_PERMISSIONS.iter().copied().filter(|p| *p != "metavizier"))
            .map(String::from)
            .collect();
        assert!(!current_permissions(&held).contains(&"metavizier".to_string()));
    }

    #[test]
    fn old_roles_map_to_the_new_catalogue() {
        let v = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            current_permissions(&v(&["all_agents:create", "owned_agents:edit", "owned_agents:secret", "agents:shell_config", "model_override"])),
            v(&["agents:create", "agents:secrets", "agents:shell", "agents:model_override"])
        );
        assert_eq!(
            current_permissions(&v(&["all_agents:view", "all_agents:edit", "all_agents:view_artifacts"])),
            v(&["agents:view_all", "agents:manage_all"])
        );
        assert_eq!(current_permissions(&v(&["all_agents:view_artifacts"])), Vec::<String>::new());
        assert_eq!(
            current_permissions(&v(&["all_agents:secret", "owned_agents:secret", "users:manage", "nonsense"])),
            v(&["users:manage", "agents:secrets"])
        );
        let current = v(AVAILABLE_PERMISSIONS);
        assert_eq!(current_permissions(&current), current);
    }

    #[test]
    fn the_workspace_permissions_are_gone() {
        assert!(!AVAILABLE_PERMISSIONS.contains(&"workspaces:create"));
        assert!(!AVAILABLE_PERMISSIONS.contains(&"all_workspaces:manage"));
    }

    #[test]
    fn a_profile_stored_before_names_and_faces_reads_as_empty() {
        let old = r#"{"user_id":"u1","discord_id":null,"discord_username":null,
            "telegram_id":null,"telegram_username":null,"alias":["Rin"]}"#;
        let p: UserProfile = serde_json::from_str(old).unwrap();
        assert_eq!(p.alias, ["Rin"]);
        assert!(p.display_name.is_none() && p.bio.is_none() && p.notes.is_none());
        assert!(p.look.is_none() && p.photo.is_none() && !p.welcome);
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
