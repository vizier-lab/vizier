//! Who may do what with triggers. A monitor runs code with the agent's secrets, so sharees reach
//! triggers only through the task grants, which only the Full preset gives for writing.

use crate::access::{AgentAction, Caller};
use crate::schema::AgentConfig;

/// May read the agent's triggers, events, runs and their conversations.
pub fn can_view(caller: Caller<'_>, agent: &AgentConfig) -> bool {
    caller.allows(agent, AgentAction::ReadTasks)
}

/// May create, change, test, approve a monitor, deactivate and delete the agent's triggers.
pub fn can_manage(caller: Caller<'_>, agent: &AgentConfig) -> bool {
    caller.allows(agent, AgentAction::ManageTasks)
}

/// May create, activate or approve a webhook, or replace its secret.
pub fn can_publish_webhooks(caller: Caller<'_>, agent: &AgentConfig) -> bool {
    caller.allows(agent, AgentAction::OpenPublicWebhook)
}

/// May pick the model a trigger's triage uses.
pub fn can_choose_model(caller: Caller<'_>, agent: &AgentConfig) -> bool {
    caller.allows(agent, AgentAction::OverrideModel)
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
    fn owners_manage_sharees_follow_grants_and_webhooks_need_the_limit() {
        let mut a = agent(Some("alice"));
        a.shared_to = vec![Share::new("bob", Preset::Collaborator), Share::new("carol", Preset::Full)];
        assert!(can_manage(caller("alice", &[]), &a));
        assert!(!can_publish_webhooks(caller("alice", &[]), &a));
        let hooks = vec![perm::PUBLIC_WEBHOOKS.to_string()];
        assert!(can_publish_webhooks(caller("alice", &hooks), &a));
        assert!(can_view(caller("bob", &[]), &a) && !can_manage(caller("bob", &[]), &a));
        assert!(can_manage(caller("carol", &[]), &a));
        assert!(!can_view(caller("zed", &[]), &a));
    }
}
