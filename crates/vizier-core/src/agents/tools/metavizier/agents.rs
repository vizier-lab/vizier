use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::refused;
use crate::{
    access::{AgentAction, Caller, access_of, allows, can_view_agent, may, perm},
    agents::tools::{ToolCategory, ToolContext, VizierTool},
    config::provider::ProviderId,
    dependencies::VizierDependencies,
    error::VizierError,
    metavizier::{
        acting,
        record::{Done, recorded},
        target,
    },
    llm::Effort,
    schema::{
        agent::{ActivitiesPatch, Activities, AgentActivity},
        agent_change::AgentChangeAction,
    },
    service::{
        Services,
        agent_patch::{
            AgentPatch, AgentToolsPatch, chat_model, dreams, duration, fraction, patch, positive,
            whole_models,
        },
        agents::{CreateAgentRequest, CreateAgentTools},
        catalogue,
    },
    storage::{agent::AgentStorage, user::UserStorage},
};

// --- metavizier_list_options -----------------------------------------------------------------

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Providers,
    Models,
    Integrations,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ListOptionsArgs {
    /// `providers`: the connected model providers. `models`: one provider's chat models.
    /// `integrations`: the kinds an agent can be given, with the settings each takes.
    pub what: What,
    /// The provider's id, needed for `models`.
    #[serde(default)]
    pub provider: Option<String>,
}

pub struct ListOptions {
    deps: VizierDependencies,
}

impl ListOptions {
    pub fn new(deps: VizierDependencies) -> Self {
        Self { deps }
    }
}

#[async_trait::async_trait]
impl VizierTool for ListOptions {
    type Input = ListOptionsArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_list_options".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn description(&self) -> String {
        "List what another agent can be set up with: the connected model providers, one provider's models, or the kinds of integration. Use the ids it returns; never guess a model's name.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        match args.what {
            What::Providers => {
                let providers: Vec<Value> = catalogue::list_providers(&self.deps, None, Some("chat"), None)
                    .await
                    .into_iter()
                    .filter(|provider| provider.can_chat())
                    .map(|provider| json!({ "id": provider.id, "name": provider.name }))
                    .collect();
                Ok(json!({ "providers": providers }))
            }
            What::Models => {
                let provider = args
                    .provider
                    .ok_or_else(|| VizierError("say which `provider` to list the models of".into()))?;
                let models: Vec<Value> = catalogue::list_models(&self.deps, &provider, false, None)
                    .await
                    .map_err(refused)?
                    .into_iter()
                    .map(|model| json!({ "id": model.id, "name": model.name, "default": model.default }))
                    .collect();
                Ok(json!({ "provider": provider, "models": models }))
            }
            What::Integrations => {
                let off = crate::integrations::effective::kinds_off(&self.deps.storage)
                    .await
                    .map_err(|e| VizierError(format!("cannot read which kinds are on: {e}")))?;
                let kinds: Vec<Value> = self
                    .deps
                    .integration_kinds
                    .all()
                    .iter()
                    .filter(|kind| kind.agents_may_install() && !off.contains(kind.id()))
                    .map(|kind| {
                        let listing = kind.listing();
                        json!({
                            "kind": kind.id(),
                            "family": kind.family(),
                            "name": listing.name,
                            "description": listing.description,
                            "fields": listing.fields,
                            "can_add": acting.holds(perm::INTEGRATIONS)
                                && kind.required_permission().is_none_or(|p| acting.holds(p)),
                        })
                    })
                    .collect();
                Ok(json!({ "integrations": kinds }))
            }
        }
    }
}

// --- metavizier_list_agents ------------------------------------------------------------------

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ListAgentsArgs {
    /// Only agents whose id, name or description contains this.
    #[serde(default)]
    pub query: Option<String>,
}

pub struct ListAgents {
    deps: VizierDependencies,
}

impl ListAgents {
    pub fn new(deps: VizierDependencies) -> Self {
        Self { deps }
    }
}

#[async_trait::async_trait]
impl VizierTool for ListAgents {
    type Input = ListAgentsArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_list_agents".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn description(&self) -> String {
        "List the agents the person asking can use, and what they may do with each. `is_self` is you, which you cannot manage.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        let failed = |e: anyhow::Error| VizierError(format!("could not list the agents: {e}"));
        let query = args.query.map(|query| query.trim().to_lowercase()).filter(|query| !query.is_empty());
        let mut agents = self.deps.storage.list_agents().await.map_err(failed)?;
        agents.retain(|(id, config)| {
            let says = |text: &str| query.as_deref().is_none_or(|query| text.to_lowercase().contains(query));
            can_view_agent(&acting.who, config)
                && (says(id) || says(&config.name) || config.description.as_deref().is_some_and(says))
        });
        agents.sort_by(|a, b| a.0.cmp(&b.0));

