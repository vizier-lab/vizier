use std::sync::Arc;

use anyhow::Result;
use tokio::time::Instant;

use crate::{
    catalogue::data::Capabilities,
    config::provider::ProviderId,
    dependencies::VizierDependencies,
    llm::{
        self, Effort, CompletionModel, CompletionRequest, CompletionResponse, ContextSource, RetryingModel,
        resolve::ModelOverrides,
        types::Message,
    },
    schema::{AgentActivity, AgentConfig, AgentId, ModelRef, RunChoice, SessionHistory, history_entries_for_model, metrics::TokenCounts, usage::UsageEvent},
    storage::{VizierStorage, usage::UsageStorage},
};

use usage::{TurnGuard, UsageScope};

pub mod registry;
pub mod usage;

pub use crate::llm::model::{PROMPT_TIMED_OUT, PROVIDER_UNAVAILABLE, RATE_LIMITED};

/// What an agent's model resolved to, for agent health and `vizier agent ps`.
#[derive(Debug, Clone)]
pub struct ModelInfo {
    pub provider: ProviderId,
    pub model: String,
    pub context_window: Option<u64>,
    pub max_output: Option<u64>,
    pub context_source: ContextSource,
    pub caps: Capabilities,
    pub cost: Option<crate::catalogue::data::Cost>,
    /// The effort requests ask for; `None` when the model is left at its own default.
    pub effort: Option<Effort>,
    /// Whether the model is sent the reasoning it wrote in earlier turns.
    pub reads_reasoning_back: bool,
}

/// An agent's completion model: `llm::resolve`, then `llm::build`, behind one cheap handle.
///
/// Every answered completion is recorded as a usage event for `agent_id` (`specs/018-usage-
/// accounting/` R1): this is the one place chat, dream, handover and vision calls all pass.
#[derive(Clone)]
pub struct VizierModel {
    inner: Arc<dyn CompletionModel>,
    info: Arc<ModelInfo>,
    choice: Arc<RunChoice>,
    agent_id: AgentId,
    storage: Arc<VizierStorage>,
}

impl VizierModel {
    pub fn context_window(&self) -> Option<u64> {
        self.info.context_window
    }

    pub fn info(&self) -> &ModelInfo {
        &self.info
    }

    /// The setting this model was built from, as chosen: `info().effort` is what the model was
    /// able to take of it.
    pub fn choice(&self) -> &RunChoice {
        &self.choice
    }

    /// How history names this model.
    pub fn model_ref(&self) -> ModelRef {
        ModelRef { provider: self.info.provider.to_string(), model: self.info.model.clone() }
    }

    /// The turns in `entries` as this model is sent them.
    pub fn replay(&self, entries: &[SessionHistory]) -> Vec<Message> {
        let writer = self.info.reads_reasoning_back.then(|| self.model_ref());
        history_entries_for_model(entries, writer.as_ref())
    }

    pub async fn complete(
        &self,
        req: CompletionRequest,
        scope: &UsageScope,
    ) -> Result<CompletionResponse> {
        self.complete_until(req, None, scope).await
    }

    /// A completion, retried on transient failures, that gives up at `deadline`: the turn's
    /// `prompt_timeout`, which otherwise only applies between completions (#41).
    ///
    /// An answered call is recorded off the call's path: a failed write is logged and never
    /// delays or fails the call. `RetryingModel` returns only the answered attempt, so a retried
    /// call is recorded once; a call that errors is not recorded at all.
    pub async fn complete_until(
        &self,
        req: CompletionRequest,
        deadline: Option<Instant>,
        scope: &UsageScope,
    ) -> Result<CompletionResponse> {
        let started = Instant::now();
        let response = self.inner.complete_until(req, deadline).await?;
        self.record(scope, &response, started.elapsed());
        Ok(response)
    }

