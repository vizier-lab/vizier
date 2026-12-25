//! Shared helpers for `#[cfg(test)]` modules. Not compiled into the library.

use vizier_core::schema::AgentConfig;

/// A minimal, valid dummyplug agent config, so tests that need a stored agent can create one.
pub fn agent_config(id: &str) -> AgentConfig {
    AgentConfig {
        name: format!("Agent {id}"),
        owner_id: None,
        shared_to: vec![],
        system_prompt: None,
        description: None,
        provider: vizier_core::config::provider::ProviderId::DUMMYPLUG,
        model: "dummyplug".into(),
        thinking_depth: 1,
        checkpoint_threshold: 0.8,
        tools: Default::default(),
        silent_read_initiative_chance: 0.0,
        max_tokens: None,
        context_window: None,
        include_documents: None,
        prompt_timeout: Default::default(),
        documents: vec![],
        heartbeat_interval: Default::default(),
        core: None,
        reflection_enabled: None,
        dream_enabled: false,
        dream_schedule: None,
        effort: None,
        activities: Default::default(),
        avatar_url: None,
        profile: None,
        embedding: None,
        indexer: None,
        chunking: Default::default(),
        limits: Default::default(),
        auto_context: Default::default(),
        completion_retry: Default::default(),
    }
}
