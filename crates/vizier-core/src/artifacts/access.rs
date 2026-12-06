//! Who may see and change an agent's artifacts: the gallery, content and activity, and the
//! artifacts attached to messages and memories. Decided by [`crate::access`].

use crate::access::{AgentAction, Caller};
use crate::schema::AgentConfig;

/// May see the gallery, content, activity and artifacts attached to messages/memories.
pub fn can_view(caller: &Caller<'_>, agent: &AgentConfig) -> bool {
    caller.allows(agent, AgentAction::ReadArtifacts)
}

/// May promote and delete artifacts.
pub fn can_manage(caller: &Caller<'_>, agent: &AgentConfig) -> bool {
    caller.allows(agent, AgentAction::ManageArtifacts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Preset, Share};

    fn agent(owner: Option<&str>) -> AgentConfig {
        let mut config: AgentConfig = serde_json::from_value(serde_json::json!({
            "name": "a", "system_prompt": null, "description": null,
            "provider": "dummyplug", "model": "m", "thinking_depth": 1,
            "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
            "prompt_timeout": "1m", "heartbeat_interval": "1m"
        }))
        .unwrap();
        config.owner_id = owner.map(str::to_string);
        config
    }

    fn caller<'a>(user_id: &'a str, permissions: &'a [String]) -> Caller<'a> {
        Caller { user_id, is_system: false, permissions }
    }

    #[test]
    fn owners_manage_and_sharees_follow_their_grants() {
        let mut a = agent(Some("alice"));
        a.shared_to = vec![Share::new("bob", Preset::Collaborator), Share::new("carol", Preset::Chat)];
        assert!(can_manage(&caller("alice", &[]), &a));
        assert!(can_view(&caller("bob", &[]), &a) && !can_manage(&caller("bob", &[]), &a));
        assert!(!can_view(&caller("carol", &[]), &a));
        assert!(!can_view(&caller("zed", &[]), &a));
    }
}