    fn record(&self, scope: &UsageScope, response: &CompletionResponse, took: std::time::Duration) {
        let session = scope.session.as_ref();
        let event = UsageEvent {
            agent_id: self.agent_id.clone(),
            at: crate::time::now(),
            activity: scope.activity(),
            channel: session.map(|s| s.1.to_slug()),
            topic: session.and_then(|s| s.2.clone()),
            place: session.map_or_else(|| "system".to_string(), |s| s.usage_place()),
            turn_id: scope.turn.as_ref().map(|t| t.as_str().to_string()),
            round: scope.round,
            provider: self.info.provider.to_string(),
            model: self.info.model.clone(),
            served_model: response.model.clone(),
            tokens: TokenCounts {
                input: response.usage.input_tokens,
                cached: response.usage.cached_input_tokens,
                cache_write: response.usage.cache_creation_input_tokens,
                output: response.usage.output_tokens,
            },
            duration_ms: took.as_millis() as u64,
            legacy: false,
            kind: crate::schema::usage::UsageKind::Text,
            variant: None,
            units: Default::default(),
            measured: false,
            local: false,
            call_id: None,
        };
        crate::usage::record::spawn_record(self.storage.clone(), event);
    }

    /// A guard for one turn's rounds; see [`TurnGuard`].
    pub fn guard(&self) -> TurnGuard {
        TurnGuard::new(self.agent_id.clone(), self.storage.clone())
    }

    /// A model over a test's own `CompletionModel` (`specs/033-btw-side-chat` T011 runs
    /// `run_btw` against scripted ones). Not compiled into the binary.
    #[cfg(test)]
    pub(crate) fn chosen_as(mut self, choice: RunChoice) -> Self {
        self.choice = Arc::new(choice);
        self
    }

    #[cfg(test)]
    pub(crate) fn scripted(
        agent_id: AgentId,
        storage: Arc<crate::storage::VizierStorage>,
        inner: Arc<dyn CompletionModel>,
        model: impl Into<String>,
    ) -> Self {
        use crate::llm::resolve::ContextSource;
        let info = ModelInfo {
            provider: ProviderId::DUMMYPLUG,
            model: model.into(),
            context_window: None,
            max_output: None,
            context_source: ContextSource::Unknown,
            caps: Capabilities::default(),
            cost: None,
            effort: None,
            reads_reasoning_back: false,
        };
        let choice = RunChoice {
            provider: info.provider.clone(),
            model: info.model.clone(),
            effort: None,
        };
        Self {
            inner,
            info: Arc::new(info),
            choice: Arc::new(choice),
            agent_id,
            storage,
        }
    }

    /// The agent's chat model.
    pub async fn new(
        agent_id: AgentId,
        deps: VizierDependencies,
        agent_config: &AgentConfig,
    ) -> Result<Self> {
        let choice = agent_config.choice_for(AgentActivity::Chat);
        Self::for_choice(&agent_id, &deps, agent_config, choice).await
    }

    pub async fn for_choice(
        agent_id: &AgentId,
        deps: &VizierDependencies,
        agent_config: &AgentConfig,
        choice: RunChoice,
    ) -> Result<Self> {
        let retry = agent_config.completion_retry.clone();

        // The agent's own size limits were set for its chat model.
        let sized = agent_config.is_chat_model(&choice.provider, &choice.model);
        let overrides = ModelOverrides {
            context_window: agent_config.context_window.filter(|_| sized),
            max_tokens: agent_config.max_tokens.filter(|_| sized),
            effort: choice.effort,
        };
        let mut resolved =
            llm::resolve::resolve(deps, &choice.provider, &choice.model, &overrides).await?;
        llm::resolve::fill_from_provider(&mut resolved, &deps.http, overrides.effort).await;
        if resolved.context_window.is_none()
            && let Some(window) = registry::detect_context_window(&choice.model)
        {
            resolved.context_window = Some(window);
            resolved.context_source = ContextSource::Name;
        }

        let info = ModelInfo {
            provider: resolved.provider.clone(),
            model: resolved.model.clone(),
            context_window: resolved.context_window,
            max_output: resolved.max_tokens.or(resolved.max_output),
            context_source: resolved.context_source,
            caps: resolved.caps.clone(),
            cost: resolved.cost.clone(),
            effort: resolved.reasoning.level,
            reads_reasoning_back: resolved.reads_reasoning_back(),
        };
        tracing::debug!(
            provider = %info.provider,
            model = %info.model,
            dialect = ?resolved.dialect,
            context_window = ?info.context_window,
            context_source = ?info.context_source,
            "model resolved"
        );
        Ok(Self {
            inner: llm::build(resolved, deps.http.clone(), retry),
            info: Arc::new(info),
            choice: Arc::new(choice),
            agent_id: agent_id.clone(),
            storage: deps.storage.clone(),
        })
    }
}
