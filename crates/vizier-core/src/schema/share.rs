//! Who an agent is shared with, and what each of them may do on it.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// One thing a sharee may be allowed to do on someone else's agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShareGrant {
    Chat,
    MemoryRead,
    MemoryWrite,
    ArtifactsRead,
    ArtifactsManage,
    TasksRead,
    TasksManage,
    PlatformChats,
    ShareConversations,
    ModelOverride,
}

impl ShareGrant {
    pub const ALL: [ShareGrant; 10] = [
        ShareGrant::Chat,
        ShareGrant::MemoryRead,
        ShareGrant::MemoryWrite,
        ShareGrant::ArtifactsRead,
        ShareGrant::ArtifactsManage,
        ShareGrant::TasksRead,
        ShareGrant::TasksManage,
        ShareGrant::PlatformChats,
        ShareGrant::ShareConversations,
        ShareGrant::ModelOverride,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ShareGrant::Chat => "chat",
            ShareGrant::MemoryRead => "memory:read",
            ShareGrant::MemoryWrite => "memory:write",
            ShareGrant::ArtifactsRead => "artifacts:read",
            ShareGrant::ArtifactsManage => "artifacts:manage",
            ShareGrant::TasksRead => "tasks:read",
            ShareGrant::TasksManage => "tasks:manage",
            ShareGrant::PlatformChats => "platform_chats",
            ShareGrant::ShareConversations => "share_conversations",
            ShareGrant::ModelOverride => "model_override",
        }
    }
}

impl fmt::Display for ShareGrant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ShareGrant {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        ShareGrant::ALL
            .into_iter()
            .find(|g| g.as_str() == s)
            .ok_or_else(|| format!("unknown share grant `{s}`"))
    }
}

impl Serialize for ShareGrant {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ShareGrant {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// A named set of grants. Shares store grants; the preset is read back from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    Chat,
    Collaborator,
    Full,
}

impl Preset {
    pub fn grants(self) -> BTreeSet<ShareGrant> {
        use ShareGrant::*;
        match self {
            Preset::Chat => [Chat].into(),
            Preset::Collaborator => [Chat, MemoryRead, ArtifactsRead, TasksRead].into(),
            Preset::Full => ShareGrant::ALL.into(),
        }
    }

    /// The preset these grants are exactly, if any.
    pub fn of(grants: &BTreeSet<ShareGrant>) -> Option<Preset> {
        [Preset::Chat, Preset::Collaborator, Preset::Full]
            .into_iter()
            .find(|p| &p.grants() == grants)
    }
}

/// One person's access to one agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Share {
    pub user_id: String,
    pub grants: BTreeSet<ShareGrant>,
}

impl Share {
    /// A share at `preset`.
    pub fn new(user_id: impl Into<String>, preset: Preset) -> Self {
        Self { user_id: user_id.into(), grants: preset.grants() }
    }

    pub fn has(&self, grant: ShareGrant) -> bool {
        self.grants.contains(&grant)
    }

    /// `"chat"`, `"collaborator"`, `"full"`, or `"custom"` for grants no preset matches.
    pub fn preset_name(&self) -> &'static str {
        match Preset::of(&self.grants) {
            Some(Preset::Chat) => "chat",
            Some(Preset::Collaborator) => "collaborator",
            Some(Preset::Full) => "full",
            None => "custom",
        }
    }
}

/// Reads both the current form and a bare user id, which is how shares were stored before they
/// carried grants (read as Chat; tracked for removal in #82). An unknown grant is dropped rather
/// than failing the whole agent, and Chat is always kept.
impl<'de> Deserialize<'de> for Share {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Id(String),
            Full {
                user_id: String,
                #[serde(default)]
                grants: Vec<String>,
            },
        }
        Ok(match Stored::deserialize(deserializer)? {
            Stored::Id(user_id) => Share::new(user_id, Preset::Chat),
            Stored::Full { user_id, grants } => {
                let mut set: BTreeSet<ShareGrant> = grants
                    .iter()
                    .filter_map(|g| match g.parse() {
                        Ok(grant) => Some(grant),
                        Err(_) => {
                            tracing::warn!(user_id, grant = g, "ignoring an unknown share grant");
                            None
                        }
                    })
                    .collect();
                set.insert(ShareGrant::Chat);
                Share { user_id, grants: set }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_id_reads_as_a_chat_share() {
        let shares: Vec<Share> = serde_json::from_value(serde_json::json!(["u_bob"])).unwrap();
        assert_eq!(shares, vec![Share::new("u_bob", Preset::Chat)]);
        assert_eq!(shares[0].preset_name(), "chat");
    }

    #[test]
    fn the_current_form_round_trips() {
        let share = Share::new("u_carol", Preset::Collaborator);
        let json = serde_json::to_value(&share).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"user_id": "u_carol", "grants": ["chat", "memory:read", "artifacts:read", "tasks:read"]})
        );
        assert_eq!(serde_json::from_value::<Share>(json).unwrap(), share);
    }

    #[test]
    fn unknown_grants_are_dropped_and_chat_is_kept() {
        let share: Share =
            serde_json::from_value(serde_json::json!({"user_id": "u", "grants": ["memory:read", "history"]})).unwrap();
        assert_eq!(share.grants, [ShareGrant::Chat, ShareGrant::MemoryRead].into());
        assert_eq!(share.preset_name(), "custom");
    }

    #[test]
    fn presets_are_read_back_from_grants() {
        for p in [Preset::Chat, Preset::Collaborator, Preset::Full] {
            assert_eq!(Preset::of(&p.grants()), Some(p));
        }
        let writes = [ShareGrant::MemoryWrite, ShareGrant::ArtifactsManage, ShareGrant::TasksManage];
        for w in writes {
            assert!(!Preset::Collaborator.grants().contains(&w));
            assert!(Preset::Full.grants().contains(&w));
        }
    }
}