        let owners: std::collections::HashMap<String, String> = self
            .deps
            .storage
            .list_users()
            .await
            .map_err(failed)?
            .into_iter()
            .map(|user| (user.user_id, user.username))
            .collect();
        let agents: Vec<Value> = agents
            .into_iter()
            .map(|(id, config)| {
                let is_self = id == acting.agent_id;
                let can = |action| !is_self && allows(&acting.who, &config, action);
                json!({
                    "agent_id": id,
                    "name": config.name,
                    "description": config.description,
                    "owner": config.owner_id.as_ref().and_then(|owner| owners.get(owner)),
                    "can_edit": can(AgentAction::EditConfig),
                    "can_delete": can(AgentAction::Delete),
                    "can_manage_integrations": can(AgentAction::Integrations),
                    "is_self": is_self,
                })
            })
            .collect();
        Ok(json!({ "agents": agents }))
    }
}

// --- metavizier_get_agent --------------------------------------------------------------------

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct GetAgentArgs {
    /// The agent's id.
    pub agent_id: String,
}

pub struct GetAgent {
    deps: VizierDependencies,
}

impl GetAgent {
    pub fn new(deps: VizierDependencies) -> Self {
        Self { deps }
    }
}

#[async_trait::async_trait]
impl VizierTool for GetAgent {
    type Input = GetAgentArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_get_agent".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn description(&self) -> String {
        "Read another agent's settings, named as metavizier_update_agent takes them. Its integrations are listed by metavizier_list_integrations.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        let config = target(&self.deps, &acting, &args.agent_id).await?;
        may(&acting.who, &config, AgentAction::ViewConfig).map_err(refused)?;
        Ok(json!({
            "agent_id": args.agent_id,
            "settings": AgentPatch::of(&config),
            "access": access_of(Caller::from(&acting.who), &config),
        }))
    }
}

// --- metavizier_update_agent -----------------------------------------------------------------

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct UpdateAgentArgs {
    /// The agent's id.
    pub agent_id: String,
    pub changes: AgentPatch,
}

pub struct UpdateAgent {
    deps: VizierDependencies,
}

impl UpdateAgent {
    pub fn new(deps: VizierDependencies) -> Self {
        Self { deps }
    }
}

#[async_trait::async_trait]
impl VizierTool for UpdateAgent {
    type Input = UpdateAgentArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_update_agent".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn description(&self) -> String {
        "Change some of another agent's settings. Only what you give changes. The agent restarts with them; if nothing differs, nothing happens.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        target(&self.deps, &acting, &args.agent_id).await?;
        let (services, who) = (Services::new(self.deps.clone()), acting.who.clone());
        let agent_id = args.agent_id.clone();
        let (patched, unrecorded) = recorded(&self.deps, &acting, async move {
            let patched = patch(&services, &who, &agent_id, args.changes).await?;
            // Nothing that differed is not a change to tell anyone about.
            let done = (!patched.changed.is_empty()).then(|| Done {
                agent_id,
                agent_name: patched.config.name.clone(),
                owner_id: patched.config.owner_id.clone(),
                action: AgentChangeAction::Edited,
                target: None,
                fields: patched.changed.clone(),
            });
            Ok((patched, done))
        })
        .await?;

        let note = if patched.changed.is_empty() {
            "nothing differed, so nothing was changed"
        } else {
            "the agent restarted with the new settings; anything it was doing carries on"
        };
        let warnings: Vec<String> = patched.warnings.into_iter().chain(unrecorded).collect();
        Ok(json!({ "agent_id": args.agent_id, "changed": patched.changed, "warnings": warnings, "note": note }))
    }
}

