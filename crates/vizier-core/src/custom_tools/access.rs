//! Who may change an agent's functions (its custom tools): the owner or an `agents:manage_all`
//! holder, each with the `agents:functions` feature limit. Seeing them needs only the agent.

use crate::access::{AgentAction, Caller};
use crate::schema::AgentConfig;

/// May `caller` edit, switch off, roll back or delete `agent`'s functions and rename their
/// categories?
pub fn can_manage(caller: Caller<'_>, agent: &AgentConfig) -> bool {
    caller.allows(agent, AgentAction::Functions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::perm;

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
    fn owning_needs_the_feature_limit_too() {
        let limit = vec![perm::FUNCTIONS.to_string()];
        assert!(can_manage(caller("alice", &limit), &agent(Some("alice"))));
        assert!(!can_manage(caller("alice", &[]), &agent(Some("alice"))));
        assert!(!can_manage(caller("alice", &limit), &agent(Some("bob"))));
    }
}
