use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    access::perm,
    agents::tools::{ToolCategory, ToolContext, VizierTool},
    config::provider::ProviderId,
    dependencies::VizierDependencies,
    error::VizierError,
    metavizier::{
        acting,
        record::{Done, recorded},
    },
    schema::{
        ModelOverride,
        agent::{ImageGenToolSettings, ReadImageToolSettings, SttToolSettings, TtsToolSettings},
        agent_change::AgentChangeAction,
    },
    service::{
        ServiceError, Services,
        agents::{CreateAgentRequest, CreateAgentTools},
        catalogue,
    },
};

fn refused(e: ServiceError) -> VizierError {
    VizierError(e.message().to_string())
}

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
                let kinds: Vec<Value> = self
                    .deps
                    .integration_kinds
                    .all()
                    .iter()
                    .filter(|kind| kind.agents_may_install())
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

// --- metavizier_create_agent -----------------------------------------------------------------

/// Built-in abilities, each off unless turned on.
#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct AgentTools {
    /// Read web pages.
    #[serde(default)]
    pub fetch: Option<bool>,
    /// Make HTTP requests.
    #[serde(default)]
    pub http_client: Option<bool>,
    /// How long one tool call may run, such as `30s` or `30m` (default `30m`).
    #[serde(default)]
    pub timeout: Option<String>,
    /// Speak: turn text into voice messages.
    #[serde(default)]
    pub tts: Option<bool>,
    #[serde(default)]
    pub tts_settings: Option<TtsToolSettings>,
    /// Listen: turn voice messages into text.
    #[serde(default)]
    pub stt: Option<bool>,
    #[serde(default)]
    pub stt_settings: Option<SttToolSettings>,
    /// Look at images with a vision model.
    #[serde(default)]
    pub read_image: Option<bool>,
    #[serde(default)]
    pub read_image_settings: Option<ReadImageToolSettings>,
    /// Generate images.
    #[serde(default)]
    pub image_gen: Option<bool>,
    #[serde(default)]
    pub image_gen_settings: Option<ImageGenToolSettings>,
}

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
    /// Whether it reflects on its conversations on a schedule. Needs `dream_schedule`.
    #[serde(default)]
    pub dream_enabled: Option<bool>,
    /// When it dreams, as a cron expression.
    #[serde(default)]
    pub dream_schedule: Option<String>,
    /// The provider of a different model to dream with. Give `dream_model` too, or neither.
    #[serde(default)]
    pub dream_provider: Option<ProviderId>,
    /// A different model to dream with. Give `dream_provider` too, or neither.
    #[serde(default)]
    pub dream_model: Option<String>,
    #[serde(default)]
    pub tools: Option<AgentTools>,
}

/// Whether `id` can name an agent. It becomes part of a folder's path.
fn is_agent_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

impl CreateAgentArgs {
    /// What is wrong with the values themselves. Anything the engine would quietly replace with a
    /// default is refused here, so the agent reads back as it was asked for.
    fn problem(&self) -> Option<String> {
        let blank = |value: &str| value.trim().is_empty();
        let duration = |field: &str, value: Option<&String>| {
            let value = value?;
            duration_string::DurationString::from_string(value.clone())
                .is_err()
                .then(|| format!("{field} must be a length of time such as 30s, 10m or 1h, not '{value}'"))
        };
        let between = |field: &str, value: Option<f64>| {
            value
                .filter(|value| !(0.0..=1.0).contains(value))
                .map(|value| format!("{field} must be from 0 to 1, not {value}"))
        };
        let positive = |field: &str, value: Option<u64>| {
            (value == Some(0)).then(|| format!("{field} must be more than 0; leave it out for the default"))
        };
        if !is_agent_id(&self.agent_id) {
            return Some(format!(
                "'{}' can't be an agent id: use lowercase letters, digits, - and _, starting with a letter or digit",
                self.agent_id
            ));
        }
        if blank(&self.name) {
            return Some("give the agent a name".into());
        }
        if self.dream_enabled == Some(true) && self.dream_schedule.as_deref().is_none_or(blank) {
            return Some("dream_schedule is needed when dream_enabled is on".into());
        }
        if self.dream_provider.is_some() != self.dream_model.is_some() {
            return Some("give both dream_provider and dream_model, or neither".into());
        }
        positive("thinking_depth", self.thinking_depth.map(|depth| depth as u64))
            .or_else(|| positive("max_tokens", self.max_tokens))
            .or_else(|| positive("context_window", self.context_window))
            .or_else(|| between("checkpoint_threshold", self.checkpoint_threshold))
            .or_else(|| between("silent_read_initiative_chance", self.silent_read_initiative_chance.map(f64::from)))
            .or_else(|| duration("prompt_timeout", self.prompt_timeout.as_ref()))
            .or_else(|| duration("tools.timeout", self.tools.as_ref().and_then(|tools| tools.timeout.as_ref())))
    }

    fn into_request(self) -> CreateAgentRequest {
        let tools = self.tools.unwrap_or_default();
        CreateAgentRequest {
            agent_id: self.agent_id,
            name: self.name.trim().to_string(),
            description: self.description,
            provider: self.provider,
            model: self.model,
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
            dream_enabled: self.dream_enabled,
            dream_schedule: self.dream_schedule,
            dream_provider: self.dream_provider,
            dream_model: self.dream_model,
            avatar_url: None,
            profile: None,
            silent_read_initiative_chance: self.silent_read_initiative_chance,
            embedding: None,
            indexer: None,
        }
    }
}

/// Refuse a model that cannot be chosen, before anything is built with it.
async fn check_model(deps: &VizierDependencies, provider: &ProviderId, model: &str) -> Result<(), VizierError> {
    let choice = ModelOverride { provider: provider.to_string(), model: model.to_string() };
    catalogue::validate_chat_model_override(deps, &choice).await.map(|_| ()).map_err(|_| {
        VizierError(format!(
            "'{model}' from '{provider}' can't be chosen; see metavizier_list_options for the ones that can"
        ))
    })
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
        if let Some(problem) = args.problem() {
            return Err(VizierError(problem));
        }
        check_model(&self.deps, &args.provider, &args.model).await?;
        if let (Some(provider), Some(model)) = (&args.dream_provider, &args.dream_model) {
            check_model(&self.deps, provider, model).await?;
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
        assert_eq!(args(json!({})).problem(), None);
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
            (json!({ "dream_model": "m" }), "dream_provider"),
        ] {
            let problem = args(changes.clone()).problem().unwrap_or_else(|| panic!("{changes} was accepted"));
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