// --- metavizier_create_agent -----------------------------------------------------------------

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct CreateAgentArgs {
    /// Its id, which can never be changed: lowercase letters, digits, `-` and `_`.
    pub agent_id: String,
    /// The name people see.
    pub name: String,
    /// A provider's id, from metavizier_list_options.
    pub provider: ProviderId,
    /// One of that provider's model ids, from metavizier_list_options.
    pub model: String,
    /// What the agent is for, in a sentence.
    #[serde(default)]
    pub description: Option<String>,
    /// Its standing instructions.
    #[serde(default)]
    pub system_prompt: Option<String>,
    /// How hard the chat model thinks; leave out for the model's own default.
    #[serde(default)]
    pub effort: Option<Effort>,
    /// A different model or effort for learning, scheduled tasks or triggers. What is left out
    /// follows chat.
    #[serde(default)]
    pub activities: Option<ActivitiesPatch>,
    /// How many steps it may take in one turn (default 100).
    #[serde(default)]
    pub thinking_depth: Option<usize>,
    /// How full its context may get before it is summarised, 0 to 1 (default 0.8).
    #[serde(default)]
    pub checkpoint_threshold: Option<f64>,
    /// The most tokens it may write in one answer; leave out for the model's own limit.
    #[serde(default)]
    pub max_tokens: Option<u64>,
    /// The context window in tokens; leave out for the model's own.
    #[serde(default)]
    pub context_window: Option<u64>,
    /// How long one turn may run, such as `10m` (default `60m`).
    #[serde(default)]
    pub prompt_timeout: Option<String>,
    /// How likely it is to answer unasked in a group chat, 0 to 1 (default 0).
    #[serde(default)]
    pub silent_read_initiative_chance: Option<f32>,
    /// Whether it learns from each chat once the chat is quiet (default true).
    #[serde(default)]
    pub reflection_enabled: Option<bool>,
    /// Whether it tidies its memory on a schedule. Needs `dream_schedule`.
    #[serde(default)]
    pub dream_enabled: Option<bool>,
    /// When it dreams, as a cron expression.
    #[serde(default)]
    pub dream_schedule: Option<String>,
    /// The old name of `activities.learning.provider`; ignored when that is given.
    #[serde(default)]
    pub dream_provider: Option<ProviderId>,
    /// The old name of `activities.learning.model`; ignored when that is given.
    #[serde(default)]
    pub dream_model: Option<String>,
    #[serde(default)]
    pub tools: Option<AgentToolsPatch>,
}

/// Whether `id` can name an agent. It becomes part of a folder's path.
fn is_agent_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

impl CreateAgentArgs {
    /// Check the values themselves. Anything the engine would quietly replace with a default is
    /// refused here, so the agent reads back as it was asked for.
    fn check(&self) -> Result<(), String> {
        if !is_agent_id(&self.agent_id) {
            return Err(format!(
                "'{}' can't be an agent id: use lowercase letters, digits, - and _, starting with a letter or digit",
                self.agent_id
            ));
        }
        if self.name.trim().is_empty() {
            return Err("give the agent a name".into());
        }
        for (field, value) in [
            ("thinking_depth", self.thinking_depth.map(|depth| depth as u64)),
            ("max_tokens", self.max_tokens),
            ("context_window", self.context_window),
        ] {
            value.map_or(Ok(()), |value| positive(field, value))?;
        }
        for (field, value) in [
            ("checkpoint_threshold", self.checkpoint_threshold),
            ("silent_read_initiative_chance", self.silent_read_initiative_chance.map(f64::from)),
        ] {
            value.map_or(Ok(()), |value| fraction(field, value))?;
        }
        for (field, value) in [
            ("prompt_timeout", self.prompt_timeout.as_ref()),
            ("tools.timeout", self.tools.as_ref().and_then(|tools| tools.timeout.as_ref())),
        ] {
            value.map_or(Ok(()), |value| duration(field, value).map(|_| ()))?;
        }
        dreams(
            self.dream_enabled == Some(true),
            self.dream_schedule.as_deref(),
        )?;
        whole_models(&self.activities())
    }

    fn activities(&self) -> Activities {
        let mut out = Activities::default();
        self.activities.clone().unwrap_or_default().apply(
            self.dream_provider.clone().map(Some),
            self.dream_model.clone().map(Some),
            &mut out,
        );
        out
    }

    fn into_request(self) -> CreateAgentRequest {
        let activities = self.activities();
        let tools = self.tools.unwrap_or_default();
        CreateAgentRequest {
            agent_id: self.agent_id,
            name: self.name.trim().to_string(),
            description: self.description,
            provider: self.provider,
            model: self.model,
            effort: self.effort.map(Some),
            activities: Some(ActivitiesPatch::of(&activities)),
            system_prompt: self.system_prompt,
            thinking_depth: self.thinking_depth,
            checkpoint_threshold: self.checkpoint_threshold,
            max_tokens: self.max_tokens,
            context_window: self.context_window,
            tools: Some(CreateAgentTools {
                // Shell is an addon; live voice is switched on from the agent's own page.
                shell: None,
                live_voice: None,
                fetch: tools.fetch,
                http_client: tools.http_client,
                timeout: tools.timeout,
                tts: tools.tts,
                tts_settings: tools.tts_settings,
                stt: tools.stt,
                stt_settings: tools.stt_settings,
                read_image: tools.read_image,
                read_image_settings: tools.read_image_settings,
                image_gen: tools.image_gen,
                image_gen_settings: tools.image_gen_settings,
            }),
            prompt_timeout: self.prompt_timeout,
            reflection_enabled: self.reflection_enabled,
            dream_enabled: self.dream_enabled,
            dream_schedule: self.dream_schedule,
            dream_provider: None,
            dream_model: None,
            avatar_url: None,
            profile: None,
            silent_read_initiative_chance: self.silent_read_initiative_chance,
            embedding: None,
            indexer: None,
        }
    }
}

