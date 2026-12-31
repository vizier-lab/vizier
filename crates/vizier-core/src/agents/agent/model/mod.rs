use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::Result;
use parking_lot::Mutex;
use tokio::time::Instant;

use crate::{
    catalogue::data::Capabilities,
    collections::{
        pauses::ModelPauses,
        reader::{self, Reading},
        route::{self, RuleChoice, RuleContext},
        semantic::{self, TopicEmbeddingCache},
    },
    config::provider::ProviderId,
    dependencies::VizierDependencies,
    embedding::VizierEmbedder,
    llm::{
        self, Effort, CompletionModel, CompletionRequest, CompletionResponse, ContextSource,
        LlmError,
        failure::{Cause, Failure},
        resolve::ModelOverrides,
        types::{AssistantPart, Message, Part, Usage},
    },
    schema::{
        AgentActivity, AgentConfig, AgentId, AlsoUsed, CollectionKind, ModelRef, RealModel,
        RouteInfo, RouteReason, Rule, RuleWhen, RunChoice, SessionHistory, VizierSession,
        history_entries_for_model, metrics::TokenCounts, usage::UsageEvent,
    },
    storage::{VizierStorage, collection::CollectionStorage, usage::UsageStorage},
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

#[derive(Clone)]
struct Candidate {
    inner: Arc<dyn CompletionModel>,
    info: ModelInfo,
}

/// Built real models an agent keeps between pieces of work, by (provider, model, effort, sized).
/// A new agent instance starts empty, so a restart drops it.
type BuiltModels = HashMap<(ProviderId, String, Option<Effort>, bool), Candidate>;

#[derive(Clone, Default)]
pub struct ModelCache {
    built: Arc<Mutex<BuiltModels>>,
    topic_embeddings: TopicEmbeddingCache,
}

#[derive(Clone)]
struct CollectionRef {
    collection: ProviderId,
    model: String,
    /// The usual real model.
    usual: RealModel,
    /// The usual model and its fallbacks, as candidate order positions.
    step_order: Vec<usize>,
    rules: Vec<Rule>,
    reader: Option<RealModel>,
}

/// What a message tells the route: its text, a few messages before it, whether it has an image,
/// the chat's estimated tokens, the last reply's route and the session the reader's usage counts
/// under.
pub struct RouteInput {
    pub message: Option<String>,
    pub earlier: Vec<String>,
    pub has_images: bool,
    pub chat_tokens: u64,
    pub last: Option<RouteInfo>,
    pub session: Option<VizierSession>,
    pub embedder: Option<Arc<VizierEmbedder>>,
}

/// Who the work is for: the agent's owner, or the person who chose a model for one turn.
#[derive(Debug, Clone, Copy)]
pub enum ForWhom<'a> {
    Owner,
    Person(&'a str),
}

/// An agent's completion model: `llm::resolve`, then `llm::build`, behind one cheap handle.
///
/// Every answered completion is recorded as a usage event for `agent_id` (`specs/018-usage-
/// accounting/` R1): this is the one place chat, dream, handover and vision calls all pass.
#[derive(Clone)]
pub struct VizierModel {
    candidates: Arc<Vec<Candidate>>,
    order: Arc<Mutex<Vec<usize>>>,
    in_order: Arc<AtomicUsize>,
    choice: Arc<RunChoice>,
    agent_id: AgentId,
    storage: Arc<VizierStorage>,
    pauses: ModelPauses,
    collection: Option<CollectionRef>,
    chosen: Arc<Mutex<Option<RealModel>>>,
    chosen_reason: Arc<Mutex<Option<RouteReason>>>,
    fallback: Arc<Mutex<Option<RouteReason>>>,
    build_skipped: Vec<(RealModel, Cause)>,
    usage_by_model: Arc<Mutex<HashMap<(ProviderId, String), TokenCounts>>>,
    last_context_size: Arc<Mutex<Option<u64>>>,
    checkpoint_threshold: f64,
    topic_embeddings: TopicEmbeddingCache,
}

impl VizierModel {
    fn candidate_for(&self, real: &RealModel) -> Option<usize> {
        self.candidates
            .iter()
            .position(|c| c.info.provider == real.provider && c.info.model == real.model)
    }

    fn current_order_pos(&self) -> usize {
        let order_len = self.order.lock().len();
        self.in_order
            .load(Ordering::SeqCst)
            .min(order_len.saturating_sub(1))
    }

    fn current_index(&self) -> usize {
        let position = self.current_order_pos();
        *self
            .order
            .lock()
            .get(position)
            .unwrap_or(&0)
    }

    fn current(&self) -> &Candidate {
        &self.candidates[self.current_index()]
    }

    /// The position in the turn's candidate order. A move changes it.
    pub fn candidate_index(&self) -> usize {
        self.current_order_pos()
    }

    /// Whether the model in use changed since `mark` was taken.
    pub fn moved_since(&self, mark: usize) -> bool {
        self.current_order_pos() != mark
    }

    /// The estimate of the last reply's context size, for deciding whether a candidate fits.
    pub fn set_last_context_size(&self, tokens: Option<u64>) {
        *self.last_context_size.lock() = tokens;
    }

    pub fn context_window(&self) -> Option<u64> {
        self.current().info.context_window
    }

    /// The context window to measure a checkpoint against: the largest window among the usual
    /// model and the long-chat rules' models at the end of a reply, and the model in use in the
    /// middle of one.
    pub fn checkpoint_window(&self, end_of_reply: bool) -> Option<u64> {
        if !end_of_reply {
            return self.context_window();
        }
        let Some(collection) = &self.collection else {
            return self.context_window();
        };
        let mut windows: Vec<u64> = Vec::new();
        let mut consider = |real: &RealModel| {
            if let Some(index) = self.candidate_for(real)
                && let Some(window) = self.candidates[index].info.context_window
            {
                windows.push(window);
            }
        };
        consider(&collection.usual);
        for rule in &collection.rules {
            if rule.when == RuleWhen::LongChat {
                consider(&rule.r#use);
            }
        }
        windows.into_iter().max().or_else(|| self.context_window())
    }

    pub fn info(&self) -> &ModelInfo {
        &self.current().info
    }

    /// The setting this model was built from, as chosen: `info().effort` is what the model was
    /// able to take of it.
    pub fn choice(&self) -> &RunChoice {
        &self.choice
    }

    /// How history names this model.
    pub fn model_ref(&self) -> ModelRef {
        ModelRef {
            provider: self.info().provider.to_string(),
            model: self.info().model.clone(),
        }
    }

    /// The turns in `entries` as this model is sent them.
    pub fn replay(&self, entries: &[SessionHistory]) -> Vec<Message> {
        let writer = self.info().reads_reasoning_back.then(|| self.model_ref());
        history_entries_for_model(entries, writer.as_ref())
    }

    /// How a reply through a collection chose its real model, or `None` for a direct choice.
    pub fn route_info(&self) -> Option<RouteInfo> {
        let collection = self.collection.as_ref()?;
        let reason = self
            .fallback
            .lock()
            .clone()
            .or_else(|| self.chosen_reason.lock().clone());
        Some(RouteInfo {
            collection: collection.collection.clone(),
            model: collection.model.clone(),
            chosen: self
                .chosen
                .lock()
                .clone()
                .unwrap_or_else(|| collection.usual.clone()),
            reason,
        })
    }

    /// The answering model's own token totals for this piece of work.
    pub fn current_totals(&self) -> TokenCounts {
        let info = self.info();
        self.usage_by_model
            .lock()
            .get(&(info.provider.clone(), info.model.clone()))
            .cloned()
            .unwrap_or_default()
    }

    /// Every real model other than the one in use that did work, with its tokens.
    pub fn also_used(&self) -> Vec<AlsoUsed> {
        let current = self.info();
        self.usage_by_model
            .lock()
            .iter()
            .filter(|((p, m), _)| !(*p == current.provider && *m == current.model))
            .map(|((provider, model), tokens)| AlsoUsed {
                provider: provider.clone(),
                model: model.clone(),
                input_tokens: tokens.input,
                cached_input_tokens: tokens.cached,
                cache_creation_input_tokens: tokens.cache_write,
                output_tokens: tokens.output,
            })
            .collect()
    }

    /// Record tokens another call made for this reply used (the routing reader).
    pub fn record_route_usage(&self, provider: &ProviderId, model: &str, usage: &Usage) {
        let mut map = self.usage_by_model.lock();
        let entry = map
            .entry((provider.clone(), model.to_string()))
            .or_default();
        entry.input += usage.input_tokens;
        entry.cached += usage.cached_input_tokens;
        entry.cache_write += usage.cache_creation_input_tokens;
        entry.output += usage.output_tokens;
    }

    /// Move to the next candidate that can read images, when the one in use cannot and a
    /// mid-turn message brings one. `None` keeps the current model.
    pub fn move_for_images(&self) -> bool {
        let current_pos = self.current_order_pos();
        let order = self.order.lock().clone();
        let current_index = order.get(current_pos).copied().unwrap_or(0);
        let candidate = &self.candidates[current_index];
        if candidate.info.caps.image_input() != Some(false) {
            return false;
        }
        for (pos, index) in order.iter().enumerate().skip(current_pos + 1) {
            if self.candidates[*index].info.caps.image_input() != Some(false) {
                let from = RealModel::new(
                    candidate.info.provider.clone(),
                    candidate.info.model.clone(),
                );
                self.in_order.store(pos, Ordering::SeqCst);
                *self.fallback.lock() = Some(RouteReason::Fallback {
                    from,
                    cause: Cause::NoImages,
                });
                return true;
            }
        }
        false
    }

    /// Walk the collection model's rules for this message and set the candidate order.
    pub async fn choose_with_route(
        &self,
        deps: &VizierDependencies,
        agent_config: &AgentConfig,
        input: RouteInput,
    ) -> Result<()> {
        let Some(collection) = self.collection.as_ref() else {
            return Ok(());
        };
        let reset_usual = || {
            *self.order.lock() = collection.step_order.clone();
            self.in_order.store(0, Ordering::SeqCst);
            *self.chosen.lock() = Some(collection.usual.clone());
            *self.chosen_reason.lock() = None;
            *self.fallback.lock() = None;
        };
        let Some(message) = input.message.as_ref() else {
            reset_usual();
            return Ok(());
        };
        if collection.rules.is_empty() {
            reset_usual();
            return Ok(());
        }
        let usual_info = self.candidate_for(&collection.usual).map(|i| &self.candidates[i].info);
        let usual_window = usual_info.and_then(|info| info.context_window);
        let last = input
            .last
            .as_ref()
            .filter(|last| last.collection == collection.collection);
        let has_images = input.has_images;
        let chat_tokens = input.chat_tokens;
        let has_last = last.is_some();
        let choice = route::choose_rule(
            RuleContext {
                rules: &collection.rules,
                has_images,
                has_references: false,
                chat_tokens,
                usual_window,
                checkpoint_threshold: self.checkpoint_threshold,
                last,
            },
            |real| self.able_for_rule(real, has_images, chat_tokens),
            |real| self.pauses.is_paused(&real.provider, &real.model),
            |real| self.candidate_for(real).is_some(),
            |topics| {
                let session = input.session.clone();
                let embedder = input.embedder.clone();
                async move {
                    self.ask_reader(
                        deps,
                        agent_config,
                        topics,
                        message,
                        &input.earlier,
                        session,
                        embedder.as_deref(),
                        has_last,
                    )
                    .await
                }
            },
        )
        .await;
        let (real, reason) = match choice {
            RuleChoice::Rule { real, reason } => (real, Some(reason)),
            RuleChoice::FollowUp { real, reason } => (real, reason),
            RuleChoice::None => {
                reset_usual();
                return Ok(());
            }
        };
        let Some(index) = self.candidate_for(&real) else {
            reset_usual();
            return Ok(());
        };
        let mut order = vec![index];
        for step in &collection.step_order {
            if *step != index {
                order.push(*step);
            }
        }
        *self.order.lock() = order;
        self.in_order.store(0, Ordering::SeqCst);
        *self.chosen.lock() = Some(real);
        *self.chosen_reason.lock() = reason;
        *self.fallback.lock() = None;
        Ok(())
    }

    fn able_for_rule(
        &self,
        real: &RealModel,
        has_images: bool,
        chat_tokens: u64,
    ) -> std::result::Result<(), Cause> {
        let index = self.candidate_for(real).ok_or(Cause::NotConnected)?;
        let info = &self.candidates[index].info;
        if has_images && info.caps.image_input() == Some(false) {
            return Err(Cause::NoImages);
        }
        if let Some(window) = info.context_window
            && self.checkpoint_threshold > 0.0
            && chat_tokens as f64 > window as f64 * self.checkpoint_threshold
        {
            return Err(Cause::TooLong);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn ask_reader(
        &self,
        deps: &VizierDependencies,
        agent_config: &AgentConfig,
        topics: Vec<String>,
        message: &str,
        earlier: &[String],
        session: Option<VizierSession>,
        embedder: Option<&VizierEmbedder>,
        has_last: bool,
    ) -> Option<Reading> {
        if let Some(embedder) = embedder.filter(|e| e.is_semantic())
            && let Some(reading) = semantic::classify(
                embedder,
                &self.topic_embeddings,
                &topics,
                message,
                true,
                has_last,
            )
            .await
        {
            tracing::debug!(?reading, "collection topic routed by semantic pre-classifier");
            return Some(reading);
        }
        let collection = self.collection.as_ref()?;
        let reader = collection.reader.as_ref()?;
        if self
            .pauses
            .is_paused(&reader.provider, &reader.model)
        {
            return None;
        }
        let no_retry = crate::schema::agent::CompletionRetryConfig {
            max_attempts: 1,
            ..Default::default()
        };
        let candidate = match build_real(
            deps,
            agent_config,
            &reader.provider,
            &reader.model,
            Some(Effort::Off),
            false,
            None,
            &no_retry,
        )
        .await
        {
                Ok(candidate) => candidate,
                Err(e) => {
                    tracing::debug!(provider = %reader.provider, model = %reader.model, "collection reader could not be built: {e}");
                    return None;
                }
            };
        let request = reader::build_request(&topics, message, earlier, true);
        let deadline = Some(Instant::now() + std::time::Duration::from_secs(5));
        let started = Instant::now();
        let scope = UsageScope::routing(session);
        match candidate
            .inner
            .complete_until_failure(request, deadline, false)
            .await
        {
            Ok(response) => {
                self.record(&scope, &candidate.info, &response, started.elapsed());
                Some(reader::parse(&response.text(), topics.len(), true))
            }
            Err(failure) => {
                if failure.pause {
                    deps.model_pauses.pause(&reader.provider, &reader.model);
                }
                None
            }
        }
    }

    pub async fn complete(
        &self,
        req: CompletionRequest,
        scope: &UsageScope,
    ) -> Result<CompletionResponse> {
        self.complete_until(req, None, scope).await
    }

    /// A completion that tries the candidates in order: the rule's model, the usual model, then
    /// fallbacks. A failure that moves on pauses the model and passes to the next able one;
    /// finished steps stay in the request while foreign reasoning is dropped.
    pub async fn complete_until(
        &self,
        mut req: CompletionRequest,
        deadline: Option<Instant>,
        scope: &UsageScope,
    ) -> Result<CompletionResponse> {
        if self.candidates.is_empty() {
            return Err(crate::VizierError(
                "no model this collection could use could be built".into(),
            )
            .into());
        }
        let candidates_order = self.order.lock().clone();
        if candidates_order.is_empty() {
            return Err(crate::VizierError(
                "no model in this collection could be built".into(),
            )
            .into());
        }
        let start_pos = self.current_order_pos();
        let positions: Vec<usize> = (start_pos..candidates_order.len()).collect();
        let remaining: Vec<RealModel> = positions
            .iter()
            .map(|pos| {
                let info = &self.candidates[candidates_order[*pos]].info;
                RealModel::new(info.provider.clone(), info.model.clone())
            })
            .collect();
        let pos_of = |real: &RealModel| -> Option<usize> {
            remaining
                .iter()
                .position(|r| r == real)
                .map(|at| positions[at])
        };
        let arrangement = route::arrange(
            None,
            &remaining,
            |real| {
                let pos = pos_of(real).unwrap_or(start_pos);
                let index = candidates_order[pos];
                self.able_to_take(&self.candidates[index], &req)
            },
            |real| self.pauses.is_paused(&real.provider, &real.model),
        );
        let mut ordered: Vec<(usize, usize)> = arrangement
            .candidates
            .iter()
            .filter_map(|real| {
                pos_of(real).map(|pos| (pos, candidates_order[pos]))
            })
            .collect();
        if ordered.is_empty() {
            // Nothing able to take it: use the usual/current model as today.
            let index = candidates_order[start_pos];
            ordered.push((start_pos, index));
        }

        let mut failures: Vec<(RealModel, Cause)> = self.build_skipped.clone();
        let mut to_pause: Vec<(ProviderId, String)> = Vec::new();
        let mut last_failed: Option<(RealModel, Cause)> = arrangement.skipped.first().cloned();
        failures.extend(arrangement.skipped);
        let mut last_failure: Option<Failure> = None;

        for (pos, (order_pos, candidate_index)) in ordered.iter().copied().enumerate() {
            let candidate = self.candidates[candidate_index].clone();
            let another_left = pos + 1 < ordered.len();
            let started = Instant::now();
            match candidate
                .inner
                .complete_until_failure(req.clone(), deadline, another_left)
                .await
            {
                Ok(response) => {
                    self.in_order.store(order_pos, Ordering::SeqCst);
                    if let Some((from, cause)) = last_failed {
                        *self.fallback.lock() = Some(RouteReason::Fallback { from, cause });
                    }
                    for (provider, model) in &to_pause {
                        self.pauses.pause(provider, model);
                    }
                    self.record(scope, &candidate.info, &response, started.elapsed());
                    return Ok(response);
                }
                Err(failure) => {
                    let real = RealModel::new(
                        candidate.info.provider.clone(),
                        candidate.info.model.clone(),
                    );
                    if failure.pause {
                        to_pause.push((
                            candidate.info.provider.clone(),
                            candidate.info.model.clone(),
                        ));
                    }
                    failures.push((real.clone(), failure.cause));
                    last_failure = Some(failure.clone());
                    if failure.move_on && another_left {
                        last_failed = Some((real, failure.cause));
                        strip_foreign_reasoning(&mut req.messages);
                        continue;
                    }
                    for (provider, model) in &to_pause {
                        self.pauses.pause(provider, model);
                    }
                    return Err(self.final_error(last_failure, &failures).into());
                }
            }
        }

        for (provider, model) in &to_pause {
            self.pauses.pause(provider, model);
        }
        Err(self.final_error(last_failure, &failures).into())
    }

    fn final_error(
        &self,
        last_failure: Option<Failure>,
        failures: &[(RealModel, Cause)],
    ) -> crate::VizierError {
        let base = last_failure
            .map(|f| f.message)
            .unwrap_or_else(|| "no model could answer".into());
        if failures.is_empty() || (failures.len() == 1 && self.collection.is_none()) {
            return crate::VizierError(base);
        }
        let tried = failures
            .iter()
            .map(|(real, cause)| format!("{}/{}: {}", real.provider, real.model, cause.as_str()))
            .collect::<Vec<_>>()
            .join("; ");
        crate::VizierError(format!("{base} (tried: {tried})"))
    }

    fn able_to_take(&self, candidate: &Candidate, req: &CompletionRequest) -> std::result::Result<(), Cause> {
        if request_has_images(req) && candidate.info.caps.image_input() == Some(false) {
            return Err(Cause::NoImages);
        }
        if let Some(window) = candidate.info.context_window {
            let estimate = match *self.last_context_size.lock() {
                Some(last) => last.saturating_add(estimate_new_message(req)),
                None => estimate_request(req),
            };
            if self.checkpoint_threshold > 0.0
                && estimate as f64 > window as f64 * self.checkpoint_threshold
            {
                return Err(Cause::TooLong);
            }
        }
        Ok(())
    }

    fn record(
        &self,
        scope: &UsageScope,
        info: &ModelInfo,
        response: &CompletionResponse,
        took: std::time::Duration,
    ) {
        {
            let mut usage = self.usage_by_model.lock();
            let entry = usage
                .entry((info.provider.clone(), info.model.clone()))
                .or_default();
            entry.input += response.usage.input_tokens;
            entry.cached += response.usage.cached_input_tokens;
            entry.cache_write += response.usage.cache_creation_input_tokens;
            entry.output += response.usage.output_tokens;
        }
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
            provider: info.provider.to_string(),
            model: info.model.clone(),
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
            candidates: Arc::new(vec![Candidate { inner, info }]),
            order: Arc::new(Mutex::new(vec![0])),
            in_order: Arc::new(AtomicUsize::new(0)),
            choice: Arc::new(choice),
            agent_id,
            storage,
            pauses: ModelPauses::default(),
            collection: None,
            chosen: Arc::new(Mutex::new(None)),
            chosen_reason: Arc::new(Mutex::new(None)),
            fallback: Arc::new(Mutex::new(None)),
            build_skipped: vec![],
            usage_by_model: Default::default(),
            last_context_size: Default::default(),
            checkpoint_threshold: 0.8,
            topic_embeddings: TopicEmbeddingCache::new(),
        }
    }

    /// The agent's chat model.
    pub async fn new(
        agent_id: AgentId,
        deps: VizierDependencies,
        agent_config: &AgentConfig,
    ) -> Result<Self> {
        let choice = agent_config.choice_for(AgentActivity::Chat);
        Self::for_choice(&agent_id, &deps, agent_config, choice, ForWhom::Owner).await
    }

    pub async fn for_choice(
        agent_id: &AgentId,
        deps: &VizierDependencies,
        agent_config: &AgentConfig,
        choice: RunChoice,
        whom: ForWhom<'_>,
    ) -> Result<Self> {
        Self::for_choice_with_cache(agent_id, deps, agent_config, choice, None, whom).await
    }

    /// [`Self::for_choice`], reusing built real models from `cache` by (provider, model, effort).
    pub async fn for_choice_with_cache(
        agent_id: &AgentId,
        deps: &VizierDependencies,
        agent_config: &AgentConfig,
        choice: RunChoice,
        cache: Option<&ModelCache>,
        whom: ForWhom<'_>,
    ) -> Result<Self> {
        let allowed = match whom {
            ForWhom::Owner => {
                crate::model_access::for_agent(&deps.storage, agent_config).await
            }
            ForWhom::Person(user_id) => {
                crate::model_access::for_person(&deps.storage, user_id).await
            }
        };
        let permitted = match allowed {
            Ok(allowed) => allowed.permits(&choice.provider),
            Err(e) => {
                tracing::warn!("could not read the role limit; refusing the model: {e}");
                false
            }
        };
        if !permitted {
            let message = format!(
                "the model \"{}/{}\" {}. Choose another model, or ask the agent's owner to allow it.",
                choice.provider,
                choice.model,
                crate::schema::MODEL_NOT_ALLOWED
            );
            let candidates = Arc::new(vec![error_candidate(&choice, message)]);
            return Ok(Self {
                candidates,
                order: Arc::new(Mutex::new(vec![0])),
                in_order: Arc::new(AtomicUsize::new(0)),
                choice: Arc::new(choice),
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
                pauses: deps.model_pauses.clone(),
                collection: None,
                chosen: Arc::new(Mutex::new(None)),
                chosen_reason: Arc::new(Mutex::new(None)),
                fallback: Arc::new(Mutex::new(None)),
                build_skipped: vec![],
                usage_by_model: Default::default(),
                last_context_size: Default::default(),
                checkpoint_threshold: agent_config.checkpoint_threshold,
                topic_embeddings: cache.map(|c| c.topic_embeddings.clone()).unwrap_or_default(),
            });
        }
        let sized = agent_config.is_chat_model(&choice.provider, &choice.model);
        let mut candidates: Vec<Candidate> = Vec::new();
        let mut collection_ref = None;
        let mut build_skipped = Vec::new();
        let mut chosen: Option<RealModel> = None;

        if choice.provider.is_collection() {
            let collection = deps.storage.get_collection(&choice.provider).await?;
            match collection {
                None => candidates.push(error_candidate(
                    &choice,
                    format!("the collection \"{}\" no longer exists", choice.provider),
                )),
                Some(collection) => match collection.models.iter().find(|m| m.id == choice.model) {
                    None => candidates.push(error_candidate(
                        &choice,
                        format!(
                            "the collection model \"{}\" no longer exists in collection \"{}\"",
                            choice.model, collection.name
                        ),
                    )),
                    Some(model) if model.kind != CollectionKind::Chat => candidates.push(
                        error_candidate(
                            &choice,
                            format!("\"{}\" is an image model and cannot answer chat", model.name),
                        ),
                    ),
                    Some(model) => {
                        if let Some(usual) = model.steps.first() {
                            chosen = Some(usual.clone());
                            let mut step_order = Vec::new();
                            for step in &model.steps {
                                match build_real(
                                    deps,
                                    agent_config,
                                    &step.provider,
                                    &step.model,
                                    choice.effort,
                                    sized,
                                    cache,
                                    &agent_config.completion_retry,
                                )
                                .await
                                {
                                    Ok(candidate) => {
                                        let index = match candidates.iter().position(|c| {
                                            c.info.provider == candidate.info.provider
                                                && c.info.model == candidate.info.model
                                        }) {
                                            Some(index) => index,
                                            None => {
                                                candidates.push(candidate);
                                                candidates.len() - 1
                                            }
                                        };
                                        step_order.push(index);
                                    }
                                    Err(e) => {
                                        tracing::debug!(
                                            provider = %step.provider,
                                            model = %step.model,
                                            "collection candidate could not be built: {e}"
                                        );
                                        build_skipped.push((step.clone(), Cause::NotConnected));
                                    }
                                }
                            }
                            // Every real model a rule names is built too, so the walk can try it.
                            for rule in &model.rules {
                                let real = &rule.r#use;
                                if candidates.iter().any(|c| {
                                    c.info.provider == real.provider && c.info.model == real.model
                                }) {
                                    continue;
                                }
                                match build_real(
                                    deps,
                                    agent_config,
                                    &real.provider,
                                    &real.model,
                                    choice.effort,
                                    sized,
                                    cache,
                                    &agent_config.completion_retry,
                                )
                                .await
                                {
                                    Ok(candidate) => candidates.push(candidate),
                                    Err(e) => {
                                        tracing::debug!(
                                            provider = %real.provider,
                                            model = %real.model,
                                            "rule candidate could not be built: {e}"
                                        );
                                    }
                                }
                            }
                            if step_order.is_empty() {
                                let listed = build_skipped
                                    .iter()
                                    .map(|(real, cause)| {
                                        format!("{}/{}: {}", real.provider, real.model, cause.as_str())
                                    })
                                    .collect::<Vec<_>>()
                                    .join("; ");
                                candidates.push(error_candidate(
                                    &choice,
                                    format!(
                                        "no model in collection model \"{}\" is connected ({listed})",
                                        model.name
                                    ),
                                ));
                                step_order.push(candidates.len() - 1);
                            }
                            collection_ref = Some(CollectionRef {
                                collection: collection.id.clone(),
                                model: model.id.clone(),
                                usual: usual.clone(),
                                step_order,
                                rules: model.rules.clone(),
                                reader: model.reader.clone(),
                            });
                        } else {
                            candidates.push(error_candidate(
                                &choice,
                                format!("the collection model \"{}\" has no model", model.name),
                            ));
                        }
                    }
                },
            }
        } else {
            candidates.push(
                build_real(
                    deps,
                    agent_config,
                    &choice.provider,
                    &choice.model,
                    choice.effort,
                    sized,
                    cache,
                    &agent_config.completion_retry,
                )
                .await?,
            );
        }
        let order = collection_ref
            .as_ref()
            .map(|collection| collection.step_order.clone())
            .filter(|order| !order.is_empty())
            .unwrap_or_else(|| vec![0usize]);

        Ok(Self {
            candidates: Arc::new(candidates),
            order: Arc::new(Mutex::new(order)),
            in_order: Arc::new(AtomicUsize::new(0)),
            choice: Arc::new(choice),
            agent_id: agent_id.clone(),
            storage: deps.storage.clone(),
            pauses: deps.model_pauses.clone(),
            collection: collection_ref,
            chosen: Arc::new(Mutex::new(chosen)),
            chosen_reason: Arc::new(Mutex::new(None)),
            fallback: Arc::new(Mutex::new(None)),
            build_skipped,
            usage_by_model: Default::default(),
            last_context_size: Default::default(),
            checkpoint_threshold: agent_config.checkpoint_threshold,
            topic_embeddings: cache.map(|c| c.topic_embeddings.clone()).unwrap_or_default(),
        })
    }
}

/// Drop reasoning and opaque provider data written by a model before a move to another one.
pub fn strip_foreign_reasoning(messages: &mut Vec<Message>) {
    messages.retain_mut(|message| match message {
        Message::Assistant(parts) => {
            parts.retain(|part| !matches!(part, AssistantPart::Reasoning { .. }));
            for part in parts.iter_mut() {
                if let AssistantPart::ToolCall { provider_data, .. } = part {
                    *provider_data = None;
                }
            }
            !parts.is_empty()
        }
        _ => true,
    });
}

fn request_has_images(req: &CompletionRequest) -> bool {
    req.messages.iter().any(|message| match message {
        Message::User(parts) | Message::ToolResult { content: parts, .. } => {
            parts.iter().any(|part| {
                matches!(part, Part::Attachment { mime, .. } if mime.starts_with("image/"))
            })
        }
        _ => false,
    })
}

fn message_text(message: &Message) -> String {
    let mut out = String::new();
    match message {
        Message::System(text) => out.push_str(text),
        Message::User(parts) => {
            for part in parts {
                if let Part::Text(text) = part {
                    out.push_str(text);
                }
            }
        }
        Message::Assistant(parts) => {
            for part in parts {
                match part {
                    AssistantPart::Text(text) => out.push_str(text),
                    AssistantPart::ToolCall { name, arguments, .. } => {
                        out.push_str(name);
                        out.push_str(&arguments.to_string());
                    }
                    AssistantPart::Reasoning { .. } => {}
                }
            }
        }
        Message::ToolResult { content, .. } => {
            for part in content {
                if let Part::Text(text) = part {
                    out.push_str(text);
                }
            }
        }
    }
    out
}

fn estimate_request(req: &CompletionRequest) -> u64 {
    let texts: Vec<String> = req.messages.iter().map(message_text).collect();
    crate::usage::record::estimate_tokens(&texts)
}

fn estimate_new_message(req: &CompletionRequest) -> u64 {
    req.messages
        .last()
        .map(message_text)
        .map(|text| crate::usage::record::estimate_tokens(&[text]))
        .unwrap_or(0)
}

#[allow(clippy::too_many_arguments)]
async fn build_real(
    deps: &VizierDependencies,
    agent_config: &AgentConfig,
    provider: &ProviderId,
    model: &str,
    effort: Option<Effort>,
    sized: bool,
    cache: Option<&ModelCache>,
    retry: &crate::schema::agent::CompletionRetryConfig,
) -> Result<Candidate> {
    let key = (provider.clone(), model.to_string(), effort, sized);
    if let Some(cache) = cache
        && let Some(hit) = cache.built.lock().get(&key).cloned()
    {
        return Ok(hit);
    }

    // The agent's own size limits were set for its chat model.
    let overrides = ModelOverrides {
        context_window: agent_config.context_window.filter(|_| sized),
        max_tokens: agent_config.max_tokens.filter(|_| sized),
        effort,
    };
    let mut resolved = llm::resolve::resolve(deps, provider, model, &overrides).await?;
    llm::resolve::fill_from_provider(&mut resolved, &deps.http, overrides.effort).await;
    if resolved.context_window.is_none()
        && let Some(window) = registry::detect_context_window(model)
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
    let candidate = Candidate {
        inner: llm::build(resolved, deps.http.clone(), retry.clone()),
        info,
    };
    if let Some(cache) = cache {
        cache.built.lock().insert(key, candidate.clone());
    }
    Ok(candidate)
}

fn error_candidate(choice: &RunChoice, message: String) -> Candidate {
    Candidate {
        inner: Arc::new(ErrorModel(message)),
        info: ModelInfo {
            provider: choice.provider.clone(),
            model: choice.model.clone(),
            context_window: None,
            max_output: None,
            context_source: ContextSource::Unknown,
            caps: Capabilities::default(),
            cost: None,
            effort: None,
            reads_reasoning_back: false,
        },
    }
}

/// A choice that cannot be built answers every call with the reason.
struct ErrorModel(String);

#[async_trait::async_trait]
impl CompletionModel for ErrorModel {
    async fn complete(&self, _req: CompletionRequest) -> Result<CompletionResponse, LlmError> {
        Err(LlmError::Config(self.0.clone()))
    }

    fn context_window(&self) -> Option<u64> {
        None
    }
}
