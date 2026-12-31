use std::collections::HashMap;
use std::fs;
use std::sync::Arc;

use arc_swap::ArcSwap;
use tokio::sync::Mutex;

use anyhow::Result;
use chrono::Local;
use rand::{RngExt, SeedableRng, rngs::StdRng};
use tokio::time::{Instant, timeout};
use tracing::Instrument;

use crate::{
    VizierError,
    agents::steps::{StepRecorder, TurnRef},
    agents::{
        agent::{
            model::{ForWhom, ModelCache, RouteInput, VizierModel, strip_foreign_reasoning, usage::UsageScope},
            system_prompt::{
                boot::boot_md,
                context::{changed_client_context, context_md, context_md_with, with_context},
                identity::identity_md,
                init_workspace,
                reactions::reaction_digest,
                sandbox::sandbox_md,
                scheduled_run::scheduled_run_md,
                trigger_run::trigger_run_md,
                consultation::consultation_md,
                user::owner_md,
                worker::{employer_identity_md, served_owner_md, worker_md},
                woken::woken_note,
            },
        },
        hook::{VizierSessionHook, VizierSessionHooks},
        skill::VizierSkills,
        tools::{
            BaseTools, CategorySummary, ToolContext, VizierTools, compose, traced_tool_call,
            turn_categories,
        },
    },
    config::{VizierConfig, provider::ProviderId},
    dependencies::VizierDependencies,
    image_generation::VizierImageGen,
    indexer::VizierIndexer,
    integrations::{IntegrationTools, agent_status, kind::AgentToolContext},
    llm::types::{AssistantPart, CompletionRequest, Message, Part, ToolChoice, ToolDefinition},
    schema::{
        AgentActivity, AgentConfig, AgentId, ErrorKind, IntegrationStatus, MemoryPassageResult, SessionHistory,
        SessionHistoryContent, Skill, VizierAttachment, VizierAttachmentContent, VizierRequest,
        VizierRequestContent, VizierResponse, VizierResponseContent, VizierResponseStats,
        PruneStats, SpeechFailure, SpokenAudio, VizierSession, message_for_model,
        messages_for_model, prune_for_model, seal_tool_calls, RunChoice, VizierChannelId,
    },
    plugins::{
        hooks::{Denied, Gate, MessageKind, ReplyKind, Source, Who},
        manifest::Point,
    },
    skill::invocation::Invoked,
    storage::{
        VizierStorage,
        agent::AgentStorage,
        history::HistoryStorage,
        memory::MemoryStorage,
        install_integration::InstallIntegrationStorage,
        integration::IntegrationStorage,
        secret::SecretStorage,
        session_file::SessionFileStorage,
        turn::TurnStorage,
        platform_link::PlatformLinkStorage,
        user::UserStorage,
    },
    speech::{self, SpeechPlace},
    stt::VizierStt,
    transport::VizierTransport,
    tts::VizierTts,
    utils::{agent_workspace, build_path, get_mime_type},
};

fn speech_failed(e: impl std::fmt::Display) -> SpeechFailure {
    SpeechFailure::Failed(e.to_string())
}

pub mod model;
mod reflect;
pub mod side_chat;
pub mod system_prompt;

#[derive(Clone)]
pub struct VizierAgent {
    pub workspace: String,
    pub global_workspace: String,
    pub storage: Arc<VizierStorage>,
    pub transport: VizierTransport,
    files: crate::file_manager::FileManager,
    pub indexer: Option<crate::indexer::VizierIndexer>,

    agent_id: AgentId,
    deps: VizierDependencies,
    model: VizierModel,
    /// Built real models kept between pieces of work; dropped when the agent restarts.
    model_cache: ModelCache,
    /// Built once per instance; integration changes never rebuild it.
    base: Arc<BaseTools>,
    /// The composed tools. A turn loads one snapshot at its start and keeps it to the end
    /// (contracts/runtime.md G2); `refresh_integrations` swaps in a new one for the next turn.
    tools: Arc<ArcSwap<VizierTools>>,
    /// Serialises refreshes, so the last one to finish read the latest storage.
    refresh_lock: Arc<Mutex<()>>,
    skills: VizierSkills,
    config: AgentConfig,
    /// Wakes the agent's loop when a checkpoint made a chat due for a reflection mid-turn.
    pub(crate) checkpointed: Arc<tokio::sync::Notify>,
    stt: Option<Arc<VizierStt>>,
    tts: Option<Arc<VizierTts>>,
    image_gen: Option<Arc<VizierImageGen>>,
}

/// Why a run can't start: which of the agent's models, and whose setting names it.
fn unavailable_model(activity: AgentActivity, choice: &RunChoice, error: &anyhow::Error) -> anyhow::Error {
    anyhow::anyhow!(
        "The model for {}, {} from {}, is unavailable: {error}",
        activity.label(),
        choice.model,
        choice.provider
    )
}

impl VizierAgent {
    pub async fn new(
        agent_id: String,
        deps: &VizierDependencies,
        agent_config: &AgentConfig,
        indexer: Option<crate::indexer::VizierIndexer>,
    ) -> Result<VizierAgent> {
        let workspace = agent_workspace(&deps.config.workspace, &agent_id)
            .to_string_lossy()
            .to_string();

        // Create STT instance if enabled (shared between auto-transcription and stt_transcribe tool).
        // A factory failure is fatal: an enabled capability with no usable credential or provider
        // must be reported, never silently disabled. Speech that runs on people's own computers
        // needs neither here.
        let stt = if speech::hears(agent_config, deps.config.local_speech) == SpeechPlace::Server {
            Some(Arc::new(
                VizierStt::new(
                    &agent_config.tools.stt.settings,
                    deps,
                    &deps.config.workspace,
                    &agent_id,
                )
                .await
                .map_err(|e| {
                    VizierError(format!("speech-to-text is enabled but cannot start: {e}"))
                })?,
            ))
        } else {
            None
        };

        // Create TTS instance if enabled (shared between audio reply and tts_generate tool)
        let tts = if speech::speaks(agent_config, deps.config.local_speech) == SpeechPlace::Server {
            Some(Arc::new(
                VizierTts::new(
                    &agent_config.tools.tts.settings,
                    deps,
                    &deps.config.workspace,
                    &agent_id,
                )
                .await
                .map_err(|e| {
                    VizierError(format!("text-to-speech is enabled but cannot start: {e}"))
                })?,
            ))
        } else {
            None
        };

        // Create image generation instance if enabled (used by image_generate tool)
        let image_gen = if agent_config.tools.image_gen.enabled {
            Some(Arc::new(
                VizierImageGen::new(&agent_config.tools.image_gen.settings, deps, &agent_id)
                    .await
                    .map_err(|e| {
                        VizierError(format!("image generation is enabled but cannot start: {e}"))
                    })?,
            ))
        } else {
            None
        };

        let model = VizierModel::new(agent_id.clone(), deps.clone(), agent_config).await?;
        let base = Arc::new(
            BaseTools::new(
                agent_id.clone(),
                deps.clone(),
                agent_config,
                indexer.clone(),
                stt.clone(),
                tts.clone(),
                image_gen.clone(),
            )
            .await?,
        );
        // An agent that cannot read them still starts, and looks again before its first work.
        let integrations = Self::build_integrations(&agent_id, deps, None).await.unwrap_or_else(|e| {
            tracing::warn!(agent_id, "cannot read the agent's integrations: {e}");
            IntegrationTools::unread()
        });
        let tools = Arc::new(ArcSwap::from_pointee(compose(
            &base,
            Arc::new(integrations),
        )));
        let skills = VizierSkills::new(agent_id.clone(), deps.clone(), indexer.clone()).await?;

        // Best-effort re-embed of every skill so vector-based recommendation stays fresh
        // across restarts; individual create/update/delete tool calls keep it fresh in between.
        tokio::spawn({
            let skills = skills.clone();
            async move {
                if let Err(e) = skills.reindex_all().await {
                    tracing::warn!("skill reindex failed: {}", e);
                }
            }
        });

        init_workspace(workspace.clone());

        Ok(Self {
            agent_id,
            deps: deps.clone(),
            model,
            model_cache: ModelCache::default(),
            base,
            tools,
            refresh_lock: Arc::new(Mutex::new(())),
            skills,
            config: agent_config.clone(),
            checkpointed: Default::default(),
            stt,
            tts,
            image_gen,
            workspace,
            global_workspace: deps.config.workspace.clone(),
            storage: deps.storage.clone(),
            transport: deps.transport.clone(),
            files: deps.file_manager.clone(),
            indexer,
        })
    }

    /// Test-only: swap the agent's model for a scripted one
    /// so `run_btw` can be driven without a network or the dummyplug protocol.
    #[cfg(test)]
    pub(crate) fn swap_model_for_test(&mut self, model: VizierModel) {
        // It stands in for the agent's own model, so a turn must take it for that.
        self.model = model.chosen_as(self.config.choice_for(AgentActivity::Chat));
    }

    /// What the agent may use now, as tools, reusing what `previous` already built for
    /// integrations that didn't change.
    async fn build_integrations(
        agent_id: &AgentId,
        deps: &VizierDependencies,
        previous: Option<&IntegrationTools>,
    ) -> Result<IntegrationTools> {
        // First, as with the revision: a plugin ready meanwhile has the next start look again.
        let plugins = deps.plugins.generation();
        let in_use = crate::integrations::effective::in_use(&deps.storage, &deps.integration_kinds, agent_id).await?;
        let self_management = self_management_tools(agent_id, deps).await?;
        let mut layer = IntegrationTools::build(
            &deps.integration_kinds,
            &in_use.integrations,
            &tool_context(agent_id, deps),
            previous,
        );
        layer.revision = in_use.revision;
        layer.plugins = plugins;
        layer.secrets_seen = in_use.secrets_seen;
        layer.self_management = self_management;
        layer.gate = crate::plugins::asks::gate(deps, &layer, &in_use).await?;
        Ok(layer)
    }


    pub(crate) fn config(&self) -> &AgentConfig {
        &self.config
    }

    pub(crate) fn agent_id(&self) -> &str {
        &self.agent_id
    }



    /// Publish what the agent can call, for the gateway to check a person's edits and an app's
    /// requirements against without asking a turn.
    pub async fn publish_tool_names(&self) {
        let router = self.tools.load().router.clone();
        let names = crate::custom_tools::ToolNames::of_router(&router).await;
        crate::agents::views::Publisher::new(&self.transport)
            .publish_tool_names(&self.agent_id, &names);
    }

    /// Re-read the agent's integrations and swap in tools composed from them, for the next
    /// turn to pick up; turns already running keep their snapshot (contracts/runtime.md G1–G3).
    /// A refresh that fails keeps the previous tools.
    pub async fn refresh_integrations(&self) {
        let refreshed = {
            let _guard = self.refresh_lock.lock().await;
            self.recompose().await
        };
        // Every start and every change of what the agent can call passes through here.
        if refreshed {
            self.publish_tool_names().await;
        }
    }

    /// The tools to start work with: a turn or a check. `refresh_integrations`
    /// follows the event a change publishes, which work can outrun and a cluster can lose, so
    /// this compares the install's revision first. Something turned off never reaches work that
    /// starts after it. Without an answer no work starts: an administrator may have required
    /// something on this agent since, and running without it is what they ruled out.
    pub(crate) async fn current_tools(&self) -> Result<Arc<VizierTools>> {
        let unanswered = |e: anyhow::Error| {
            tracing::warn!(agent_id = %self.agent_id, "not starting: cannot tell what this agent may use: {e}");
            anyhow::anyhow!("Vizier can't read what this agent may use right now. Try again in a moment.")
        };
        let tools = self.tools.load_full();
        if !self.outdated(&tools.integrations).await.map_err(unanswered)? {
            return Ok(tools);
        }
        let guard = self.refresh_lock.lock().await;
        // Another start of work may have done it while this one waited.
        if self.outdated(&self.tools.load_full().integrations).await.map_err(unanswered)? {
            self.try_recompose().await.map_err(unanswered)?;
            let agent = self.clone();
            tokio::spawn(async move { agent.publish_tool_names().await });
        }
        drop(guard);
        Ok(self.tools.load_full())
    }

    /// Whether something the tools were composed from may have changed since: what the install
    /// allows or, only for an agent whose connections refer to its secrets, those secrets.
    async fn outdated(&self, composed: &IntegrationTools) -> Result<bool> {
        if composed.revision < self.storage.install_revision().await? || composed.plugins < self.deps.plugins.generation() {
            return Ok(true);
        }
        Ok(match composed.secrets_seen {
            Some(seen) => self.storage.agent_secret_revision(&self.agent_id).await? != seen,
            None => false,
        })
    }

    /// What a prompt outside a turn starts its context with, as a turn takes it from its tools.
    pub(crate) async fn redactor_and_gate(&self) -> Result<(Arc<crate::secrets::SecretRedactor>, Gate)> {
        let tools = self.current_tools().await?;
        Ok((tools.integrations.redactor(), tools.integrations.gate.clone()))
    }

    /// Compose the tools again from storage. The caller holds `refresh_lock`.
    async fn try_recompose(&self) -> Result<()> {
        let current = self.tools.load_full();
        let layer = Self::build_integrations(&self.agent_id, &self.deps, Some(&current.integrations)).await?;
        self.tools.store(Arc::new(compose(&self.base, Arc::new(layer))));
        tracing::debug!(agent_id = %self.agent_id, "integration tools refreshed");
        Ok(())
    }