pub struct CreateAgent {
    deps: VizierDependencies,
}

impl CreateAgent {
    pub fn new(deps: VizierDependencies) -> Self {
        Self { deps }
    }
}

#[async_trait::async_trait]
impl VizierTool for CreateAgent {
    type Input = CreateAgentArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_create_agent".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn description(&self) -> String {
        "Create a new agent, owned by the person asking. Only what you give is set; everything else takes its usual default. It starts without integrations.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        // The service refuses this too, without naming what is missing.
        acting.needs(perm::CREATE)?;
        args.check().map_err(VizierError)?;
        chat_model(&self.deps, &args.provider, &args.model).await.map_err(refused)?;
        let activities = args.activities();
        for activity in AgentActivity::ALL {
            if let Some((provider, model)) = activities.get(activity).and_then(|setting| setting.model()) {
                chat_model(&self.deps, provider, model).await.map_err(refused)?;
            }
        }

        let (services, who) = (Services::new(self.deps.clone()), acting.who.clone());
        let request = args.into_request();
        let (saved, unrecorded) = recorded(&self.deps, &acting, async move {
            let done = Done {
                agent_id: request.agent_id.clone(),
                agent_name: request.name.clone(),
                owner_id: Some(who.user_id.clone()),
                action: AgentChangeAction::Created,
                target: None,
                fields: vec![],
            };
            let saved = crate::service::agents::create(&services, &who, request).await?;
            Ok((saved, done))
        })
        .await?;

        let warnings: Vec<String> =
            saved.warnings.into_iter().map(|warning| warning.message).chain(unrecorded).collect();
        Ok(json!({ "agent_id": saved.summary.agent_id, "warnings": warnings }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(changes: Value) -> CreateAgentArgs {
        let mut all = json!({ "agent_id": "helper", "name": "Helper", "provider": "dummyplug", "model": "m" });
        all.as_object_mut().unwrap().extend(changes.as_object().unwrap().clone());
        serde_json::from_value(all).unwrap()
    }

    #[test]
    fn values_the_engine_would_replace_or_choke_on_are_refused_by_name() {
        assert_eq!(args(json!({})).check(), Ok(()));
        for (changes, named) in [
            (json!({ "agent_id": "../up" }), "agent id"),
            (json!({ "agent_id": "Helper" }), "agent id"),
            (json!({ "agent_id": "" }), "agent id"),
            (json!({ "name": "  " }), "name"),
            (json!({ "thinking_depth": 0 }), "thinking_depth"),
            (json!({ "max_tokens": 0 }), "max_tokens"),
            (json!({ "context_window": 0 }), "context_window"),
            (json!({ "checkpoint_threshold": 1.5 }), "checkpoint_threshold"),
            (json!({ "silent_read_initiative_chance": -0.1 }), "silent_read_initiative_chance"),
            (json!({ "prompt_timeout": "soon" }), "prompt_timeout"),
            (json!({ "tools": { "timeout": "soon" } }), "tools.timeout"),
            (json!({ "dream_enabled": true }), "dream_schedule"),
            (json!({ "dream_schedule": "at night" }), "dream_schedule"),
            (json!({ "dream_model": "m" }), "learning"),
            (json!({ "activities": { "scheduled": { "provider": "openai" } } }), "scheduled tasks"),
        ] {
            let problem = args(changes.clone()).check().expect_err("refused");
            assert!(problem.contains(named), "{changes}: {problem}");
        }
    }

    #[test]
    fn what_was_asked_for_is_what_is_created() {
        let config = args(json!({
            "name": " Helper ", "description": "helps", "thinking_depth": 7, "prompt_timeout": "10m",
            "tools": { "fetch": true, "timeout": "30s" }
        }))
        .into_request()
        .into_config();
        assert_eq!((config.name.as_str(), config.thinking_depth), ("Helper", 7));
        assert_eq!(config.description.as_deref(), Some("helps"));
        assert_eq!(config.prompt_timeout.to_string(), "10m");
        assert_eq!(config.tools.timeout.to_string(), "30s");
        assert!(config.tools.fetch.enabled && !config.tools.http_client.enabled);
        assert!(config.tools.shell.is_none() && !config.tools.live_voice.enabled);
    }
}
