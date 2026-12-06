//! Who may manage an agent's secrets: the owner or an `agents:manage_all` holder, each with the
//! `agents:secrets` feature limit. There is no read-only secret access: seeing a name is managing
//! it, and secrets are never shared.

use crate::access::{AgentAction, Caller};
use crate::schema::AgentConfig;

/// May `caller` see and change `agent`'s secrets?
pub fn can_manage(caller: Caller<'_>, agent: &AgentConfig) -> bool {
    caller.allows(agent, AgentAction::Secrets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::perm;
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
    fn only_owners_and_admins_with_the_limit() {
        let limit = vec![perm::SECRETS.to_string()];
        let mut a = agent(Some("alice"));
        a.shared_to = vec![Share::new("bob", Preset::Full)];
        assert!(can_manage(caller("alice", &limit), &a));
        assert!(!can_manage(caller("alice", &[]), &a));
        assert!(!can_manage(caller("bob", &limit), &a));
        let admin = vec![perm::SECRETS.to_string(), perm::MANAGE_ALL.to_string()];
        assert!(can_manage(caller("admin", &admin), &agent(None)));
    }
}