    /// [`Self::try_recompose`] for a change nobody waits for: the next start of work asks again.
    async fn recompose(&self) -> bool {
        match self.try_recompose().await {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(
                    agent_id = %self.agent_id,
                    "integration refresh failed, keeping the current tools: {e}"
                );
                false
            }
        }
    }

    /// Run one monitor check: the script with its saved state
    /// bound as `input`, through this instance's tools, with no model call. The catalogue keeps
    /// model-backed and turn-ending tools out of a check; the wall clock is the check's
    /// own limit, since the sandbox's counts CPU time only.
    pub async fn run_check(&self, check: crate::schema::trigger::MonitorCheck) -> crate::schema::trigger::CheckOutcome {
        use crate::schema::trigger::CheckOutcome;
        let tools = match self.current_tools().await {
            Ok(tools) => tools,
            Err(error) => return CheckOutcome { unavailable: true, ..CheckOutcome::failed(error.to_string()) },
        };
        let session = VizierSession(
            self.agent_id.clone(),
            crate::schema::VizierChannelId::Trigger(check.trigger_slug.clone(), crate::triggers::now_ms()),
            None,
        );
        let timeout = std::time::Duration::from_secs(check.timeout_secs.max(1));
        let ctx = ToolContext {
            handoff: Default::default(),
            direct_message: None,
            gate: tools.integrations.gate.clone(),
            loaded_images: Default::default(),
            session,
            pending_attachments: Arc::new(Mutex::new(vec![])),
            hooks: None,
            background_depth: 1,
            subagent_depth: 0,
            consultation_chain: vec![],
            deadline: Some(tokio::time::Instant::now() + timeout),
            client: None,
            questions: crate::questions::QuestionsHandle::new(self.deps.questions.clone()),
            interactive: false,
            asker: Default::default(),
            run_choice: None,
            dream_sources: vec![],
            secret_redactor: tools.integrations.redactor(),
            // Marks the check, and drops every turn-ending tool: a check has no turn to end.
            detached: true,
            parent_detached_id: None,
            custom: crate::custom_tools::CustomTurn {
                tools: Some(self.deps.custom_tools.clone()),
                ..Default::default()
            },
        };
        let limits = crate::sandbox::SandboxLimits { timeout, tools_enabled: true };
        let input = serde_json::json!({ "state": check.state });
        let run = crate::agents::tools::python::run_script(
            &tools.router,
            &check.script,
            limits,
            timeout,
            &ctx,
            None,
            Some(input),
        );
        match tokio::time::timeout(timeout, run).await {
            Err(_) => CheckOutcome::failed(format!("the check ran past its {}s limit", timeout.as_secs())),
            Ok((report, _)) => {
                let calls = report.tool_calls.iter().map(|call| call.name.clone()).collect();
                match report.error {
                    Some(error) => CheckOutcome { calls, ..CheckOutcome::failed(error.message) },
                    None => CheckOutcome { value: Some(report.result), error: None, unavailable: false, calls },
                }
            }
        }
    }

    /// This agent's view of each integration attached to it, and of each global server it is
    /// connected to.
    pub async fn integration_status(&self) -> HashMap<String, IntegrationStatus> {
        let snapshot = self.tools.load_full();
        let storage = &self.deps.storage;
        let kinds = &self.deps.integration_kinds;
        let connections = match crate::integrations::policy::connections(storage, kinds, &self.agent_id).await {
            Ok((connections, _)) => connections,
            Err(e) => {
                tracing::warn!(agent_id = %self.agent_id, "cannot read this agent's connections: {e}");
                return HashMap::new();
            }
        };
        let mut integrations: Vec<_> = connections
            .integrations
            .iter()
            .map(|integration| crate::schema::Integration { settings: connections.settings(integration), ..integration.clone() })
            .collect();
        integrations.extend(connections.servers.iter().map(|server| server.as_integration(&self.agent_id)));
        integrations
            .iter()
            .filter_map(|integration| {
                let kind = self.deps.integration_kinds.get(&integration.kind)?;
                Some((
                    integration.id.clone(),
                    agent_status(
                        kind.as_ref(),
                        integration,
                        &snapshot.integrations,
                        &self.deps.integration_health,
                    ),
                ))
            })
            .collect()
    }

    /// The thinking effort chosen for chats, before it is fitted to the model.
    pub fn chat_effort(&self) -> Option<crate::llm::Effort> {
        self.model.choice().effort
    }

    /// What this agent's model resolved to.
    pub fn model_info(&self) -> &model::ModelInfo {
        self.model.info()
    }

    /// The model setting this agent was built with (a collection's own id/model for a collection).
    pub fn model_choice(&self) -> &crate::schema::agent::RunChoice {
        self.model.choice()
    }

    /// Settings that work but likely aren't what was meant, for agent health.
    pub fn health_warnings(&self) -> Vec<String> {
        let mut warnings = vec![];
        let read_image = &self.config.tools.read_image;
        let explicit_vision = read_image.settings.provider.is_some()
            && read_image
                .settings
                .model
                .as_deref()
                .is_some_and(|m| !m.trim().is_empty());
        if read_image.enabled
            && !explicit_vision
            && self.model.info().caps.image_input() == Some(false)
        {
            warnings
                .push("read_image: main model cannot view images; configure a vision model".into());
        }
        warnings
    }

    pub fn stt(&self) -> Option<&Arc<VizierStt>> {
        self.stt.as_ref()
    }

    /// Recognise a stored recording, in the language the agent is set to. Empty is nothing
    /// intelligible.
    pub async fn hear(
        &self,
        session: VizierSession,
        recording: &VizierAttachment,
    ) -> std::result::Result<String, SpeechFailure> {
        let stt = self.stt.as_ref().ok_or(SpeechFailure::NoRecognizer)?;
        let (_, audio) = self.files.resolve(recording).await.map_err(speech_failed)?;
        let language = self.config.tools.stt.settings.language.as_deref();
        let scope = model::usage::UsageScope::media(Some(session));
        let text = stt.transcribe(&audio, &recording.filename, language, &scope).await.map_err(speech_failed)?;
        Ok(text.trim().to_string())
    }

    /// Say a text in the agent's own voice and speed.
    pub async fn say(
        &self,
        session: VizierSession,
        text: &str,
    ) -> std::result::Result<SpokenAudio, SpeechFailure> {
        let tts = self.tts.as_ref().ok_or(SpeechFailure::NoVoice)?;
        let (voice, speed) = self.voice();
        let scope = model::usage::UsageScope::media(Some(session));
        let audio = tts.generate_speech(text, &voice, speed, &scope).await.map_err(speech_failed)?;
        let pcm = crate::live_voice::pcm::to_pcm16_16k(&audio);
        if pcm.len() <= vizier_schema::MAX_PAYLOAD {
            return Ok(SpokenAudio::Pcm(pcm));
        }
        let key = format!("{}/{}", crate::live_voice::SPEECH_BLOBS, uuid::Uuid::new_v4());
        let stored = async {
            let blob = crate::storage::blob::BlobKey::new(&key)?;
            self.files.blobs().put(&blob, pcm.into()).await
        };
        match stored.await {
            Ok(_) => Ok(SpokenAudio::Stored { key }),
            Err(e) => Err(SpeechFailure::Failed(format!("the audio could not be stored: {e}"))),
        }
    }

    fn voice(&self) -> (String, f32) {
        let settings = &self.config.tools.tts.settings;
        let voice = settings.voice.clone().unwrap_or_else(|| settings.provider.default_voice().into());
        (voice, settings.speed.unwrap_or(1.0))
    }

    async fn maybe_audio_reply(
        &self,
        response: VizierResponse,
        req: &VizierRequest,
    ) -> VizierResponse {
        if req.expect_audio_reply != Some(true) {
            return response;
        }
        let Some(ref tts) = self.tts else {
            return response;
        };

        let (text, stats) = match &response.content {
            VizierResponseContent::Message { content, stats } if !content.is_empty() => {
                (content.clone(), stats.clone())
            }
            _ => return response,
        };

        let (voice, speed) = self.voice();

        // The turn's task carries its conversation as the media scope.
        let scope = crate::agents::agent::model::usage::media_scope();
        match tts.generate_speech(&text, &voice, speed, &scope).await {
            Ok(audio_bytes) => {
                let filename = format!("audio_reply_{}.wav", uuid::Uuid::new_v4());
                match self
                    .files
                    .upload(&filename, audio_bytes)
                    .await
                {
                    Ok(file_record) => VizierResponse {
                        timestamp: response.timestamp,
                        content: VizierResponseContent::AudioReply(
                            VizierAttachment {
                                filename,
                                content: VizierAttachmentContent::Local(file_record.url),
                            },
                            Some(text),
                            stats,
                        ),
                        attachments: response.attachments,
                        ..Default::default()
                    },
                    Err(e) => {
                        tracing::error!("TTS audio reply upload failed: {}", e);
                        response
                    }
                }
            }
            Err(e) => {
                tracing::error!("TTS audio reply failed: {}", e);
                response
            }
        }
    }

    /// The agent's identity, rendered as an addressed memory block.
    ///
    /// Built from the document alone — no timestamp, no `updated_at`, no per-turn anything — so
    /// the wrapper is byte-identical across consecutive turns and the prompt prefix carrying it
    /// stays cacheable.
    ///
    /// Read per turn rather than cached at construction, so a write to the document shows up on
    /// the next turn without a restart.
    ///
    /// A removed or absent document renders the embedded template plus a note naming the
    /// address, never an empty block: an agent must never see a turn with no identity,
    /// and the note is how it learns it can write itself back.
    async fn identity_block(&self) -> String {
        let stored = self
            .storage
            .get_memory_detail(
                self.agent_id.to_string(),
                Some(crate::schema::CORE_BUNDLE.to_string()),
                crate::schema::SOUL_PATH.to_string(),
            )
            .await
            .ok()
            .flatten()
            .map(|memory| memory.content);
        identity_md(stored.as_deref())
    }

    /// The owner's `OWNER.md`, read afresh every turn so linking or unlinking a platform
    /// account applies without a restart. `None` for an agent with no owner.
    async fn owner_block(&self) -> Option<String> {
        let owner_id = self.config.owner_id.as_deref()?;
        let user = self.storage.get_user_by_id(owner_id).await.ok().flatten()?;
        let profile = self.storage.get_user_profile(owner_id).await.ok().flatten();
        let links = self
            .storage
            .list_links(owner_id)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(agent_id = %self.agent_id, "could not read the owner's linked accounts: {e}");
                Vec::new()
            });
        Some(owner_md(&user.username, profile.as_ref(), &links))
    }

    /// Takes the session because one section is conditional on it: the scheduled-run
    /// framing. The question is answered through `VizierSession::is_scheduled_task()` and
    /// nowhere else — selecting on the request content kind would catch the dream cycle,
    /// which sends `Unattended` too and carries its own framing.
    ///
    /// `categories` are the turn's: the snapshot's own, followed by any the person's client
    /// declared for this turn (`tools::turn_categories`).
    pub async fn prepare_system_prompts(
        &self,
        categories: &[CategorySummary],
        session: &VizierSession,
    ) -> Vec<Message> {
        init_workspace(self.workspace.clone());

        let parts = PromptParts {
            name: self.config.name.clone(),
            description: self
                .config
                .description
                .clone()
                .unwrap_or("a Digital Steward".into()),
            system_prompt: self.config.system_prompt.clone(),
            sandbox: sandbox_md(categories, &self.config.tools.timeout.to_string()),
            owner: self.owner_block().await,
            identity: self.identity_block().await,
            documents: self.config.documents.clone(),
            consulting: self.consulting_agent(session).await,
        };
        system_prompt_layout(parts, session)
            .into_iter()
            .map(Message::system)
            .collect()
    }

    /// For a consultation, the consulting agent's name and id, named by its own
    /// section of the prompt. An agent deleted meanwhile is named by its id.
    async fn consulting_agent(&self, session: &VizierSession) -> Option<(String, String)> {
        let crate::schema::VizierChannelId::Consultation(from) = &session.1 else {
            return None;
        };
        let name = match self.deps.storage.get_agent(from).await {
            Ok(Some(config)) => config.name,
            _ => from.clone(),
        };
        Some((name, from.clone()))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn chat(
        &self,
        req: VizierRequest,
        session: VizierSession,
        session_history: Vec<SessionHistory>,
        memory: Vec<MemoryPassageResult>,
        skills: Vec<Skill>,
        invoked: Option<Invoked>,
        hooks: Option<Arc<VizierSessionHooks>>,
        checkpoint_handover: Option<String>,
        turn: TurnRef,
        steer: Option<crate::agents::steer::SteerInbox>,
    ) -> Result<VizierResponse> {
        let span = self.invoke_agent_span(&req, &session, false);
        let result = self
            .chat_turn(
                req,
                session,
                session_history,
                memory,
                skills,
                invoked,
                hooks,
                checkpoint_handover,
                turn,
                steer,
            )
            .instrument(span.clone())
            .await;
        if let Ok(VizierResponse {
            content:
                VizierResponseContent::Message {
                    stats: Some(stats), ..
                },
            ..
        }) = &result
            && let Some(name) = &stats.ended_by_tool
        {
            span.record("vizier.turn.ended_by_tool", name.as_str());
        }
        result
    }

    /// The `invoke_agent` span for one turn: a child of whatever sent the request (a tool
    /// call, a background job), or a root for a person's message or a scheduled run.
    fn invoke_agent_span(
        &self,
        req: &VizierRequest,
        session: &VizierSession,
        dream: bool,
    ) -> tracing::Span {
        let span = tracing::info_span!(
            "invoke_agent",
            otel.name = %format!("invoke_agent {}", self.agent_id),
            gen_ai.operation.name = "invoke_agent",
            gen_ai.agent.id = %self.agent_id,
            gen_ai.conversation.id = %session.to_slug(),
            vizier.channel.type = tracing::field::Empty,
            vizier.channel.id = tracing::field::Empty,
            vizier.topic = session.2.as_deref(),
            vizier.http.user = tracing::field::Empty,
            vizier.task.slug = tracing::field::Empty,
            vizier.trigger.slug = tracing::field::Empty,
            vizier.inter_agent.participants = tracing::field::Empty,
            vizier.dream.stage = tracing::field::Empty,
            vizier.dream.source = tracing::field::Empty,
            vizier.reflection.source = tracing::field::Empty,
            vizier.request.kind = req.content.kind(),
            vizier.background_depth = req.background_depth,
            vizier.queue.wait_ms = req.trace.queue_wait_ms(),
            vizier.dream = dream,
            vizier.turn.ended_by_tool = tracing::field::Empty,
            vizier.prune.outputs = tracing::field::Empty,
            vizier.prune.tokens_removed = tracing::field::Empty,
            vizier.subagent.id = tracing::field::Empty,
            vizier.subagent.position = tracing::field::Empty,
        );
        record_channel(&span, &session.1);
        // A worker's turn: which worker, and its place in its group.
        match &req.content {
            VizierRequestContent::SubagentTask(brief) => {
                span.record("vizier.subagent.id", brief.subagent_id.as_str());
                span.record("vizier.subagent.position", brief.position);
            }
            VizierRequestContent::SubagentReply(reply) => {
                span.record("vizier.subagent.id", reply.subagent_id.as_str());
            }
            _ => {}
        }
        req.trace.adopt(&span);
        span
    }

    /// The model `activity` runs on. The agent's own models follow its owner's role.
    async fn model_for(&self, activity: AgentActivity) -> Result<VizierModel> {
        let choice = self.config.choice_for(activity);
        self.model_of(&choice, ForWhom::Owner)
            .await
            .map_err(|error| unavailable_model(activity, &choice, &error))
    }

    /// The agent's own model when `choice` is it, else one built for the turn. A collection is
    /// always built anew so a saved change applies from the next piece of work.
    async fn model_of(&self, choice: &RunChoice, whom: ForWhom<'_>) -> Result<VizierModel> {
        if !choice.provider.is_collection() && choice == self.model.choice() {
            // Still check the role: an agent stopped by a limit must not reuse the model it
            // started with.
            let allowed = match whom {
                ForWhom::Owner => {
                    crate::model_access::for_agent(&self.storage, &self.config).await
                }
                ForWhom::Person(user_id) => {
                    crate::model_access::for_person(&self.storage, user_id).await
                }
            };
            let permitted = allowed.map(|a| a.permits(&choice.provider)).unwrap_or(false);
            if permitted {
                return Ok(self.model.clone());
            }
        }
        VizierModel::for_choice_with_cache(
            &self.agent_id,
            &self.deps,
            &self.config,
            choice.clone(),
            Some(&self.model_cache),
            whom,
        )
        .await
    }

    /// The model a turn runs on: what its message chose, else what the hiring turn ran on for a
    /// temporary worker, else the setting of the conversation's activity.
    async fn turn_model(&self, req: &VizierRequest, session: &VizierSession) -> Result<VizierModel> {
        let activity = AgentActivity::of(&session.1);
        let mut choice = self.session_choice(session).await;
        if req.effort_override.is_some() {
            choice.effort = req.effort_override;
        }
        let Some(chosen) = &req.model_override else {
            let principal = self.hired_principal(session).await;
            let whom = match principal.as_deref() {
                Some(user_id) => ForWhom::Person(user_id),
                None => ForWhom::Owner,
            };
            return self
                .model_of(&choice, whom)
                .await
                .map_err(|error| unavailable_model(activity, &choice, &error));
        };
        async {
            let (provider, model) =
                crate::service::catalogue::validate_chat_model_override(&self.deps, chosen)
                    .await
                    .map_err(|error| anyhow::anyhow!(error.message().to_string()))?;
            let whom = match req.sender.as_ref() {
                Some(sender) => ForWhom::Person(sender.user_id.as_str()),
                None => ForWhom::Owner,
            };
            self.model_of(&RunChoice { provider, model, ..choice }, whom).await
        }
        .await
        .map_err(|error: anyhow::Error| anyhow::anyhow!("The selected model is unavailable: {error}"))
    }

    /// What the turn that hired this conversation's temporary worker ran on.
    async fn hired_with(&self, session: &VizierSession) -> Option<RunChoice> {
        let (VizierChannelId::Subagent, Some(topic)) = (&session.1, session.2.as_deref()) else {
            return None;
        };
        use crate::storage::subagent::SubagentStorage as _;
        self.storage.subagent_by_worker(topic).await.ok().flatten()?.run_choice
    }

    /// The person a temporary worker's principal is, when it has one.
    async fn hired_principal(&self, session: &VizierSession) -> Option<String> {
        let (VizierChannelId::Subagent, Some(topic)) = (&session.1, session.2.as_deref()) else {
            return None;
        };
        use crate::storage::subagent::SubagentStorage as _;
        self.storage
            .subagent_by_worker(topic)
            .await
            .ok()
            .flatten()?
            .principal_user_id
    }

    /// What a conversation's runs use when a message doesn't choose for itself.
    async fn session_choice(&self, session: &VizierSession) -> RunChoice {
        match self.hired_with(session).await {
            Some(choice) => choice,
            None => self.config.choice_for(AgentActivity::of(&session.1)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn chat_turn(
        &self,
        req: VizierRequest,
        session: VizierSession,
        session_history: Vec<SessionHistory>,
        memory: Vec<MemoryPassageResult>,
        skills: Vec<Skill>,
        invoked: Option<Invoked>,
        hooks: Option<Arc<VizierSessionHooks>>,
        checkpoint_handover: Option<String>,
        turn: TurnRef,
        steer: Option<crate::agents::steer::SteerInbox>,
    ) -> Result<VizierResponse> {
        let background_depth = req.background_depth;
        let subagent_depth = req.subagent_depth;
        let consultation_chain = req.consultation_chain.clone();
        let mut req = req;

        // A turn that was running when vizier went down carries on from its last step: the
        // request is the one already saved, and a call the stop cut off is sealed, never run
        // again.
        let mut resume_steps: Option<Vec<SessionHistory>> = None;
        let mut resumed_request_uid: Option<String> = None;
        if turn.resumed
            && let Some(request_uid) = self.pending_request_uid(turn.id).await
        {
            crate::agents::steps::seal_open_calls(
                &self.storage,
                &self.transport,
                &session,
                Some(&request_uid),
                crate::agents::steps::StopReason::Restart,
            )
            .await;
            if let Ok(all) = self
                .storage
                .list_session_history(session.clone(), None, None, None)
                .await
                && let Some((_, entry, after)) = crate::schema::split_at_request(&all, &request_uid)
                && let SessionHistoryContent::Request(stored) = &entry.content
            {
                req = stored.clone();
                resume_steps = Some(after.to_vec());
                resumed_request_uid = Some(request_uid);
            }
        }
        // A turn that keeps bringing vizier down is given up on rather than resumed forever.
        if let (Some(id), Some(after)) = (turn.id, &resume_steps)
            && let Ok(resumes) = self.storage.note_resume(id, after.len()).await
            && crate::agents::steps::exceeds_resume_limit(resumes)
        {
            let message = format!(
                "This turn was stopped: it brought vizier down {} times without making progress.",
                crate::agents::steps::MAX_RESUMES_WITHOUT_PROGRESS
            );
            let response = VizierResponse {
                timestamp: crate::time::now(),
                content: VizierResponseContent::Error {
                    kind: ErrorKind::classify(&message),
                    message,
                },
                attachments: vec![],
                ..Default::default()
            };
            self.save_history_or_log(&session, SessionHistoryContent::Response(response.clone()))
                .await;
            return Ok(response);
        }
        let resuming = resume_steps.is_some();
        let turn_model = match self.turn_model(&req, &session).await {
            Ok(model) => model,
            // Never another model instead: whoever set this one is told it can't run.
            Err(error) => {
                let message = error.to_string();
                let response = VizierResponse {
                    timestamp: crate::time::now(),
                    content: VizierResponseContent::Error {
                        kind: ErrorKind::classify(&message),
                        message,
                    },
                    attachments: vec![],
                    ..Default::default()
                };
                self.save_history_or_log(&session, SessionHistoryContent::Response(response.clone()))
                    .await;
                return Ok(response);
            }
        };

        if !resuming {
            self.write_out(&mut req).await;
        }

        // Choose the model by the message (after voice is written out). This changes which real
        // model answers, not the choice pair the agent was built from.
        let session_channel = session.1.clone();
        let routing_message = match &session_channel {
            VizierChannelId::Dream(..) | VizierChannelId::Reflection(_) => None,
            _ => route_message_text(&req),
        };
        if let Some(text) = routing_message {
            let (earlier, last, chat_tokens) = routing_history(&session_history, &text);
            let input = RouteInput {
                message: Some(text),
                earlier,
                has_images: has_image_attachments(&req),
                chat_tokens,
                last,
                session: Some(session.clone()),
                embedder: self.indexer.as_ref().and_then(|i| i.embedder()),
            };
            if let Err(e) = turn_model.choose_with_route(&self.deps, &self.config, input).await {
                tracing::debug!("collection route choice failed: {e}");
            }
        }

        // FR-017: a spoken turn is answered to be heard. Its note is a section of its own, not part
        // of `## Client Context`, which tells the model it holds facts rather than instructions.
        // A recording without its words, which nobody here can listen to, is said to be one.
        let unheard = matches!(
            req.content,
            VizierRequestContent::AudioChat(_, None) | VizierRequestContent::AudioPrompt(_, None)
        ) && speech::hears(&self.config, self.deps.config.local_speech) == SpeechPlace::Device;
        let spoken_note =
            if unheard { Some(speech::UNHEARD_NOTE) } else { req.spoken.then_some(SPOKEN_TURN_NOTE) };

        let mut rng = StdRng::seed_from_u64(crate::time::now().timestamp() as u64);
        let initiative_factor = rng.random_range(0_f32..=1_f32);

        // The one snapshot this turn uses, system prompt and every tool call alike (G2).
        let tools = self.current_tools().await?;

        // Whether anybody can answer this turn, decided from the request kind and the
        // conversation before anything is offered. It is
        // built before the client tools because naming them reads the turn's catalogue, and the
        // catalogue is what the availability rule filters.
        let mut ctx = ToolContext {
            handoff: Default::default(),
            direct_message: crate::agents::tools::DirectMessage::of(&req),
            gate: tools.integrations.gate.clone(),
            loaded_images: Default::default(),
            session: session.clone(),
            pending_attachments: Arc::new(Mutex::new(vec![])),
            hooks: hooks.clone(),
            background_depth,
            subagent_depth,
            consultation_chain,
            deadline: None,
            client: None,
            questions: crate::questions::QuestionsHandle::new(self.deps.questions.clone()),
            interactive: crate::agents::tools::is_interactive_turn(&req.content, &session),
            asker: crate::agents::asker::Asker::from_request(&req),
            run_choice: Some(turn_model.choice().clone()),
            dream_sources: vec![],
            secret_redactor: tools.integrations.redactor(),
            detached: false,
            // A sub-agent turn a detached script started: a script it detaches records that
            // script as its parent.
            parent_detached_id: req.parent_detached_id.clone(),
            // The agent's custom tools: offered to every script this turn runs, with
            // the category lines snapshotted now so `SANDBOX.md` stays the same for the turn.
            custom: crate::custom_tools::CustomTurn {
                tools: Some(self.deps.custom_tools.clone()),
                categories: Arc::new(
                    self.deps.custom_tools.turn_categories(&session.0, &tools.router).await,
                ),
                ..Default::default()
            },
        };
        // A resumed turn already read these, so they count as they did the first time.
        for step in resume_steps.iter().flatten() {
            if let SessionHistoryContent::Request(read) = &step.content
                && read.mid_turn
            {
                ctx.asker.read_mid_turn(read);
            }
        }
        // What the gateway checks a person's custom tool edit against, kept fresh
        // off the turn's path.
        {
            let router = tools.router.clone();
            let publisher = crate::agents::views::Publisher::new(&self.transport);
            let agent_id = session.0.clone();
            tokio::spawn(async move {
                let names = crate::custom_tools::ToolNames::of_router(&router).await;
                publisher.publish_tool_names(&agent_id, &names);
            });
        }

        // The tools the person's client declared for this turn, if its connection is still
        // open now that the turn has started. They are named
        // against this snapshot's catalogue, and the client is told the names before the
        // model runs. Taken off the request so nothing downstream holds the connection.
        // The binding only names the connection and its node: a socket of this node that has
        // closed reads as closed, and one on another gateway node is reached over the bus.
        let link = |binding: crate::agents::client::ClientBinding, lent| {
            let link = self.deps.client_connections.link(&binding, self.transport.bus())?;
            Some(crate::agents::client::Offer { binding, link, lent })
        };
        let mut offers: Vec<_> = req.client.take().and_then(|binding| link(binding, false)).into_iter().collect();
        // In remote mode another device of the same person lends its tools to the conversation.
        let mut host_note = None;
        if let Some(borrower) = req.borrower.take() {
            let hosts = crate::agents::client::host::ClientHosts::new(self.transport.bus());
            if let Some(host) = hosts.for_borrower(&session, &borrower).await {
                let offer = host.is_connected().then(|| link(host.binding.clone(), true)).flatten();
                host_note = Some(host.note(offer.is_some()));
                offers.extend(offer);
            }
        }
        ctx.client = match offers.is_empty() {
            false => {
                let catalogue = tools.router.catalogue(&ctx).await;
                let client = crate::agents::client::ClientTools::resolve(
                    &offers,
                    &catalogue,
                    &tools.router.client_reserved_categories(),
                    session.clone(),
                    self.storage.clone(),
                    self.transport.clone(),
                );
                client.announce().await;
                let (storage, agent_id, lent) = (self.storage.clone(), session.0.clone(), client.names());
                tokio::spawn(async move { crate::custom_tools::lent::remember(&storage, &agent_id, lent).await });
                Some(client)
            }
            true => None,
        };

        let mut history = self
            .prepare_system_prompts(
                &turn_categories(&tools.categories, &tools.router, &ctx),
                &session,
            )
            .await;

        // Inject checkpoint handover as system context
        if let Some(handover) = checkpoint_handover {
            history.push(checkpoint_context(handover));
        }

        history.extend(turn_model.replay(&session_history));
        // 1: this turn's own request follows the loaded history.
        let digest = reaction_digest(&session_history, 1);

        if let Some(hooks) = hooks.clone()
            && !resuming
        {
            req = hooks.on_request(req).await?;
        }

        let AdmittedFiles {
            names: attachment_names,
            shown: shown_attachments,
            note: files_note,
        } = self.admit_attachments(&session, &mut req).await;

        // Always save request to history (even for SilentRead that may not get a response)
        let request_uid = match resumed_request_uid {
            Some(uid) => Some(uid),
            None => {
                let mut saved = req.clone();
                saved.attachments = shown_attachments;
                if matches!(saved.content, VizierRequestContent::SilentRead(_)) {
                    // Not pushed: a page takes a request for a turn at work, and this one may
                    // end without a reply to say it is over.
                    self.save_history_or_log(&session, SessionHistoryContent::Request(saved))
                        .await
                } else {
                    // Pushed as it is saved: a page draws a queued message as waiting until it
                    // is told the message was stored, and a delivery or another tab's message
                    // has nothing else to show it before the turn ends.
                    crate::agents::steps::record_step(
                        &self.storage,
                        &self.transport,
                        &session,
                        SessionHistoryContent::Request(saved),
                    )
                    .await
                }
            }
        };
        self.label_attachments(
            &session,
            &attachment_names,
            &req.user,
            request_uid.as_deref(),
        )
        .await;
        if let (Some(id), Some(uid)) = (turn.id, request_uid.as_deref())
            && let Err(e) = self.storage.set_turn_request_uid(id, uid).await
        {
            tracing::warn!(agent_id = %session.0, "could not note a turn's request entry: {e}");
        }

        if let VizierRequestContent::SilentRead(_) = req.content
            && initiative_factor > self.config.silent_read_initiative_chance {
                return Ok(VizierResponse {
                    timestamp: crate::time::now(),
                    content: VizierResponseContent::Empty,
                    attachments: vec![],
                    ..Default::default()
                });
            }

        let original_history_len = history.len();

        // An invoked skill: history keeps what the person typed (`/release-notes v1.2`), the
        // model is sent only the input, with the skill itself in the context block.
        let mut message = match &invoked {
            Some(invoked) => {
                let mut model_req = req.clone();
                if let VizierRequestContent::Chat(text) = &mut model_req.content {
                    *text = invoked.message().to_string();
                }
                model_req.to_message(self.deps.artifacts.as_ref()).await?
            }
            None => req.to_message(self.deps.artifacts.as_ref()).await?,
        };
        if !files_note.is_empty() {
            message = with_note(message, files_note);
        }

        let progress = resume_steps
            .as_deref()
            .map(|steps| turn_model.replay(steps))
            .unwrap_or_default();
        let mut recorder = StepRecorder::new(
            session.clone(),
            turn_model.model_ref(),
            crate::agents::steps::entries_for(&progress, &turn_model.model_ref()).len(),
        );
        // What this client says it can render goes first in the block: the block is the head
        // of the user message, so that is the first content after the system prompts.
        // Nothing about it is stored — see `VizierRequest`.
        let context = context_md_with(
            &req.client_context,
            &memory,
            &skills,
            invoked.as_ref().map(|invoked| &invoked.skill),
            digest.as_deref(),
            spoken_note,
        );
        // The woken framing rides the context block too: that block is a separate
        // part of the user message, so the request's own text stays exactly what the agent
        // wrote — which is what a script reads and what the offline harness parses.
        let context = match woken_note(&req.content) {
            Some(note) => format!("{context}\n\n{note}"),
            None => context,
        };
        let context = match host_note {
            Some(note) => format!("{context}\n\n{note}"),
            None => context,
        };
        let prompt_result = self
            .prompt_with(
                &turn_model,
                &tools,
                with_context(message, context),
                history,
                0,
                hooks.clone(),
                false,
                &ctx,
                Some(&mut recorder),
                progress,
                steer.as_ref(),
                req.client_context.clone(),
            )
            .await;

        let (output, stats, attachments, final_history) = match prompt_result {
            Ok(result) => result,
            Err((err, partial_history)) => {
                // Save narration and tool call/result entries from partial history.
                // `prompt` returns its full record, which always starts with `history`, so
                // the slice holds; `get` keeps a regression from panicking the turn.
                let new_messages = partial_history
                    .get(original_history_len..)
                    .unwrap_or_default();
                recorder
                    .flush(&self.storage, &self.transport, new_messages)
                    .await;

                // Determine error kind
                let err_str = err.to_string();
                let kind = ErrorKind::classify(&err_str);

                // Save error entry as Response with Error content. A failed save is logged,
                // never reported in place of the error that ended the turn (#47).
                self.save_history_or_log(
                    &session,
                    SessionHistoryContent::Response(VizierResponse {
                        timestamp: crate::time::now(),
                        content: VizierResponseContent::Error {
                            kind,
                            message: err_str,
                        },
                        attachments: vec![],
                        ..Default::default()
                    }),
                )
                .await;

                return Err(err);
            }
        };

        // Save tool calls/results from the delta, skipping the last message
        // (final assistant response) which is saved explicitly below with full stats
        let new_messages = &final_history[original_history_len..];
        if stats.ended_by_tool.is_some() {
            // A turn-ending tool's result is the last message and there is no closing
            // assistant message to hold back: record every step.
            recorder
                .flush(&self.storage, &self.transport, new_messages)
                .await;
        } else if new_messages.len() > 1 {
            // `AssistantMessage` entries are kept: the narration an agent writes alongside
            // its tool calls is part of what it did on the way to the answer, and it is
            // recorded ahead of those tool calls so replay can merge the two back into the
            // single assistant message the model actually sent.
            recorder
                .flush(
                    &self.storage,
                    &self.transport,
                    &new_messages[..new_messages.len() - 1],
                )
                .await;
        }

        if stats.ended_by_tool.is_none()
            && let Some(reply) = new_messages.last()
        {
            recorder.record_closing_thought(&self.storage, &self.transport, reply).await;
        }

        // Save response with full stats and attachments
        let mut response = VizierResponse {
            timestamp: crate::time::now(),
            content: VizierResponseContent::Message {
                content: output,
                stats: Some(stats),
            },
            attachments,
            ..Default::default()
        };
        response.resumed = resuming;
        response = self.maybe_audio_reply(response, &req).await;

        // The answer exists and is paid for: a failed save loses it from history, not from
        // the person waiting for it (#47).
        let uid = self
            .save_history_or_log(&session, SessionHistoryContent::Response(response.clone()))
            .await;
        // After the save, so the uid is never part of the stored entry: it travels on the
        // response so every channel can address the reply it is about to render.
        response.history_uid = uid;

        if let Some(hooks) = hooks.clone() {
            response = hooks.on_response(response).await?;
        }

        Ok(response)
    }

    /// Run one prompt on the agent's current tools, with the model its conversation runs on.
    pub async fn prompt(
        &self,
        message: Message,
        history: Vec<Message>,
        turn_depth: usize,
        hooks: Option<Arc<VizierSessionHooks>>,
        is_subagent: bool,
        ctx: &ToolContext,
    ) -> std::result::Result<
        (
            String,
            VizierResponseStats,
            Vec<VizierAttachment>,
            Vec<Message>,
        ),
        (anyhow::Error, Vec<Message>),
    > {
        let principal = self.hired_principal(&ctx.session).await;
        let whom = match principal.as_deref() {
            Some(user_id) => ForWhom::Person(user_id),
            None => ForWhom::Owner,
        };
        let model = match self
            .model_of(&self.session_choice(&ctx.session).await, whom)
            .await
        {
            Ok(model) => model,
            Err(error) => return Err((error, history)),
        };
        let tools = match self.current_tools().await {
            Ok(tools) => tools,
            Err(error) => return Err((error, history)),
        };
        self.prompt_with(
            &model,
            &tools,
            message,
            history,
            turn_depth,
            hooks,
            is_subagent,
            ctx,
            None,
            vec![],
            None,
            vec![],
        )
        .await
    }

    /// A person's attachments, moved into the conversation's session files (spec 062 R6: one
    /// path for a turn's own request and for a message read mid-turn). One that fails is left
    /// out and the model told so, rather than failing the turn over one file (#47). Takes the
    /// attachments off `req`.
    async fn admit_attachments(
        &self,
        session: &VizierSession,
        req: &mut VizierRequest,
    ) -> AdmittedFiles {
        let mut unavailable = vec![];
        // The ones that are now session files: the request is about to lose its attachments, so
        // this is the only record of them the message can be built from.
        let mut stored: Vec<VizierAttachment> = vec![];
        for attachment in &mut req.attachments {
            match self.store_session_file(session, attachment).await {
                Ok(name) => {
                    // Under the name it was stored as (`report (2).pdf` when the conversation
                    // already had another `report.pdf`), so the model, the labels and history
                    // all name the file the agent's tools will find.
                    attachment.filename = name;
                    stored.push(attachment.clone());
                }
                Err(e) => {
                    tracing::warn!(
                        "attachment '{}' could not be stored, continuing without it: {}",
                        attachment.filename,
                        e
                    );
                    unavailable.push(attachment.filename.clone());
                }
            }
        }
        let names = req.attachments.iter().map(|a| a.filename.clone()).collect();
        // What history shows under the person's message: only attachments that are a reference
        // (an uploaded file's URL or path), never inline bytes, which would bloat every read.
        let shown = req
            .attachments
            .iter()
            .filter(|a| {
                matches!(
                    a.content,
                    VizierAttachmentContent::Local(_) | VizierAttachmentContent::Url(_)
                )
            })
            .cloned()
            .collect();
        // Clear attachments so they don't get injected directly into the conversation
        req.attachments.clear();
        // What became of the files, for the person's own message: the ones that could not be
        // stored (loudly, #47) and the ones that did. Without the second, the model reads a
        // message that mentions a file it was never told exists. The bytes never ride the
        // message; the names do.
        let mut note = String::new();
        if !unavailable.is_empty() {
            note.push_str(&format!(
                "[These attachments could not be loaded: {}]",
                unavailable.join(", ")
            ));
        }
        if let Some(added) = crate::schema::attachments_note(&stored) {
            // The block brings its own leading blank line, which separates it from a failure.
            note.push_str(&added);
        }
        AdmittedFiles { names, shown, note }
    }

    /// Files the person attached are theirs, and belong to the request saved under `uid`.
    async fn label_attachments(
        &self,
        session: &VizierSession,
        names: &[String],
        user: &str,
        uid: Option<&str>,
    ) {
        for name in names {
            if let Err(e) = self
                .storage
                .label_session_file(session, name, Some(user), uid)
                .await
            {
                tracing::warn!("could not label session file '{name}': {e}");
            }
        }
    }

    /// The messages waiting to steer this turn, read at a round boundary
    /// (`specs/062-steer-busy-turn` contracts/steering.md S2): taken from the session's queue,
    /// saved where they were read in one transaction with the removal of their journal rows,
    /// shown to watchers, and returned as the text parts the model reads next. Each one's own
    /// sender is told it was read (`Steered`). A message the save did not take (an `/abort` got
    /// there first) is dropped; a save that failed puts every message back, so each still runs
    /// as a turn of its own.
    async fn read_steered(
        &self,
        inbox: &crate::agents::steer::SteerInbox,
        ctx: &ToolContext,
        client_told: &mut Vec<String>,
    ) -> (Vec<Part>, bool) {
        let (session, asker) = (&ctx.session, &ctx.asker);
        let mut taken = vec![];
        for mut item in inbox.take() {
            // Each with its own sender: the turn may act for somebody else.
            let who = Who { asker: crate::agents::asker::Asker::from_request(&item.request), ..Who::from(ctx) };
            match judge_message(&ctx.gate, &who, &mut item.request).await {
                Ok(()) => taken.push(item),
                Err(denied) => self.refuse_steered(session, item, &denied).await,
            }
        }
        if taken.is_empty() {
            return (vec![], false);
        }
        let mut brought_image = false;
        let mut prepared = Vec::with_capacity(taken.len());
        for item in &taken {
            let mut request = item.request.clone();
            if request.attachments.iter().any(attachment_is_image) {
                brought_image = true;
            }
            let files = self.admit_attachments(session, &mut request).await;
            request.mid_turn = true;
            let mut text = request
                .to_prompt()
                .unwrap_or_else(|_| request.content.to_string());
            text.push_str(&files.note);
            let mut saved = request;
            saved.attachments = files.shown;
            prepared.push((saved, text, files.names));
        }
        let items: Vec<(Option<i64>, VizierRequest)> = taken
            .iter()
            .zip(&prepared)
            .map(|(item, (saved, _, _))| (item.turn.id, saved.clone()))
            .collect();
        let saved = match self.storage.steer_turns(session, &items).await {
            Ok(saved) => saved,
            Err(e) => {
                tracing::warn!(agent_id = %session.0, "could not read waiting messages into the turn, leaving them queued: {e}");
                let mut queue = crate::agents::steer::lock(&inbox.0);
                for item in taken.into_iter().rev() {
                    queue.push_front(item);
                }
                return (vec![], false);
            }
        };
        let mut parts = Vec::with_capacity(saved.len());
        let mut taken: Vec<Option<crate::agents::steer::Queued>> =
            taken.into_iter().map(Some).collect();
        for steered in saved {
            let (request, text, names) = &prepared[steered.index];
            asker.read_mid_turn(request);
            self.label_attachments(session, names, &request.user, Some(&steered.history_uid))
                .await;
            self.transport
                .publish_session_event(crate::transport::SessionEvent {
                    session: session.clone(),
                    frame: crate::transport::SessionFrame::HistoryEntry(
                        crate::schema::SessionHistory {
                            uid: steered.history_uid.clone(),
                            vizier_session: session.clone(),
                            content: SessionHistoryContent::Request(request.clone()),
                            // Where it was read, not when it was sent: the order a reload shows.
                            timestamp: crate::time::now(),
                            reactions: vec![],
                            seq: None,
                        },
                    ),
                });
            parts.extend(changed_client_context(client_told, &request.client_context).map(Part::Text));
            parts.push(Part::Text(text.clone()));
            if let Some(item) = taken[steered.index].take()
                && let Some(tx) = item.response_tx
            {
                let _ = tx
                    .send_async(VizierResponse {
                        timestamp: crate::time::now(),
                        content: VizierResponseContent::Steered,
                        attachments: vec![],
                        ..Default::default()
                    })
                    .await;
            }
        }
        for skipped in taken.into_iter().flatten() {
            tracing::debug!(agent_id = %session.0, turn = ?skipped.turn.id, "a waiting message was cancelled before the turn could read it");
        }
        (parts, brought_image)
    }

    #[allow(clippy::too_many_arguments)]
    async fn prompt_with(
        &self,
        model: &VizierModel,
        snapshot: &Arc<VizierTools>,
        message: Message,
        history: Vec<Message>,
        turn_depth: usize,
        hooks: Option<Arc<VizierSessionHooks>>,
        _is_subagent: bool,
        ctx: &ToolContext,
        mut steps: Option<&mut StepRecorder>,
        progress: Vec<Message>,
        steer: Option<&crate::agents::steer::SteerInbox>,
        // What the client said about itself, as the model was last told.
        mut client_told: Vec<String>,
    ) -> std::result::Result<
        (
            String,
            VizierResponseStats,
            Vec<VizierAttachment>,
            Vec<Message>,
        ),
        (anyhow::Error, Vec<Message>),
    > {
        // Every return but the answered one drops this, marking the turn's answered rounds as
        // spent on a failed turn; an aborted task drops it too.
        let guard = model.guard();
        let mut history = history.clone();
        let mut full_history = history.clone();
        let mut turn_depth = turn_depth;
        let max_turn_depth = self.config.thinking_depth;
        let tools = snapshot
            .tools()
            .await
            .map_err(|e| (e, full_history.clone()))?;

        let output: String;

        let mut message = message;
        // The turn's own request, which a mid-turn checkpoint keeps ahead of the exchange in
        // progress.
        let request = message.clone();

        // Steps already taken (a resumed turn): the request and its progress go into the
        // record, and the last message of the progress is the one sent next.
        // A resumed turn whose last round already ended it is finished, not asked again.
        let mut resumed_end =
            ending_tool_in(&progress).map(|name| (name, text_of_last_reply(&progress)));
        if !progress.is_empty() {
            let mut progress = progress;
            history.push(message.clone());
            full_history.push(message.clone());
            if resumed_end.is_none() {
                message = progress.pop().expect("checked non-empty");
            }
            history.extend(progress.iter().cloned());
            full_history.extend(progress);
        }

        let start = Instant::now();
        let prompt_timeout = *self.config.prompt_timeout;

        let mut input_tokens: u64 = 0;
        let mut cached_input_tokens: u64 = 0;
        let mut total_cached_input_tokens: u64 = 0;
        let mut total_input_tokens: u64 = 0;
        let mut total_output_tokens: u64 = 0;
        let mut total_tokens: u64 = 0;
        let mut cache_creation_input_tokens: u64 = 0;
        let mut total_cache_creation_input_tokens: u64 = 0;
        let mut current_context_size: Option<u64> = None;

        let mut depth_exhausted = false;
        let mut ended_by_tool: Option<String> = None;

        let who = Who::from(ctx);
        // What the reply is written from, for hooks that want to see it.
        let mut sources: Vec<Source> = vec![];

        loop {
            if let Some((name, text)) = resumed_end.take() {
                output = text;
                ended_by_tool = Some(name);
                break;
            }
            turn_depth += 1;
            // Past the last tool-using step, one more completion answers with what the turn
            // found, instead of the turn failing and losing it (#48).
            let wrapping_up = max_turn_depth > 0 && turn_depth > max_turn_depth;
            if wrapping_up {
                message = with_wrap_up_note(message, max_turn_depth);
            }

            // Check prompt timeout
            if start.elapsed() > prompt_timeout {
                return Err(fail_turn(
                    anyhow::anyhow!(VizierError(format!(
                        "prompt timed out after {:?}",
                        prompt_timeout
                    ))),
                    full_history,
                    Some(message),
                    vec![],
                ));
            }

            // The model gets the narrowed view; `full_history` keeps the full record,
            // which is what storage and the WebUI are served from.
            let (completion, pruned) =
                pruned_completion_request(&history, &message, &tools, wrapping_up);
            // The span ends with the last request's numbers: pruning is one-way, so that is
            // the turn's state.
            tracing::Span::current()
                .record("vizier.prune.outputs", pruned.pruned as u64)
                .record("vizier.prune.tokens_removed", pruned.tokens_removed);
            let scope = UsageScope::turn(Some(ctx.session.clone()), guard.turn(), turn_depth as u32);
            model.set_last_context_size(current_context_size);
            let mark = model.candidate_index();
            // The wrap-up is left to finish: a message waiting for it runs as its own turn.
            let response = tokio::select! {
                biased;
                _ = urgent(steer.filter(|_| !wrapping_up)) => None,
                response = model.complete_until(completion, Some(start + prompt_timeout), &scope) => Some(response),
            };
            let Some(response) = response else {
                // Nothing of the dropped attempt was shown: read the message and ask again.
                if let Some(inbox) = steer {
                    let (arrived, brought_image) = self
                        .read_steered(inbox, ctx, &mut client_told)
                        .await;
                    if brought_image && model.move_for_images() {
                        strip_foreign_reasoning(&mut history);
                        if let Some(recorder) = steps.as_deref_mut() {
                            recorder.set_writer(model.model_ref());
                        }
                    }
                    if !arrived.is_empty() {
                        history.push(message.clone());
                        full_history.push(message.clone());
                        message = Message::User(arrived);
                    }
                }
                turn_depth -= 1;
                continue;
            };
            let response = response
                .map_err(|e| fail_turn(e, full_history.clone(), Some(message.clone()), vec![]))?;
            if model.moved_since(mark) {
                strip_foreign_reasoning(&mut history);
                if let Some(recorder) = steps.as_deref_mut() {
                    recorder.set_writer(model.model_ref());
                }
            }
            let (choices, usage) = (response.content, response.usage);
            let choices = if wrapping_up {
                answer_without_tool_calls(choices)
            } else {
                choices
            };

            tracing::debug!(
                turn_depth = turn_depth,
                input_tokens = usage.input_tokens,
                output_tokens = usage.output_tokens,
                cached_input_tokens = usage.cached_input_tokens,
                "LLM completion received"
            );

            history.push(message.clone());
            full_history.push(message.clone());

            let (choices, kept) = judged_words(&ctx.gate, &who, choices).await;
            history.push(Message::Assistant(choices.clone()));
            full_history.push(Message::Assistant(kept.clone()));

            // A reply with tool calls is a step of its own; a text-only final answer is
            // saved by `chat` as the `Response`.
            if let Some(recorder) = steps.as_deref_mut()
                && choices
                    .iter()
                    .any(|choice| matches!(choice, AssistantPart::ToolCall { .. }))
            {
                recorder
                    .record(&self.storage, &self.transport, &Message::Assistant(kept))
                    .await;
            }

            if turn_depth == 1 {
                input_tokens = usage.input_tokens;
                cached_input_tokens = usage.cached_input_tokens;
                cache_creation_input_tokens = usage.cache_creation_input_tokens;
            }

            total_input_tokens += usage.input_tokens;
            total_cached_input_tokens += usage.cached_input_tokens;
            total_cache_creation_input_tokens += usage.cache_creation_input_tokens;
            total_output_tokens += usage.output_tokens;
            total_tokens += usage.total_tokens;
            current_context_size = Some(usage.input_tokens);
            model.set_last_context_size(current_context_size);

            let (tool_calls, others): (Vec<_>, Vec<_>) = choices
                .iter()
                .partition(|choice| matches!(choice, AssistantPart::ToolCall { .. }));

            if tool_calls.is_empty() {
                let written = others
                    .iter()
                    .filter_map(|item| {
                        if let AssistantPart::Text(text) = item {
                            Some(text.to_string())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                // Before the handover below, which would carry the words on. A prompt without a
                // record is Vizier's own, such as a title, and no reply to anybody.
                output = match steps.is_some() {
                    true => judged_reply(&ctx.gate, &who, written.clone(), &sources).await,
                    false => written.clone(),
                };
                if output != written {
                    for history in [&mut history, &mut full_history] {
                        replace_last_words(history, &output);
                    }
                }
                depth_exhausted = wrapping_up;
                if wrapping_up {
                    tracing::info!(
                        thinking_depth = max_turn_depth,
                        "tool budget used up; answered with what the turn had"
                    );
                }

                // A final answer leaves no tool call waiting, so the checkpoint is safe here,
                // and it's what keeps the session's next turn small.
                self.maybe_checkpoint(
                    model,
                    true,
                    snapshot,
                    current_context_size,
                    &mut history,
                    &request,
                    None,
                    &hooks,
                    ctx,
                )
                .await;
                break;
            }

            let mut tool_responses: Vec<Message> = vec![];
            let mut pending_images: Vec<Part> = vec![];
            // Set when a script this round finished and a turn-ending function succeeded in
            // it: the round's results are the turn's last step.
            let mut round_ended_by: Option<String> = None;
            for (call_id, call_name, call_arguments) in tool_calls.iter().filter_map(|item| {
                if let AssistantPart::ToolCall {
                    id,
                    name,
                    arguments,
                    ..
                } = item
                {
                    Some((id, name, arguments))
                } else {
                    None
                }
            }) {
                let schema = tools.iter().find(|tool| tool.name == *call_name).map(|tool| &tool.parameters);
                let passed = ctx.gate.before_tool(&who, call_name, call_arguments.clone(), schema, false).await;
                let input = passed.as_ref().map_or_else(|_| call_arguments.clone(), |passed| passed.value.clone());
                let args = serde_json::to_string(&input).map_err(|e| {
                    fail_turn(e.into(), full_history.clone(), None, tool_responses.clone())
                })?;
                let (mut function_name, mut args) = (call_name.clone(), args);
                if let Some(hooks) = hooks.clone() {
                    (function_name, args) =
                        hooks.on_tool_call(function_name, args).await.map_err(|e| {
                            fail_turn(e, full_history.clone(), None, tool_responses.clone())
                        })?;
                }

                let tool_server = snapshot.clone();
                let mut ctx_clone = ctx.clone();
                ctx_clone.deadline = Some(tokio::time::Instant::now() + *self.config.tools.timeout);
                let handoff = steer.map(|_| crate::agents::handoff::Handoff::new()).unwrap_or_default();
                ctx_clone.handoff = handoff.clone();
                let traced_args = args.clone();
                // What this call's media calls are recorded under.
                let media = UsageScope::turn(Some(ctx.session.clone()), guard.turn(), turn_depth as u32)
                    .for_media(Some(call_id.to_string()));
                let asked_before = ctx.questions.asked();
                let call = traced_tool_call(
                    &function_name,
                    call_id,
                    &traced_args,
                    *self.config.tools.timeout,
                    Some(&ctx_clone.secret_redactor),
                    crate::agents::agent::model::usage::MEDIA_SCOPE.scope(media, async {
                        tool_server
                            .call(function_name.clone(), args, &ctx_clone)
                            .await
                    }),
                );
                // Checked first, so once a message is urgent the calls left in the round are
                // answered without running. A call that can go on in the background answers at
                // once with its handle; any other is dropped here.
                let images_before = ctx.loaded_images.lock().await.len();
                let outcome = match passed {
                    Err(denied) => Some(Ok(Ok(denied_response(&denied)))),
                    Ok(_) => {
                        let mut call = std::pin::pin!(call);
                        let outcome = tokio::select! {
                            biased;
                            _ = urgent(steer) => match handoff.request() {
                                true => Some(call.await),
                                false => None,
                            },
                            outcome = &mut call => Some(outcome),
                        };
                        match outcome {
                            Some(Ok(result)) => {
                                let result = judged_result(ctx, &who, &function_name, &input, result, images_before).await;
                                Some(Ok(Ok(result)))
                            }
                            other => other,
                        }
                    }
                };
                let interrupted = outcome.is_none();
                let mut tool_res = match outcome.unwrap_or_else(|| Ok(Ok(interrupted_response()))) {
                    // Answered like a failed call, so the model can work around it; the turn
                    // stays bounded by `prompt_timeout` and `thinking_depth` (#45).
                    Err(_elapsed) => {
                        tool_timeout_response(&function_name, *self.config.tools.timeout)
                    }
                    Ok(Err(err)) => VizierResponse {
                        timestamp: crate::time::now(),
                        content: VizierResponseContent::ToolResponse {
                            response: serde_json::Value::String(err.to_string()),
                        },
                        attachments: vec![],
                        ..Default::default()
                    },
                    Ok(Ok(s)) => s,
                };

                if let Some(hooks) = hooks.clone() {
                    tool_res = hooks.on_tool_response(tool_res).await.map_err(|e| {
                        fail_turn(e, full_history.clone(), None, tool_responses.clone())
                    })?;
                }

                // Store tool attachments in SessionFiles (except from read_image_file)
                if !tool_res.attachments.is_empty() && function_name != "read_image_file" {
                    let mut stored_files = vec![];
                    for attachment in &tool_res.attachments {
                        if let Some(name) = self.save_tool_file(ctx, attachment).await {
                            stored_files.push(name);
                        }
                    }
                    tool_res.attachments.clear();
                    if !stored_files.is_empty()
                        && let VizierResponseContent::ToolResponse { response } = &mut tool_res.content
                    {
                        note_stored_files(response, &stored_files);
                    }
                }

                if let VizierResponseContent::ToolResponse { response } = &tool_res.content
                    && let Some(name) = crate::sandbox::ExecutionReport::ending_call(response)
                {
                    round_ended_by = Some(name);
                }

                // A script that asked a question and then failed takes its questions with it: the
                // set must not stay answerable for a call the agent was told failed. The
                // turn then continues with the script's error, which is why this runs here rather
                // than in the tool.
                let failed = matches!(
                    &tool_res.content,
                    VizierResponseContent::ToolResponse { response }
                        if response.get("ok") == Some(&serde_json::Value::Bool(false))
                );
                // A cut-off call takes only the questions it asked itself.
                if (failed || (interrupted && ctx.questions.asked() != asked_before))
                    && let Some(set_id) = ctx.questions.asked()
                {
                    self.withdraw_question_set(ctx, &set_id).await;
                }
                // A call cut off while it waited on the person leaves its dialog open: nothing
                // is left to take the answer.
                if interrupted {
                    crate::questions::sensitive::abandon_session(
                        &self.storage,
                        &self.transport,
                        ctx.questions.service(),
                        &ctx.session,
                    )
                    .await;
                }

                let mut response_content = tool_res
                    .to_tool_result(call_id.clone(), self.deps.artifacts.as_ref())
                    .await
                    .map_err(|e| {
                        fail_turn(e, full_history.clone(), None, tool_responses.clone())
                    })?;
                // Saved the moment it exists, so the trail shows the call finished even if
                // the next one runs for minutes. The uid it is saved under goes on the
                // message, as replay puts it there, so pruning names the same id.
                if let Some(recorder) = steps.as_deref_mut() {
                    let uids = recorder
                        .record(&self.storage, &self.transport, &response_content)
                        .await;
                    if let Message::ToolResult { record, .. } = &mut response_content {
                        *record = uids.into_iter().next();
                    }
                }
                if ctx.gate.wants_sources()
                    && let VizierResponseContent::ToolResponse { response } = &tool_res.content
                {
                    sources.push(Source { tool: function_name.clone(), input, output: response.clone() });
                }
                tool_responses.push(response_content);
            }

            // Images the round's tools loaded go in separate user messages, since most
            // providers drop images from tool results.
            for attachment in ctx.loaded_images.lock().await.drain(..) {
                pending_images.push(
                    attachment
                        .to_part(self.deps.artifacts.as_ref())
                        .await
                        .map_err(|e| {
                            fail_turn(e, full_history.clone(), None, tool_responses.clone())
                        })?,
                );
            }

            if tool_responses.is_empty() {
                return Err(fail_turn(
                    anyhow::anyhow!("tool calls produced no responses"),
                    full_history,
                    None,
                    vec![],
                ));
            }

            if let Some(name) = round_ended_by {
                // No closing completion and no checkpoint: the results join the record and
                // the step's own text is the reply.
                history.extend(tool_responses.iter().cloned());
                full_history.extend(tool_responses);
                output = text_of(&choices);
                ended_by_tool = Some(name);
                break;
            }

            // Background work that finished while this round ran (detached scripts, spec 058;
            // subagent workers, spec 059): delivered now,
            // after the round's results and before the next completion, as one user message.
            // The claim is the exactly-once guard: a waiting wake-up poke then finds nothing.
            //
            // Messages the person sent while this round ran come right after it, in
            // the same user message, so the model reads everything that arrived before its next
            // step. The delivery is saved first and the messages after it, which is the order a
            // replay rebuilds (`history_entries_to_messages`).
            let mut arrived: Vec<Part> = vec![];
            if let Some(text) = self.deps.deliveries.claim(&ctx.session).await {
                let mut request = VizierRequest {
                    timestamp: crate::time::now(),
                    user: ctx.session.0.clone(),
                    content: VizierRequestContent::DetachedDelivery(text),
                    metadata: serde_json::json!({}),
                    ..Default::default()
                };
                if let Err(denied) = judge_message(&ctx.gate, &who, &mut request).await {
                    request.content = VizierRequestContent::DetachedDelivery(format!(
                        "[Background work finished] Its results are not shown here. {denied}"
                    ));
                }
                let text = request.to_prompt().unwrap_or_else(|_| request.content.to_string());
                if let Some(recorder) = steps.as_deref_mut() {
                    recorder
                        .record_entry(
                            &self.storage,
                            &self.transport,
                            SessionHistoryContent::Request(request),
                        )
                        .await;
                }
                arrived.push(Part::Text(text));
            }
            if let Some(inbox) = steer {
                let (steered, brought_image) = self
                    .read_steered(inbox, ctx, &mut client_told)
                    .await;
                arrived.extend(steered);
                if brought_image && model.move_for_images() {
                    strip_foreign_reasoning(&mut history);
                    if let Some(recorder) = steps.as_deref_mut() {
                        recorder.set_writer(model.model_ref());
                    }
                }
            }
            let delivery = (!arrived.is_empty()).then_some(Message::User(arrived));

            if let Some(delivery) = delivery {
                history.extend(tool_responses.iter().cloned());
                full_history.extend(tool_responses);
                for img in pending_images {
                    let img_msg = Message::User(vec![img]);
                    history.push(img_msg.clone());
                    full_history.push(img_msg);
                }
                message = delivery;
            } else if pending_images.is_empty() {
                // Every result but the last joins the history now; the last is the message
                // the next completion carries.
                message = tool_responses.pop().expect("checked non-empty");
                history.extend(tool_responses.iter().cloned());
                full_history.extend(tool_responses);
            } else {
                history.extend(tool_responses.iter().cloned());
                full_history.extend(tool_responses);

                // Each image as a separate user message: most providers drop images from
                // tool results.
                for img in pending_images {
                    let img_msg = Message::User(vec![img]);
                    history.push(img_msg.clone());
                    full_history.push(img_msg);
                }

                // Continue loop with next model call
                message = Message::User(vec![Part::Text(
                    "[Images loaded into context. Continue processing.]".into(),
                )]);
            }

            // Only now, with every tool call of the reply answered: checkpointing between the
            // completion and its tool results dropped the calls the results answer (#63).
            let checkpointed = self
                .maybe_checkpoint(
                    model,
                    false,
                    snapshot,
                    current_context_size,
                    &mut history,
                    &request,
                    Some(&message),
                    &hooks,
                    ctx,
                )
                .await;
            if checkpointed {
                current_context_size = None;
                model.set_last_context_size(None);
            }
        }

        let attachments = ctx.pending_attachments.lock().await.drain(..).collect();

        guard.succeeded();
        let totals = model.current_totals();
        Ok((
            output,
            VizierResponseStats {
                total_tokens,
                total_cached_input_tokens: totals.cached,
                total_input_tokens: totals.input,
                total_output_tokens: totals.output,
                input_tokens,
                cached_input_tokens,
                duration: start.elapsed(),
                cache_creation_input_tokens,
                total_cache_creation_input_tokens: totals.cache_write,
                current_context_size,
                context_window: model.context_window(),
                depth_exhausted,
                ended_by_tool,
                provider: Some(model.info().provider.clone()),
                model: Some(model.info().model.clone()),
                route: model.route_info(),
                also_used: model.also_used(),
            },
            attachments,
            full_history,
        ))
    }


    /// Put the words of a voice message into the request, unless they are there already or nobody
    /// here can listen.
    async fn write_out(&self, req: &mut VizierRequest) {
        let Some(stt) = &self.stt else { return };
        let (VizierRequestContent::AudioChat(audio, words @ None) | VizierRequestContent::AudioPrompt(audio, words @ None)) =
            &mut req.content
        else {
            return;
        };
        let language = self.config.tools.stt.settings.language.as_deref();
        let text = match self.files.resolve(audio).await {
            Err(e) => {
                tracing::error!("failed to load voice message for transcription: {}", e);
                "[Voice message - could not be loaded]".to_string()
            }
            Ok((_, bytes)) => {
                let scope = crate::agents::agent::model::usage::media_scope();
                match stt.transcribe(&bytes, &audio.filename, language, &scope).await {
                    Ok(text) if !text.is_empty() => text,
                    Ok(_) => "[Voice message]".to_string(),
                    Err(e) => {
                        tracing::error!("STT transcription failed: {}", e);
                        "[Voice message - transcription failed]".to_string()
                    }
                }
            }
        };
        *words = Some(text);
    }

    /// Send a request that is about to start a turn through the hooks on messages. `Some` when
    /// it must not reach the agent. One that is taken up again after a restart is judged again:
    /// what is kept of it until its turn ends is the message as it came.
    pub(crate) async fn judge_request(&self, session: &VizierSession, req: &mut VizierRequest) -> Result<Option<Denied>> {
        let tools = self.current_tools().await?;
        let gate = &tools.integrations.gate;
        if !gate.asks_at(Point::Message) {
            return Ok(None);
        }
        let scope = UsageScope::media(Some(session.clone()));
        crate::agents::agent::model::usage::MEDIA_SCOPE.scope(scope, self.write_out(req)).await;
        let who = Who {
            session: session.clone(),
            asker: crate::agents::asker::Asker::from_request(req),
            redactor: tools.integrations.redactor(),
            leaves_no_record: false,
        };
        Ok(judge_message(gate, &who, req).await.err())
    }

    /// Tell the sender of a message that waited for this turn why the agent won't read it, and
    /// settle its row, so that it isn't run as a turn of its own either.
    async fn refuse_steered(&self, session: &VizierSession, item: crate::agents::steer::Queued, denied: &Denied) {
        if let Some(id) = item.turn.id
            && let Err(e) = self.storage.finish_turn(id, None).await
        {
            tracing::warn!(agent_id = %session.0, "could not settle a message that was denied: {e}");
        }
        let response = VizierResponse {
            timestamp: crate::time::now(),
            content: VizierResponseContent::Error { kind: ErrorKind::Denied, message: denied.for_sender() },
            ..Default::default()
        };
        self.save_history_or_log(session, SessionHistoryContent::Response(response.clone())).await;
        if let Some(tx) = item.response_tx {
            let _ = tx.send_async(response).await;
        }
    }

    /// Take a set away and tell whoever is watching, when the script that asked it failed.
    /// Best effort: a failure here is logged and
    /// changes nothing about the turn, which is already continuing with the script's error.
    async fn withdraw_question_set(&self, ctx: &ToolContext, set_id: &str) {
        use crate::storage::question::QuestionStorage;

        match self.storage.withdraw_question_set(set_id).await {
            Ok(true) => {
                self.transport
                    .publish_session_event(crate::transport::SessionEvent {
                        session: ctx.session.clone(),
                        frame: crate::transport::SessionFrame::QuestionSet {
                            set_id: set_id.to_string(),
                            state: crate::questions::model::QuestionState::Withdrawn,
                            answers: None,
                            answerer: None,
                        },
                    });
                crate::questions::home_changed(&self.transport, &ctx.session);
            }
            Ok(false) => {}
            Err(e) => tracing::warn!(
                set_id,
                "could not withdraw a question set whose script failed: {e}"
            ),
        }
    }

    /// Compact the turn's context once the last completion used `checkpoint_threshold` of the
    /// window: generate a handover, save it as the session's checkpoint, and rebuild `history`
    /// as system prompts, handover, the turn's `request` and the exchange in progress (from the
    /// last assistant message on). `next` is the message about to be sent, if any; the handover
    /// covers it too.
    ///
    /// Called only where no tool call is waiting for its result, so the rebuilt history never
    /// starts a tool exchange halfway (#63). If the handover can't be generated the turn carries
    /// on with its full context and tries again after the next completion (#47).
    #[allow(clippy::too_many_arguments)]
    async fn maybe_checkpoint(
        &self,
        model: &VizierModel,
        end_of_reply: bool,
        tools: &VizierTools,
        context_size: Option<u64>,
        history: &mut Vec<Message>,
        request: &Message,
        next: Option<&Message>,
        hooks: &Option<Arc<VizierSessionHooks>>,
        ctx: &ToolContext,
    ) -> bool {
        let (Some(ctx_size), Some(ctx_window)) = (context_size, model.checkpoint_window(end_of_reply)) else {
            return false;
        };
        let usage_ratio = ctx_size as f64 / ctx_window as f64;
        if usage_ratio < self.config.checkpoint_threshold {
            return false;
        }
        tracing::info!(
            "Context window usage at {:.1}% ({} / {} tokens), creating checkpoint",
            usage_ratio * 100.0,
            ctx_size,
            ctx_window
        );

        // No digest: the turn's request already carries it in its context block.
        let mut summarised = history.clone();
        summarised.extend(next.cloned());
        let handover = match generate_handover_with_model(
            model,
            &summarised,
            None,
            &UsageScope::handover(Some(ctx.session.clone())),
        )
        .await
        {
            Ok(handover) => handover,
            Err(e) => {
                tracing::warn!(
                    "checkpoint handover failed, continuing without compacting: {}",
                    e
                );
                return false;
            }
        };

        if let Err(e) = self
            .save_checkpoint(ctx.session.clone(), handover.clone())
            .await
        {
            tracing::error!("Failed to save checkpoint: {}", e);
        }

        if let Some(hooks) = hooks
            && let Err(e) = hooks.on_handover(handover.clone()).await
        {
            tracing::error!("Failed to notify hooks about handover: {}", e);
        }
        if let Some(handover) = &handover {
            ctx.gate.handover(&Who::from(ctx), handover);
        }

        let in_progress = history
            .iter()
            .rposition(|m| matches!(m, Message::Assistant(_)))
            .map(|at| history.split_off(at))
            .unwrap_or_default();

        history.clear();
        history.extend(
            self.prepare_system_prompts(
                &turn_categories(&tools.categories, &tools.router, ctx),
                &ctx.session,
            )
            .await,
        );
        if let Some(ref msg) = handover {
            history.push(Message::system(format!(
                "# Conversation Context (Previous Checkpoint)\n\
                 The following is a summary of the conversation before this session was checkpointed.\n\n{}",
                msg
            )));
        }
        history.push(request.clone());
        history.extend(in_progress);
        true
    }

    /// Save one tool attachment as a session file of the turn's conversation; answers the name
    /// it was stored under. A client tool's file is an upload already, so it is recorded under
    /// its own id instead of being copied.
    async fn save_tool_file(
        &self,
        ctx: &ToolContext,
        attachment: &VizierAttachment,
    ) -> Option<String> {
        let (file_id, size) = match ctx.client.as_ref().and_then(|client| client.handed(attachment))
        {
            Some(file) => (file.file_id, file.size),
            None => {
                let record = self.files.adopt(attachment).await.ok()?;
                (record.id, record.size)
            }
        };
        let mime_type = get_mime_type(&attachment.filename);
        let saved = self
            .storage
            .add_session_file(&ctx.session, &attachment.filename, &mime_type, size, &file_id)
            .await
            .ok()?;
        Some(saved.filename)
    }

    /// Store one attachment of the request as a session file, keeping any other file of that
    /// name; answers the name it was stored under.
    async fn store_session_file(
        &self,
        session: &VizierSession,
        attachment: &VizierAttachment,
    ) -> Result<String> {
        // A file the conversation already holds (one an app's page added and then sent, spec
        // 072) is that file: it is not stored a second time.
        if let VizierAttachmentContent::Local(url) = &attachment.content
            && let Some(id) = url.strip_prefix("/api/v1/files/")
            && let Some(held) = self
                .storage
                .list_session_files(session)
                .await
                .map_err(|e| anyhow::anyhow!(e))?
                .into_iter()
                .find(|file| file.file_id == id)
        {
            return Ok(held.filename);
        }
        let file_record = self.files.adopt(attachment).await?;
        let mime_type = get_mime_type(&attachment.filename);
        let saved = self
            .storage
            .add_session_file(
                session,
                &attachment.filename,
                &mime_type,
                file_record.size,
                &file_record.id,
            )
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
        Ok(saved.filename)
    }

    /// The history uid of the saved `Request` a journaled turn is working on.
    async fn pending_request_uid(&self, turn_id: Option<i64>) -> Option<String> {
        let id = turn_id?;
        self.storage
            .pending_turns(&self.agent_id)
            .await
            .ok()?
            .into_iter()
            .find(|turn| turn.id == id)?
            .request_uid
    }

    /// Save a history entry without letting a failure end the turn (#47): retried briefly
    /// while sqlite is busy, then logged. The entry's uid when it was saved.
    async fn save_history_or_log(
        &self,
        session: &VizierSession,
        content: SessionHistoryContent,
    ) -> Option<String> {
        match crate::storage::history::save_with_busy_retry(&self.storage, session, content).await {
            Ok(uid) => Some(uid),
            Err(e) => {
                tracing::error!(
                    agent_id = %session.0,
                    "failed to save session history, the turn continues without it: {e}"
                );
                None
            }
        }
    }

    async fn save_checkpoint(
        &self,
        session: VizierSession,
        handover: Option<String>,
    ) -> Result<()> {
        self.storage
            .save_checkpoint(session.clone(), handover)
            .await?;
        self.learn_from_checkpoint(&session).await;
        Ok(())
    }

    /// `reactions` is the digest list for the history being summarised, so feedback survives
    /// the checkpoint and reaches the dream cycle, which extracts from the handover.
    pub async fn generate_handover_message(
        &self,
        history: &[Message],
        reactions: Option<&str>,
        ctx: &ToolContext,
    ) -> Result<Option<String>> {
        let scope = UsageScope::handover(Some(ctx.session.clone()));
        let model = self.model_for(AgentActivity::Chat).await?;
        generate_handover_with_model(&model, history, reactions, &scope).await
    }

    /// `entries` as the agent's chat model of the moment is sent them.
    pub async fn replay(&self, entries: &[SessionHistory]) -> Vec<Message> {
        let choice = self.config.choice_for(AgentActivity::Chat);
        match self.model_of(&choice, ForWhom::Owner).await {
            Ok(model) => model.replay(entries),
            Err(_) => self.model.replay(entries),
        }
    }

    pub fn skills(&self) -> &VizierSkills {
        &self.skills
    }

    pub async fn recommend_skills(&self, query: &str) -> Result<Vec<Skill>> {
        self.skills.recommend_skills(query, 5, 0.4).await
    }

    pub async fn dream_chat(
        &self,
        req: VizierRequest,
        session: VizierSession,
        hooks: Option<Arc<VizierSessionHooks>>,
        deps: &VizierDependencies,
    ) -> Result<VizierResponse> {
        let span = self.invoke_agent_span(&req, &session, true);
        self.dream_turn(req, session, hooks, deps)
            .instrument(span)
            .await
    }

    async fn dream_turn(
        &self,
        req: VizierRequest,
        session: VizierSession,
        hooks: Option<Arc<VizierSessionHooks>>,
        deps: &VizierDependencies,
    ) -> Result<VizierResponse> {
        let model = self.model_for(AgentActivity::Learning).await?;

        let snapshot = self.current_tools().await?;
        // A dream is in code mode like any turn: the model is offered the sandbox tools, and its
        // scripts reach only the dream toolset (`turn_catalogue` filters on `in_dream`).
        let tools = snapshot.tools().await?;

        let mut req = req;
        if let Some(hooks) = hooks.clone() {
            req = hooks.on_request(req).await?;
        }

        // The chats whose entries this turn reviews: the only sessions it may read files from or
        // promote from.
        let dream_sources: Vec<VizierSession> = req
            .metadata
            .get("source_session_data")
            .cloned()
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default();

        // The cycle a dream-made custom tool is authored by.
        let dream_cycle = Some(
            req.metadata
                .get("dream_cycle_id")
                .and_then(|value| value.as_str())
                .unwrap_or("unknown")
                .to_string(),
        );

        let ctx = ToolContext {
            handoff: Default::default(),
            direct_message: None,
            gate: snapshot.integrations.gate.clone(),
            loaded_images: Default::default(),
            client: None,
            questions: crate::questions::QuestionsHandle::new(deps.questions.clone()),
            interactive: false,
            asker: Default::default(),
            session,
            pending_attachments: Arc::new(Mutex::new(vec![])),
            hooks: hooks.clone(),
            background_depth: 0,
            subagent_depth: 0,
            consultation_chain: vec![],
            deadline: None,
            run_choice: Some(model.choice().clone()),
            dream_sources,
            secret_redactor: snapshot.integrations.redactor(),
            detached: false,
            parent_detached_id: None,
            custom: crate::custom_tools::CustomTurn {
                dream_cycle,
                ..Default::default()
            },
        };

        // Prepare system prompts (same as chat), listing only the categories the dream's scripts
        // can reach.
        let mut history = self
            .prepare_system_prompts(
                &turn_categories(&snapshot.categories, &snapshot.router, &ctx),
                &ctx.session,
            )
            .await;

        let (output, stats) = self
            .unattended_prompt(
                &snapshot,
                &model,
                with_context(
                    req.to_message(self.deps.artifacts.as_ref()).await?,
                    context_md(&[], &[], None, None),
                ),
                history,
                tools,
                hooks.clone(),
                deps,
                &ctx,
                false,
            )
            .await?;

        let mut response = VizierResponse {
            timestamp: crate::time::now(),
            content: VizierResponseContent::Message {
                content: output,
                stats: Some(stats),
            },
            attachments: vec![],
            ..Default::default()
        };
        response = self.maybe_audio_reply(response, &req).await;
        if let Some(hooks) = hooks.clone() {
            response = hooks.on_response(response).await?;
        }

        Ok(response)
    }

    /// The tool loop of a turn nobody is waiting on: a dream's, or a reflection's. `pruned`
    /// prunes old tool outputs as the chat's turns do.
    #[allow(clippy::too_many_arguments)]
    async fn unattended_prompt(
        &self,
        snapshot: &VizierTools,
        model: &VizierModel,
        message: Message,
        history: Vec<Message>,
        tools: Vec<ToolDefinition>,
        hooks: Option<Arc<VizierSessionHooks>>,
        deps: &VizierDependencies,
        ctx: &ToolContext,
        pruned: bool,
    ) -> Result<(String, VizierResponseStats)> {
        // As in `prompt_with`: a pass that errors or times out leaves its rounds failed.
        let guard = model.guard();
        let turn = guard.turn().clone();
        let outcome = timeout(*self.config.prompt_timeout, async {
            let mut history = history.clone();
            let mut turn_depth = 0;
            let max_turn_depth = self.config.thinking_depth;
            let tools = tools.clone();

            let output: String;
            let mut message = message;
            let start = Instant::now();

            let mut input_tokens: u64 = 0;
            let mut cached_input_tokens: u64 = 0;
            let mut total_cached_input_tokens: u64 = 0;
            let mut total_input_tokens: u64 = 0;
            let mut total_output_tokens: u64 = 0;
            let mut total_tokens: u64 = 0;
            let mut cache_creation_input_tokens: u64 = 0;
            let mut total_cache_creation_input_tokens: u64 = 0;
            let mut current_context_size: Option<u64> = None;

            let mut depth_exhausted = false;

            let who = Who::from(ctx);
            let mut sources: Vec<Source> = vec![];

            loop {
                turn_depth += 1;
                // As in `prompt`: it answers with what it has rather than failing (#48).
                let wrapping_up = max_turn_depth > 0 && turn_depth > max_turn_depth;
                if wrapping_up {
                    message = with_wrap_up_note(message, max_turn_depth);
                }

                let request = if pruned {
                    pruned_completion_request(&history, &message, &tools, wrapping_up).0
                } else {
                    completion_request(&history, &message, &tools, wrapping_up)
                };
                model.set_last_context_size(current_context_size);
                let mark = model.candidate_index();
                let response = model
                    .complete_until(
                        request,
                        Some(start + *self.config.prompt_timeout),
                        &UsageScope::turn(Some(ctx.session.clone()), &turn, turn_depth as u32),
                    )
                    .await?;
                if model.moved_since(mark) {
                    strip_foreign_reasoning(&mut history);
                }
                let usage = response.usage;
                let choices = if wrapping_up {
                    answer_without_tool_calls(response.content)
                } else {
                    response.content
                };

                history.push(message);

                history.push(Message::Assistant(choices.clone()));

                if turn_depth == 1 {
                    input_tokens = usage.input_tokens;
                    cached_input_tokens = usage.cached_input_tokens;
                    cache_creation_input_tokens = usage.cache_creation_input_tokens;
                }

                total_input_tokens += usage.input_tokens;
                total_cached_input_tokens += usage.cached_input_tokens;
                total_cache_creation_input_tokens += usage.cache_creation_input_tokens;
                total_output_tokens += usage.output_tokens;
                total_tokens += usage.total_tokens;
                current_context_size = Some(usage.input_tokens);
                model.set_last_context_size(current_context_size);

                let (tool_calls, others): (Vec<_>, Vec<_>) = choices
                    .iter()
                    .partition(|choice| matches!(choice, AssistantPart::ToolCall { .. }));

                if tool_calls.is_empty() {
                    let written = others
                        .iter()
                        .filter_map(|item| {
                            if let AssistantPart::Text(text) = item {
                                Some(text.to_string())
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    output = judged_reply(&ctx.gate, &who, written, &sources).await;
                    depth_exhausted = wrapping_up;

                    break;
                }

                let mut tool_responses: Vec<Message> = vec![];
                let mut pending_attachments: Vec<Part> = vec![];
                for (call_id, call_name, call_arguments) in tool_calls.iter().filter_map(|item| {
                    if let AssistantPart::ToolCall {
                        id,
                        name,
                        arguments,
                        ..
                    } = item
                    {
                        Some((id, name, arguments))
                    } else {
                        None
                    }
                }) {
                    let schema = tools.iter().find(|tool| tool.name == *call_name).map(|tool| &tool.parameters);
                    let passed = ctx.gate.before_tool(&who, call_name, call_arguments.clone(), schema, false).await;
                    let input = passed.as_ref().map_or_else(|_| call_arguments.clone(), |passed| passed.value.clone());
                    let (mut function_name, mut args) =
                        (call_name.clone(), serde_json::to_string(&input)?);
                    if let Some(hooks) = hooks.clone() {
                        (function_name, args) = hooks.on_tool_call(function_name, args).await?;
                    }

                    // The sandbox tools, as in chat; scripts reach the pass's own toolset only.
                    let mut ctx_clone = ctx.clone();
                    ctx_clone.deadline =
                        Some(tokio::time::Instant::now() + *self.config.tools.timeout);
                    let traced_args = args.clone();
                    let images_before = ctx.loaded_images.lock().await.len();
                    let call = traced_tool_call(
                        &function_name,
                        call_id,
                        &traced_args,
                        *self.config.tools.timeout,
                        Some(&ctx_clone.secret_redactor),
                        async {
                            snapshot
                                .call(function_name.clone(), args, &ctx_clone)
                                .await
                        },
                    );
                    let outcome = match passed {
                        Err(denied) => Ok(Ok(denied_response(&denied))),
                        Ok(_) => match call.await {
                            Ok(result) => {
                                Ok(Ok(judged_result(ctx, &who, &function_name, &input, result, images_before).await))
                            }
                            late => late,
                        },
                    };
                    let mut tool_res = match outcome {
                        Err(_elapsed) => {
                            tool_timeout_response(&function_name, *self.config.tools.timeout)
                        }
                        Ok(Err(err)) => VizierResponse {
                            timestamp: crate::time::now(),
                            content: VizierResponseContent::ToolResponse {
                                response: serde_json::Value::String(err.to_string()),
                            },
                            attachments: vec![],
                            ..Default::default()
                        },
                        Ok(Ok(s)) => s,
                    };

                    if let Some(hooks) = hooks.clone() {
                        tool_res = hooks.on_tool_response(tool_res).await?;
                    }

                    // Store tool attachments in SessionFiles (except from read_image_file)
                    if !tool_res.attachments.is_empty() && function_name != "read_image_file" {
                        let mut stored_files = vec![];
                        for attachment in &tool_res.attachments {
                            if let Some(name) = self.save_tool_file(ctx, attachment).await {
                                stored_files.push(name);
                            }
                        }
                        tool_res.attachments.clear();
                        if !stored_files.is_empty()
                            && let VizierResponseContent::ToolResponse { response } = &mut tool_res.content
                        {
                            note_stored_files(response, &stored_files);
                        }
                    }

                    if ctx.gate.wants_sources()
                        && let VizierResponseContent::ToolResponse { response } = &tool_res.content
                    {
                        sources.push(Source { tool: function_name.clone(), input, output: response.clone() });
                    }
                    tool_responses.push(
                        tool_res
                            .to_tool_result(call_id.clone(), self.deps.artifacts.as_ref())
                            .await?,
                    );
                }

                for attachment in ctx.loaded_images.lock().await.drain(..) {
                    pending_attachments.push(
                        attachment.to_part(self.deps.artifacts.as_ref()).await?,
                    );
                }

                if tool_responses.is_empty() {
                    anyhow::bail!("tool calls produced no responses");
                }

                if pending_attachments.is_empty() {
                    message = tool_responses.pop().expect("checked non-empty");
                    history.extend(tool_responses);
                } else {
                    history.extend(tool_responses);

                    // Push each image as a separate user message
                    for img in pending_attachments {
                        history.push(Message::User(vec![img]));
                    }

                    // Continue loop with next model call
                    message = Message::User(vec![Part::Text(
                        "[Attachment(s) loaded into context. Continue processing.]".into(),
                    )]);
                }
            }

                let totals = model.current_totals();
                Ok((
                output,
                VizierResponseStats {
                    total_tokens,
                    total_cached_input_tokens: totals.cached,
                    total_input_tokens: totals.input,
                    total_output_tokens: totals.output,
                    input_tokens,
                    cached_input_tokens,
                    duration: start.elapsed(),
                    cache_creation_input_tokens,
                    total_cache_creation_input_tokens: totals.cache_write,
                    current_context_size,
                    context_window: model.context_window(),
                    depth_exhausted,
                    ended_by_tool: None,
                    provider: Some(model.info().provider.clone()),
                    model: Some(model.info().model.clone()),
                    route: model.route_info(),
                    also_used: model.also_used(),
                },
            ))
        })
        .await?;
        if outcome.is_ok() {
            guard.succeeded();
        }
        outcome
    }
}

/// Send what `request` says through the hooks on messages. It is changed in place.
pub(crate) async fn judge_message(gate: &Gate, who: &Who, request: &mut VizierRequest) -> std::result::Result<(), Denied> {
    let kind = match &request.content {
        VizierRequestContent::Chat(_)
        | VizierRequestContent::Prompt(_)
        | VizierRequestContent::SilentRead(_)
        | VizierRequestContent::AudioChat(..)
        | VizierRequestContent::AudioPrompt(..)
        | VizierRequestContent::ClientEvent(_)
        | VizierRequestContent::Btw(_)
        | VizierRequestContent::QuestionAnswer(_) => MessageKind::Chat,
        VizierRequestContent::Unattended(_) if request.trigger.is_some() => MessageKind::Event,
        VizierRequestContent::Unattended(_)
        | VizierRequestContent::SubagentTask(_)
        | VizierRequestContent::SubagentReply(_)
        | VizierRequestContent::Woken(_)
        | VizierRequestContent::AppScheduled(_) => MessageKind::Task,
        VizierRequestContent::DetachedDelivery(_) => MessageKind::Delivery,
        // Read from old history only, or no words for a model.
        VizierRequestContent::BackgroundReport(_) | VizierRequestContent::Command(_) => return Ok(()),
    };
    let spoken = match &request.content {
        VizierRequestContent::AudioChat(audio, _) | VizierRequestContent::AudioPrompt(audio, _) => Some(audio),
        _ => None,
    };
    let files = spoken.into_iter().chain(&request.attachments).enumerate().map(|(at, file)| {
        serde_json::json!({ "id": (at + 1).to_string(), "name": file.filename, "type": get_mime_type(&file.filename) })
    });
    let passed = gate.message(who, kind, &request.content.to_string(), files.collect()).await?;
    if !passed.changed.is_empty() {
        request.content.set_words(passed.value);
    }
    Ok(())
}

/// What the model wrote, as it goes on with it and as it is kept. Beside tool calls its words are
/// judged here; a final reply is judged as a whole, by [`judged_reply`].
async fn judged_words(gate: &Gate, who: &Who, choices: Vec<AssistantPart>) -> (Vec<AssistantPart>, Vec<AssistantPart>) {
    if !gate.asks_at(Point::Reply) {
        return (choices.clone(), choices);
    }
    let narrates = choices.iter().any(|choice| matches!(choice, AssistantPart::ToolCall { .. }));
    let (mut goes_on, mut kept) = (vec![], vec![]);
    for choice in choices {
        match choice {
            AssistantPart::Text(text) if narrates && !text.trim().is_empty() => {
                let text = match gate.reply(who, ReplyKind::Narration, &text, &[]).await {
                    Ok(passed) => passed.value,
                    Err(denied) => denied.for_reader(),
                };
                goes_on.push(AssistantPart::Text(text.clone()));
                kept.push(AssistantPart::Text(text));
            }
            AssistantPart::Reasoning { ref text, .. } if !text.trim().is_empty() => {
                match gate.reply(who, ReplyKind::Thought, text, &[]).await {
                    Ok(passed) if passed.changed.is_empty() => kept.push(choice.clone()),
                    Ok(passed) => kept.push(AssistantPart::Reasoning { text: passed.value, provider_data: None }),
                    Err(_) => {}
                }
                // Its provider takes the model's own thoughts back only as they were.
                goes_on.push(choice);
            }
            other => {
                goes_on.push(other.clone());
                kept.push(other);
            }
        }
    }
    (goes_on, kept)
}

/// A reply as it may be saved, shown and sent.
async fn judged_reply(gate: &Gate, who: &Who, text: String, sources: &[Source]) -> String {
    if text.trim().is_empty() {
        return text;
    }
    match gate.reply(who, ReplyKind::Final, &text, sources).await {
        Ok(passed) => passed.value,
        Err(denied) => denied.for_reader(),
    }
}

/// Put `text` in the place of the words of the last message.
fn replace_last_words(history: &mut [Message], text: &str) {
    if let Some(Message::Assistant(parts)) = history.last_mut() {
        parts.retain(|part| !matches!(part, AssistantPart::Text(_)));
        parts.push(AssistantPart::Text(text.to_string()));
    }
}

fn denied_response(denied: &Denied) -> VizierResponse {
    VizierResponse {
        timestamp: crate::time::now(),
        content: VizierResponseContent::ToolResponse { response: serde_json::Value::String(denied.to_string()) },
        ..Default::default()
    }
}

/// What a tool gave back, or why it failed, as the agent may read it. `images_before` is how many
/// pictures tools had loaded when it was called: those of a denied call go with it.
async fn judged_result(
    ctx: &ToolContext,
    who: &Who,
    tool: &str,
    input: &serde_json::Value,
    result: Result<VizierResponse>,
    images_before: usize,
) -> VizierResponse {
    let ok = result.is_ok();
    let mut response = result.unwrap_or_else(|err| VizierResponse {
        timestamp: crate::time::now(),
        content: VizierResponseContent::ToolResponse { response: serde_json::Value::String(err.to_string()) },
        ..Default::default()
    });
    let VizierResponseContent::ToolResponse { response: output } = &mut response.content else { return response };
    match ctx.gate.after_tool(who, tool, input, ok, std::mem::take(output), false).await {
        Ok(passed) => {
            *output = passed.value;
            response
        }
        Err(denied) => {
            ctx.loaded_images.lock().await.truncate(images_before);
            denied_response(&denied)
        }
    }
}

/// The model is not asked for a title or other extra work when a request carries no message.
fn route_message_text(req: &VizierRequest) -> Option<String> {
    let text = match &req.content {
        VizierRequestContent::Chat(text)
        | VizierRequestContent::Prompt(text)
        | VizierRequestContent::Unattended(text) => text.clone(),
        VizierRequestContent::AudioChat(_, Some(text))
        | VizierRequestContent::AudioPrompt(_, Some(text)) => text.clone(),
        VizierRequestContent::SubagentTask(brief) => brief.text.clone(),
        VizierRequestContent::SubagentReply(reply) => reply.text.clone(),
        VizierRequestContent::QuestionAnswer(answer) => answer.text.clone(),
        _ => return None,
    };
    (!text.trim().is_empty()).then_some(text)
}

fn attachment_is_image(attachment: &VizierAttachment) -> bool {
    get_mime_type(&attachment.filename).starts_with("image/")
}

fn has_image_attachments(req: &VizierRequest) -> bool {
    req.attachments.iter().any(attachment_is_image)
}

/// The texts before this message, the last reply's route and the chat's estimated tokens.
fn routing_history(
    session_history: &[SessionHistory],
    message: &str,
) -> (Vec<String>, Option<crate::schema::RouteInfo>, u64) {
    let mut texts: Vec<String> = Vec::new();
    let mut last_route = None;
    let mut last_context_size = None;
    for entry in session_history {
        match &entry.content {
            SessionHistoryContent::Request(req) => {
                if let Some(text) = route_message_text(req) {
                    texts.push(text);
                }
            }
            SessionHistoryContent::Response(response) => {
                let (content, stats) = match &response.content {
                    VizierResponseContent::Message { content, stats } => {
                        (Some(content.as_str()), stats.as_ref())
                    }
                    VizierResponseContent::AudioReply(_, content, stats) => {
                        (content.as_deref(), stats.as_ref())
                    }
                    _ => (None, None),
                };
                if let Some(text) = content
                    && !text.is_empty()
                {
                    texts.push(text.to_string());
                }
                if let Some(stats) = stats {
                    if stats.current_context_size.is_some() {
                        last_context_size = stats.current_context_size;
                    }
                    if stats.route.is_some() {
                        last_route = stats.route.clone();
                    }
                }
            }
            _ => {}
        }
    }
    let estimate = |parts: &[String]| crate::usage::record::estimate_tokens(parts);
    let new_tokens = estimate(&[message.to_string()]);
    let chat_tokens = match last_context_size {
        Some(previous) => previous.saturating_add(new_tokens),
        None => estimate(&texts).saturating_add(new_tokens),
    };
    (texts, last_route, chat_tokens)
}

/// The checkpoint handover as a system message.
/// Extracted from `chat_turn` so the side chat replays it without the wording drifting;
/// `chat_turn` and `VizierAgent::side_chat` share this one.
fn checkpoint_context(handover: String) -> Message {
    Message::system(format!(
        "# Conversation Context (Previous Checkpoint)\n\
         The following is a summary of the conversation before this session was checkpointed. \
         Use this to maintain context and continuity.\n\n{}",
        handover
    ))
}

/// The error a failed turn returns, with every record it has to keep.
///
/// `unsent` is the message the next model call would have carried — after a round of tool
/// calls, their results — which only reaches `full_history` once that call is made, so a
/// failure before it would otherwise lose them. Any tool call still unanswered after
/// `completed` is answered with the error, so the stored turn never ends on a tool call
/// with no result (issue #58).
/// `note` appended to a user message, after what the person sent.
/// What [`VizierAgent::admit_attachments`] did with a request's files.
struct AdmittedFiles {
    /// Every attached file's name, for labelling the session files once the request is saved.
    names: Vec<String>,
    /// The attachments history shows under the message (references only, never bytes).
    shown: Vec<VizierAttachment>,
    /// What the model is told about them, appended to the message's text.
    note: String,
}

fn with_note(message: Message, note: String) -> Message {
    match message {
        Message::User(mut content) => {
            content.push(Part::Text(note));
            Message::User(content)
        }
        other => other,
    }
}

/// One completion: the history and the message about to be sent, as the model sees them. A
/// wrap-up asks for text only (`tool_choice: none`); tools stay defined, since providers reject
/// a history holding tool calls when no tools are.
fn completion_request(
    history: &[Message],
    message: &Message,
    tools: &[ToolDefinition],
    answer_only: bool,
) -> CompletionRequest {
    request_from(messages_for_model(history), message, tools, answer_only)
}

/// [`completion_request`] with old tool outputs pruned from `history`. The current
/// `message` is the newest round, never pruned, so it is not walked. Every turn that can reach
/// `recall_history` uses this; the dream cycle, which cannot, uses [`completion_request`].
fn pruned_completion_request(
    history: &[Message],
    message: &Message,
    tools: &[ToolDefinition],
    answer_only: bool,
) -> (CompletionRequest, PruneStats) {
    let (messages, stats) = prune_for_model(&messages_for_model(history));
    (request_from(messages, message, tools, answer_only), stats)
}

fn request_from(
    mut messages: Vec<Message>,
    message: &Message,
    tools: &[ToolDefinition],
    answer_only: bool,
) -> CompletionRequest {
    messages.push(message_for_model(message));
    CompletionRequest {
        messages,
        tools: tools.to_vec(),
        tool_choice: answer_only.then_some(ToolChoice::None),
        max_tokens: None,
    }
}

/// The note a spoken turn is given.
///
/// FR-017 as decided on 2026-11-08: short by default, longer only when the question genuinely
/// needs it, and **the agent decides** — there is no user-facing switch, mode or setting. The
/// second sentence is the honest consequence the person accepted: the engine does not stream
/// tokens, so a long answer is silence first, then speech.
const SPOKEN_TURN_NOTE: &str = "This message came by speech in a live voice session, and your answer is read aloud as it is spoken. Answer for listening: keep it short and direct by default — a sentence or two — because a long answer is silence in the person's ear while you write it. If the question genuinely needs research or careful reasoning, take the time you need; the person is shown that you are thinking. Never ask them to pick a mode. They may not be looking at the screen: when you hand something to them, such as a sign-in in the browser, a question to answer or a window to share, say in words what you need from them in the same step as the tool call.";

/// The result a timed-out tool call hands the model. The call is abandoned, but whatever it
/// did before the deadline may already have happened.
/// Said when the wrap-up completion offered nothing to say.
const DEPTH_EXHAUSTED_FALLBACK: &str = "I ran out of steps for this turn before I could finish. Ask me to continue and I'll pick \
     up from here.";

/// `message` (normally the latest tool results) with a note that the turn's tool budget is
/// spent, so the wrap-up completion answers instead of reaching for another tool (#48).
/// The text parts of a reply, joined as a turn's answer is.
fn text_of(parts: &[AssistantPart]) -> String {
    parts
        .iter()
        .filter_map(|part| match part {
            AssistantPart::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text of the last assistant message among `messages`, empty if there is none.
fn text_of_last_reply(messages: &[Message]) -> String {
    messages
        .iter()
        .rev()
        .find_map(|message| match message {
            Message::Assistant(parts) => Some(text_of(parts)),
            _ => None,
        })
        .unwrap_or_default()
}

/// The turn-ending function whose result closes `messages`, if their trailing tool results are
/// a report of a script in which one succeeded. This is how a resumed turn knows its last
/// round already ended it.
fn ending_tool_in(messages: &[Message]) -> Option<String> {
    messages
        .iter()
        .rev()
        .map_while(|message| match message {
            Message::ToolResult { content, .. } => Some(content),
            _ => None,
        })
        .flatten()
        .filter_map(Part::text)
        .find_map(|text| {
            let report = serde_json::from_str::<serde_json::Value>(text).ok()?;
            crate::sandbox::ExecutionReport::ending_call(&report)
        })
}

fn with_wrap_up_note(message: Message, thinking_depth: usize) -> Message {
    let note = format!(
        "[You have used all {thinking_depth} tool steps for this turn, and no more tool calls \
         will run. Answer now with what you have. Say plainly what is still unfinished or \
         unverified, so the user can ask you to continue.]"
    );
    match message {
        Message::User(mut content) => {
            content.push(Part::Text(note));
            Message::User(content)
        }
        Message::ToolResult {
            call_id,
            mut content,
            record,
        } => {
            content.push(Part::Text(note));
            Message::ToolResult {
                call_id,
                content,
                record,
            }
        }
        other => other,
    }
}

/// The wrap-up completion as the turn keeps it: its text (and reasoning), never a tool call.
/// A call would never get a result, and a call without one breaks the next request on
/// providers that check the pairing (#63). Some providers ignore `tool_choice: none`, so a
/// reply may be nothing but calls; it then says the turn ran out of steps.
fn answer_without_tool_calls(choices: Vec<AssistantPart>) -> Vec<AssistantPart> {
    let mut kept: Vec<AssistantPart> = choices
        .into_iter()
        .filter(|choice| !matches!(choice, AssistantPart::ToolCall { .. }))
        .collect();
    let has_text = kept
        .iter()
        .any(|choice| matches!(choice, AssistantPart::Text(text) if !text.trim().is_empty()));
    if !has_text {
        kept.push(AssistantPart::Text(DEPTH_EXHAUSTED_FALLBACK.into()));
    }
    kept
}

/// Returns when a waiting message is to be read now; never, for a turn nothing steers.
async fn urgent(steer: Option<&crate::agents::steer::SteerInbox>) {
    match steer {
        Some(inbox) => inbox.urgent().await,
        None => std::future::pending().await,
    }
}

fn interrupted_response() -> VizierResponse {
    VizierResponse {
        timestamp: crate::time::now(),
        content: VizierResponseContent::ToolResponse {
            response: serde_json::Value::String(
                crate::agents::steps::StopReason::Interrupted.notice().into(),
            ),
        },
        attachments: vec![],
        ..Default::default()
    }
}

fn tool_timeout_response(function_name: &str, limit: std::time::Duration) -> VizierResponse {
    VizierResponse {
        timestamp: crate::time::now(),
        content: VizierResponseContent::ToolResponse {
            response: serde_json::Value::String(format!(
                "error: tool '{function_name}' timed out after {limit:?} and was abandoned; \
                 any effect it had before then may still have happened"
            )),
        },
        attachments: vec![],
        ..Default::default()
    }
}

fn fail_turn(
    err: anyhow::Error,
    mut full_history: Vec<Message>,
    unsent: Option<Message>,
    completed: Vec<Message>,
) -> (anyhow::Error, Vec<Message>) {
    full_history.extend(unsent);
    seal_tool_calls(&mut full_history, completed, &err.to_string());
    (err, full_history)
}

pub fn read_md_file(workspace: String, file: String) -> String {
    let path = build_path(&workspace, &[&file]);

    fs::read_to_string(path).unwrap()
}

/// The agent's self-management tools for the families it is granted now (none without a grant).
async fn self_management_tools(
    agent_id: &AgentId,
    deps: &VizierDependencies,
) -> anyhow::Result<crate::agents::tools::VizierToolSet> {
    let granted: Vec<_> = deps
        .storage
        .list_grants(agent_id)
        .await?
        .into_iter()
        .map(|grant| grant.family)
        .collect();
    Ok(crate::agents::tools::self_integrations::toolset(
        agent_id, deps, &granted,
    ))
}

fn tool_context(agent_id: &AgentId, deps: &VizierDependencies) -> AgentToolContext {
    AgentToolContext {
        agent_id: agent_id.clone(),
        storage: deps.storage.clone(),
        health: deps.integration_health.clone(),
        file_manager: deps.file_manager.clone(),
        deps: deps.clone(),
    }
}

pub async fn generate_handover_with_model(
    model: &VizierModel,
    history: &[Message],
    reactions: Option<&str>,
    scope: &UsageScope,
) -> Result<Option<String>> {
    // The pruned view: compaction triggers on its size, so the full one may not
    // fit the window the handover runs in.
    let (mut summary_history, _) = prune_for_model(&messages_for_model(history));

    if let Some(list) = reactions {
        summary_history.push(Message::user_text(format!(
            "Reactions people gave to your messages in this conversation (feedback, not messages):\n{list}"
        ))?);
    }

    summary_history.push(Message::user_text(
        "Analyze this conversation and extract key context for continuation. Include:\n\
         1. **Key Facts**: Important information, data, or discoveries\n\
         2. **Decisions Made**: Any choices, directions, or conclusions reached\n\
         3. **Current State**: What is being worked on right now\n\
         4. **Pending Tasks**: Incomplete work or next steps\n\
         5. **Constraints**: Any limitations, preferences, or requirements\n\
         6. **Feedback**: Reactions people gave to your messages and what they suggest about \
         what worked and what did not. Omit this item if there were no reactions.\n\n\
         Format as a concise structured summary. Be factual and precise.",
    )?);
    summary_history.push(Message::user_text(
        "Extract conversation context for checkpoint.",
    )?);

    let response = model
        .complete(
            CompletionRequest {
                messages: summary_history,
                ..Default::default()
            },
            scope,
        )
        .await?;

    let output = response
        .content
        .iter()
        .filter_map(|item| {
            if let AssistantPart::Text(text) = item {
                Some(text.to_string())
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    if output.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(output))
    }
}

/// Tell the model which tool attachments were saved to session files. Text
/// responses get a trailing note; structured ones (e.g. a Python execution
/// report) keep their content and gain a `session_files_added` field.
fn note_stored_files(response: &mut serde_json::Value, stored_files: &[String]) {
    match response {
        serde_json::Value::Object(map) => {
            map.insert(
                "session_files_added".into(),
                serde_json::json!(stored_files),
            );
        }
        other => {
            let notification = format!("\n\n[+{} to session files]", stored_files.join(", "));
            // A client tool may answer with a number or a list: keep it beside the note.
            let text = match &mut *other {
                serde_json::Value::String(text) => std::mem::take(text),
                serde_json::Value::Null => String::new(),
                value => value.to_string(),
            };
            *other = serde_json::Value::String(format!("{text}{notification}"));
        }
    }
}

#[cfg(test)]
mod wrap_up_tests {
    use super::*;

    fn call() -> AssistantPart {
        AssistantPart::ToolCall {
            id: "call-1".into(),
            name: "shell_exec".into(),
            arguments: serde_json::json!({"commands": "ls"}),
            provider_data: None,
        }
    }

    fn texts(choices: &[AssistantPart]) -> Vec<String> {
        choices
            .iter()
            .filter_map(|c| match c {
                AssistantPart::Text(t) => Some(t.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_note_follows_the_tool_results_in_the_same_message() {
        let results = Message::tool_result("call-1", "done");
        let Message::ToolResult { call_id, content, .. } = with_wrap_up_note(results, 3) else {
            panic!("still a tool result");
        };
        assert_eq!(call_id, "call-1");
        assert_eq!(content.len(), 2);
        assert_eq!(content[0], Part::Text("done".into()), "results stay first");
        assert!(content[1].text().unwrap().contains("all 3 tool steps"));
    }

    /// #48: a provider that ignores `tool_choice: none` may still call a tool; the call is
    /// dropped (it would never get a result, #63) and the text kept.
    #[test]
    fn a_wrap_up_keeps_its_text_and_drops_tool_calls() {
        let kept = answer_without_tool_calls(vec![
            AssistantPart::Text("Here's what I found.".into()),
            call(),
        ]);
        assert!(
            !kept
                .iter()
                .any(|c| matches!(c, AssistantPart::ToolCall { .. }))
        );
        assert_eq!(texts(&kept), vec!["Here's what I found."]);
    }

    #[test]
    fn a_wrap_up_with_nothing_to_say_says_it_ran_out_of_steps() {
        let kept = answer_without_tool_calls(vec![call()]);
        assert_eq!(texts(&kept), vec![DEPTH_EXHAUSTED_FALLBACK]);

        let blank = answer_without_tool_calls(vec![AssistantPart::Text("  ".into())]);
        assert!(texts(&blank).contains(&DEPTH_EXHAUSTED_FALLBACK.to_string()));
    }

    #[test]
    fn a_wrap_up_request_asks_for_text_only_and_keeps_the_tools() {
        let tool = ToolDefinition {
            name: "t".into(),
            description: "d".into(),
            parameters: serde_json::json!({}),
        };
        let history = vec![Message::system("s")];
        let message = Message::user_text("hi").unwrap();
        let req = completion_request(&history, &message, std::slice::from_ref(&tool), true);
        assert_eq!(req.tool_choice, Some(ToolChoice::None));
        assert_eq!(req.tools, vec![tool.clone()]);
        assert_eq!(req.messages.len(), 2);
        assert_eq!(
            completion_request(&history, &message, &[tool], false).tool_choice,
            None
        );
    }
}

/// `gen_ai.conversation.id` taken apart, so a trace can be found by any piece of it (the
/// Discord channel, the HTTP user, the task) without matching the whole slug.
fn record_channel(span: &tracing::Span, channel: &crate::schema::VizierChannelId) {
    use crate::schema::{DreamStage, VizierChannelId};

    let kind = match channel {
        VizierChannelId::DiscordChanel(id) => {
            span.record("vizier.channel.id", id.to_string());
            "discord"
        }
        VizierChannelId::TelegramChannel(id) => {
            span.record("vizier.channel.id", id.to_string());
            "telegram"
        }
        VizierChannelId::WhatsApp(id) => {
            span.record("vizier.channel.id", id.as_str());
            "whatsapp"
        }
        VizierChannelId::HTTP(user, id) => {
            span.record("vizier.http.user", user.as_str());
            span.record("vizier.channel.id", id.as_str());
            "http"
        }
        VizierChannelId::Project(user, id) => {
            span.record("vizier.http.user", user.as_str());
            span.record("vizier.channel.id", id.as_str());
            "project"
        }
        VizierChannelId::Workspace(id) => {
            span.record("vizier.channel.id", id.as_str());
            "workspace"
        }
        VizierChannelId::Consultation(from) => {
            span.record("vizier.channel.id", from.as_str());
            "consultation"
        }
        VizierChannelId::App(user, id) => {
            span.record("vizier.http.user", user.as_str());
            span.record("vizier.channel.id", id.as_str());
            "app"
        }
        VizierChannelId::Task(slug, _) => {
            span.record("vizier.task.slug", slug.as_str());
            "task"
        }
        VizierChannelId::Trigger(slug, _) => {
            span.record("vizier.trigger.slug", slug.as_str());
            "trigger"
        }
        VizierChannelId::InterAgent(participants) => {
            span.record("vizier.inter_agent.participants", participants.join(","));
            "inter_agent"
        }
        VizierChannelId::System => "system",
        VizierChannelId::Subagent => "subagent",
        VizierChannelId::Reflection(source) => {
            span.record("vizier.reflection.source", source.to_slug());
            "reflection"
        }
        VizierChannelId::Dream(source, stage) => {
            span.record(
                "vizier.dream.stage",
                match stage {
                    DreamStage::Extraction => "extraction",
                    DreamStage::Consolidation => "consolidation",
                    DreamStage::Review => "review",
                },
            );
            span.record("vizier.dream.source", source.to_slug());
            "dream"
        }
    };
    span.record("vizier.channel.type", kind);
}

#[cfg(test)]
mod ends_turn_tests {
    use super::*;
    use serde_json::json;

    fn report(ok: bool, calls: serde_json::Value) -> String {
        json!({ "ok": ok, "result": null, "stdout": "", "tool_calls": calls, "duration_ms": 1 })
            .to_string()
    }

    fn call(name: &str, ok: bool, ends_turn: bool) -> serde_json::Value {
        json!({ "seq": 1, "name": name, "ok": ok, "duration_ms": 1, "ends_turn": ends_turn })
    }

    #[test]
    fn a_trailing_report_with_a_successful_flagged_call_ends_the_turn() {
        let messages = vec![
            Message::Assistant(vec![AssistantPart::Text("here you go".into())]),
            Message::tool_result("a", report(true, json!([call("ui_render", true, true)]))),
        ];
        assert_eq!(ending_tool_in(&messages).as_deref(), Some("ui_render"));
        assert_eq!(text_of_last_reply(&messages), "here you go");
    }

    #[test]
    fn failures_and_plain_results_leave_the_turn_running() {
        let failed_call = [Message::tool_result(
            "a",
            report(true, json!([call("ui_render", false, true)])),
        )];
        let failed_script = [Message::tool_result(
            "a",
            report(false, json!([call("ui_render", true, true)])),
        )];
        let unflagged = [Message::tool_result(
            "a",
            report(true, json!([call("memory_read", true, false)])),
        )];
        let plain = [Message::tool_result("a", "not a report")];
        for messages in [
            &failed_call[..],
            &failed_script[..],
            &unflagged[..],
            &plain[..],
            &[],
        ] {
            assert_eq!(ending_tool_in(messages), None);
        }
    }

    #[test]
    fn only_the_trailing_results_count() {
        let messages = vec![
            Message::tool_result("a", report(true, json!([call("ui_render", true, true)]))),
            Message::Assistant(vec![AssistantPart::Text("and more".into())]),
        ];
        assert_eq!(ending_tool_in(&messages), None);
    }
}

/// The turn moves a person's attachments into the session files and clears them off the
/// request before the message is built, so the note it appends is the only thing telling the
/// model its files exist. These drive a real turn over a scripted model and read the messages
/// it was handed.
#[cfg(test)]
mod attachment_note_tests {
    use super::*;
    use crate::llm::{CompletionModel, CompletionResponse, LlmError};
    use crate::schema::VizierChannelId;
    use std::sync::Mutex as StdMutex;

    const AGENT: &str = "note-agent";
    /// The upload the `Local` attachments point at, as the FileManager resolves them.
    const FILE_ID: &str = "abc123";

    /// Answers each completion with the next scripted reply, and keeps every request it saw.
    struct RecordingModel {
        replies: StdMutex<Vec<AssistantPart>>,
        seen: StdMutex<Vec<Vec<Message>>>,
    }

    impl RecordingModel {
        fn new(replies: Vec<AssistantPart>) -> Arc<Self> {
            Arc::new(Self {
                replies: replies.into(),
                seen: Vec::new().into(),
            })
        }

        /// The messages of the `nth` completion, 0-based.
        fn seen(&self, nth: usize) -> Vec<Message> {
            self.seen.lock().unwrap()[nth].clone()
        }

        fn calls(&self) -> usize {
            self.seen.lock().unwrap().len()
        }
    }

    #[async_trait::async_trait]
    impl CompletionModel for RecordingModel {
        async fn complete(&self, req: CompletionRequest) -> Result<CompletionResponse, LlmError> {
            self.seen.lock().unwrap().push(req.messages);
            let reply = self.replies.lock().unwrap().remove(0);
            Ok(CompletionResponse {
                id: None,
                content: vec![reply],
                usage: Default::default(),
                model: None,
                finish_reason: None,
            })
        }

        fn context_window(&self) -> Option<u64> {
            None
        }
    }

    async fn setup(
        model: Arc<RecordingModel>,
    ) -> (VizierAgent, Arc<VizierStorage>, VizierSession, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        let deps = VizierDependencies::new(config).await.unwrap();
        let mut agent_config = crate::tests_support::agent_config(AGENT);
        // Room for a tool round before the wrap-up asks for text only, and a turn that is not
        // already past its own deadline.
        agent_config.thinking_depth = 3;
        agent_config.prompt_timeout =
            duration_string::DurationString::from_string("30s".into()).unwrap();
        let mut agent = VizierAgent::new(AGENT.to_string(), &deps, &agent_config, None)
            .await
            .unwrap();
        let scripted = VizierModel::scripted(
            AGENT.to_string(),
            deps.storage.clone(),
            model,
            "scripted",
        );
        agent.swap_model_for_test(scripted);
        let session = VizierSession(
            AGENT.into(),
            VizierChannelId::HTTP("tester".into(), "topic".into()),
            None,
        );
        (agent, deps.storage.clone(), session, dir)
    }

    /// The upload on disk, under the id the attachment points at.
    fn upload(dir: &tempfile::TempDir, filename: &str, body: &str) {
        let folder = dir.path().join("uploads").join(FILE_ID);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(filename), body).unwrap();
    }

    fn attachment(filename: &str) -> VizierAttachment {
        VizierAttachment {
            filename: filename.into(),
            content: VizierAttachmentContent::Local(format!("/api/v1/files/{FILE_ID}")),
        }
    }

    fn request(text: &str, attachments: Vec<VizierAttachment>) -> VizierRequest {
        VizierRequest {
            user: "tester".into(),
            content: VizierRequestContent::Chat(text.into()),
            attachments,
            ..Default::default()
        }
    }

    async fn run(agent: &VizierAgent, session: &VizierSession, req: VizierRequest) {
        agent
            .chat(
                req,
                session.clone(),
                vec![],
                vec![],
                vec![],
                None,
                None,
                None,
                TurnRef::default(),
                None,
            )
            .await
            .unwrap();
    }

    /// The conversation's file is the upload the person sent, not a copy of it.
    #[tokio::test]
    async fn a_sent_upload_is_stored_once() {
        use crate::storage::session_file::SessionFileStorage;

        let model = RecordingModel::new(vec![AssistantPart::Text("seen".into())]);
        let (agent, storage, session, dir) = setup(model).await;
        upload(&dir, "notes.txt", "the notes");
        run(&agent, &session, request("read this", vec![attachment("notes.txt")])).await;

        let files = storage.list_session_files(&session).await.unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].file_id.as_str(), files[0].size), (FILE_ID, 9));
        assert_eq!(std::fs::read_dir(dir.path().join("uploads")).unwrap().count(), 1);
    }

    /// The parts of the last user message in a completion's request.
    fn last_user_parts(messages: &[Message]) -> Vec<Part> {
        messages
            .iter()
            .rev()
            .find_map(|message| match message {
                Message::User(parts) => Some(parts.clone()),
                _ => None,
            })
            .expect("the request holds a user message")
    }

    fn text_of(parts: &[Part]) -> String {
        parts
            .iter()
            .filter_map(|part| part.text())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn any_attachment_part(messages: &[Message]) -> bool {
        messages.iter().any(|message| match message {
            Message::User(parts) | Message::ToolResult { content: parts, .. } => {
                parts.iter().any(|p| matches!(p, Part::Attachment { .. }))
            }
            _ => false,
        })
    }

    /// The bug: the request is emptied of its attachments before the message is built, so the
    /// prompt's own `# Attached Files` block never reached the turn that received the file.
    #[tokio::test]
    async fn learning_a_checkpoint_saved_mid_turn_makes_its_chat_due_at_once() {
        use crate::storage::learning::LearningStorage;

        let (mut agent, storage, session, _dir) = setup(RecordingModel::new(vec![])).await;
        agent.save_checkpoint(session.clone(), None).await.unwrap();
        assert!(storage.learning_progress(&session).await.unwrap().is_none(), "reflection is off");

        agent.config.reflection_enabled = Some(true);
        agent.save_checkpoint(session.clone(), None).await.unwrap();
        let progress = storage.learning_progress(&session).await.unwrap().unwrap();
        assert!(progress.due_at.is_some_and(|at| at <= crate::time::now()));
        // And its loop is told, rather than waiting for the turn to end.
        let woken = tokio::time::timeout(std::time::Duration::from_secs(1), agent.checkpointed.notified());
        woken.await.unwrap();
    }

    /// Up to its instruction a reflection sends what a side chat beside the same conversation
    /// does, which is what the next turn sends, so the provider's cache is reused.
    #[tokio::test]
    async fn learning_reads_the_chat_with_the_prompt_a_side_chat_has() {
        use crate::schema::{SessionHistoryContent, SideChat};

        let model = RecordingModel::new(vec![
            AssistantPart::Text("aside".into()),
            AssistantPart::Text("Nothing to record.".into()),
        ]);
        let (agent, storage, session, _dir) = setup(model.clone()).await;
        for text in ["we deploy on tuesdays", "noted"] {
            storage
                .save_session_history(session.clone(), SessionHistoryContent::AssistantMessage(text.into()))
                .await
                .unwrap();
        }
        let history = storage
            .list_session_history(session.clone(), None, None, None)
            .await
            .unwrap();
        let (_, stretch) = crate::learning::stretch::next_stretch(history.clone(), 0);

        let aside = VizierRequest {
            content: VizierRequestContent::Btw(SideChat {
                question: "when?".into(),
                turns: vec![],
            }),
            ..Default::default()
        };
        agent.side_chat(aside, session.clone(), history, None).await.unwrap();
        agent
            .reflect(&session, "r1", &stretch.unwrap(), "# Reflection".into())
            .await
            .unwrap();

        let (aside, reflection) = (model.seen(0), model.seen(1));
        let prefix = |messages: &[Message]| format!("{:?}", &messages[..messages.len() - 1]);
        assert_eq!(prefix(&aside), prefix(&reflection));
    }

    #[tokio::test]
    async fn the_turns_own_message_names_the_files_it_moved_into_the_session_files() {
        let model = RecordingModel::new(vec![AssistantPart::Text("done".into())]);
        let (agent, storage, session, dir) = setup(model.clone()).await;
        upload(&dir, "notes.txt", "the answer is 42");

        run(
            &agent,
            &session,
            request("summarise this", vec![attachment("notes.txt")]),
        )
        .await;

        let first = model.seen(0);
        let parts = last_user_parts(&first);
        let text = text_of(&parts);
        assert!(text.contains("# Attached Files"), "{text}");
        assert!(text.contains("- notes.txt (text/plain)"), "{text}");
        // After the context block, as a trailing note beside what the person typed.
        assert!(text_of(&parts[..1]).starts_with("# Context"), "{text}");
        assert!(text_of(&parts[parts.len() - 1..]).contains("# Attached Files"));
        // Only names: the bytes went to the session files, never onto the message.
        assert!(
            !any_attachment_part(&first),
            "the message carries no attachment part"
        );

        let stored = storage.get_session_file(&session, "notes.txt").await.unwrap();
        assert!(stored.is_some(), "the upload became a session file");
    }

    /// The other half: a later round of the same turn re-sends the message, so the note has to
    /// be in the history that round is given, not only in the first completion.
    #[tokio::test]
    async fn the_note_survives_a_tool_round() {
        let model = RecordingModel::new(vec![
            AssistantPart::ToolCall {
                id: "call-1".into(),
                name: "list_tool_functions".into(),
                arguments: serde_json::json!({}),
                provider_data: None,
            },
            AssistantPart::Text("done".into()),
        ]);
        let (agent, _storage, session, dir) = setup(model.clone()).await;
        upload(&dir, "notes.txt", "the answer is 42");

        run(
            &agent,
            &session,
            request("summarise this", vec![attachment("notes.txt")]),
        )
        .await;

        assert_eq!(model.calls(), 2, "the turn took a tool round");
        let second = text_of(&last_user_parts(&model.seen(1)));
        assert!(second.contains("- notes.txt (text/plain)"), "{second}");
    }

    /// A file that could not be stored stays a loud note, and is not claimed as a session file.
    #[tokio::test]
    async fn a_file_that_could_not_be_stored_is_reported_not_named() {
        let model = RecordingModel::new(vec![AssistantPart::Text("done".into())]);
        let (agent, _storage, session, _dir) = setup(model.clone()).await;

        run(
            &agent,
            &session,
            request("look at this", vec![attachment("ghost.txt")]),
        )
        .await;

        let text = text_of(&last_user_parts(&model.seen(0)));
        assert!(
            text.contains("[These attachments could not be loaded: ghost.txt]"),
            "{text}"
        );
        assert!(!text.contains("# Attached Files"), "{text}");
    }
}

/// Everything the system prompt is built from, read once per turn.
struct PromptParts {
    name: String,
    description: String,
    system_prompt: Option<String>,
    sandbox: String,
    owner: Option<String>,
    identity: String,
    documents: Vec<String>,
    /// A consultation's consulting agent, `(name, id)`; `None` otherwise.
    consulting: Option<(String, String)>,
}

/// The system messages of a turn, in order. Pure, so both layouts are pinned by tests.
///
/// A subagent worker is the same agent told it is a temporary worker for it: selected
/// on the session's channel, like the scheduled-run framing, never on the request kind. The
/// conversational doctrine and the agent's own system prompt (its persona) are not a worker's,
/// and its identity and owner are presented as its employer's.
fn system_prompt_layout(parts: PromptParts, session: &VizierSession) -> Vec<String> {
    let PromptParts {
        name,
        description,
        system_prompt,
        sandbox,
        owner,
        identity,
        documents,
        consulting,
    } = parts;

    if matches!(session.1, crate::schema::VizierChannelId::Subagent) {
        let mut res = vec![worker_md(&name, &description), sandbox];
        if let Some(owner) = owner {
            res.push(served_owner_md(&name, &owner));
        }
        res.push(employer_identity_md(&name, &identity));
        res.extend(documents);
        return res;
    }

    let mut res = vec![
        boot_md(name, description),
        sandbox,
        system_prompt.unwrap_or(
            "You are a helpful and capable assistant. Follow the operating doctrine in BOOT.md."
                .into(),
        ),
    ];
    res.extend(owner);
    res.push(identity);
    res.extend(documents);
    // Appended last, after the identity block and documents, so the cacheable boot/identity
    // prefix stays byte-identical to an interactive turn's.
    if session.is_scheduled_task() {
        res.push(scheduled_run_md());
    }
    if session.is_trigger_run() {
        res.push(trigger_run_md());
    }
    // A consultation: the consulted agent keeps its own layout, told last who is
    // asking, so its cacheable prefix matches its other turns.
    if let (crate::schema::VizierChannelId::Consultation(_), Some((name, id))) =
        (&session.1, consulting)
    {
        res.push(consultation_md(&name, &id));
    }
    res
}

#[cfg(test)]
mod system_prompt_layout_tests {
    use super::*;
    use crate::schema::VizierChannelId;

    fn parts() -> PromptParts {
        PromptParts {
            name: "Oz".into(),
            description: "a researcher".into(),
            system_prompt: Some("PERSONA".into()),
            sandbox: "SANDBOX".into(),
            owner: Some("OWNER".into()),
            identity: "IDENTITY".into(),
            documents: vec!["DOC".into()],
            consulting: None,
        }
    }

    fn session(channel: VizierChannelId) -> VizierSession {
        VizierSession("oz".into(), channel, Some("t".into()))
    }

    #[test]
    fn a_main_turn_keeps_its_layout() {
        let got = system_prompt_layout(parts(), &session(VizierChannelId::HTTP("u".into(), "c".into())));
        assert!(got[0].starts_with("# BOOT.md"));
        assert_eq!(&got[1..], &["SANDBOX", "PERSONA", "OWNER", "IDENTITY", "DOC"]);
    }

    #[test]
    fn a_worker_is_framed_as_working_for_the_agent() {
        let got = system_prompt_layout(parts(), &session(VizierChannelId::Subagent));
        assert!(got[0].starts_with("# WORKER.md"), "{}", got[0]);
        assert!(got[0].contains("temporary worker for Oz"));
        assert_eq!(got[1], "SANDBOX");
        assert!(got[2].starts_with("## The person Oz serves") && got[2].ends_with("OWNER"));
        assert!(got[3].starts_with("## The agent you work for") && got[3].ends_with("IDENTITY"));
        assert_eq!(&got[4..], &["DOC"]);
        assert!(!got.iter().any(|m| m == "PERSONA" || m.contains("BOOT.md")), "no persona, no conversational doctrine");
    }

    #[test]
    fn a_consulted_agent_keeps_its_own_layout_and_is_told_last_who_asks() {
        let mut p = parts();
        p.consulting = Some(("Support".into(), "support".into()));
        let got = system_prompt_layout(p, &session(VizierChannelId::Consultation("support".into())));
        assert!(got[0].starts_with("# BOOT.md"), "its own doctrine, not a worker's");
        assert_eq!(&got[1..6], &["SANDBOX", "PERSONA", "OWNER", "IDENTITY", "DOC"]);
        assert_eq!(got.len(), 7);
        assert!(got[6].starts_with("# CONSULTATION") && got[6].contains("Support (support)"));
    }

    #[test]
    fn a_worker_without_an_owner_skips_it() {
        let mut p = parts();
        p.owner = None;
        let got = system_prompt_layout(p, &session(VizierChannelId::Subagent));
        assert_eq!(got.len(), 4);
        assert!(got[2].starts_with("## The agent you work for"));
    }
}
