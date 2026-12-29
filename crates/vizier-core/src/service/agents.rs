//! Agents: list, detail, create/update/delete, restart, health, ping, sharing, usage, chat and
//! side chat. Moved from `vizier-http`'s `agents/mod.rs`; messages and statuses
//! are the handlers' own.

use super::page::{Listing, SortKey, SortOrder};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use super::{Services, error::ServiceError};
use crate::{
    access::{AgentAction, can_view_agent, may},
    auth::Principal,
    channels::side_chat::SideChatOutcome,
    config::{LocalSpeech, shell::ShellConfig},
    llm::Effort,
    speech::{self, AgentSpeechPlaces, SpeechPlace},
    schema::{
        AgentConfig, AgentHealthStatus, AgentSummary,
        AgentToolsConfig, EmbeddingConfig, ImageGenToolSettings, IndexerConfig,
        ReadImageToolSettings, ToolConfig, TtsToolSettings, VizierAttachment, VizierChannelId,
        ModelOverride, VizierRequest, VizierRequestContent, VizierResponseStats, VizierSession,
        agent::{
            ActivitiesPatch, Activities, AgentProfile, EmbeddingProvider, IndexerKind, SttToolSettings,
            given,
        },
    },
    storage::{
        agent::AgentStorage, history::HistoryStorage, session::SessionStorage, share::ShareStorage,
        user::UserStorage,
    },
};

/// One row of `GET /agents`: the summary, plus when the agent was last active.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentListItem {
    #[serde(flatten)]
    pub summary: AgentSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_active: Option<chrono::DateTime<chrono::Local>>,
    #[serde(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub mine: bool,
    #[serde(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub live: bool,
    #[serde(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub failed: bool,
    /// What the signed-in person may do on this agent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<crate::access::AgentAccess>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentDetail {
    pub agent_id: String,
    pub name: String,
    pub description: Option<String>,
    pub provider: crate::config::provider::ProviderId,
    pub model: String,
    /// How hard the chat model thinks. Absent: the model's own default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
    /// The models the agent's other work runs on, where they differ from chat.
    pub activities: Activities,
    pub system_prompt: Option<String>,
    pub thinking_depth: usize,
    pub checkpoint_threshold: f64,
    pub max_tokens: Option<u64>,
    pub context_window: Option<u64>,
    pub shell: Option<ShellConfig>,
    pub fetch: bool,
    pub http_client: bool,
    pub prompt_timeout: String,
    pub reflection_enabled: bool,
    pub dream_enabled: bool,
    pub dream_schedule: Option<String>,
    /// The learning model's provider, under its old name. Use `activities.learning`.
    pub dream_provider: Option<crate::config::provider::ProviderId>,
    /// The learning model, under its old name. Use `activities.learning`.
    pub dream_model: Option<String>,
    pub tools_timeout: String,
    pub avatar_url: Option<String>,
    /// The generated face; absent for an agent that never set one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<AgentProfile>,
    pub silent_read_initiative_chance: f32,
    pub tts: bool,
    pub tts_settings: Option<TtsToolSettings>,
    pub stt: bool,
    pub stt_settings: Option<SttToolSettings>,
    /// Whether this agent can hold a live voice conversation from any client: it has speech
    /// recognition on the server. With no voice (`tts`) it answers in text. `false` when `speech`
    /// says it listens on the device; the desktop app can hold a call with it all the same.
    pub live_voice: bool,
    /// Where the agent's listening and speaking run. `device`: in the desktop app of the person
    /// talking, so nothing else can hear or speak for it.
    pub speech: AgentSpeechPlaces,
    /// What a live voice conversation still needs: `recognizer`, or `null` when nothing is missing.
    pub live_voice_missing: Option<&'static str>,
    /// How long a silence ends the utterance, from the agent's live voice settings (G1).
    ///
    /// It travels to the client because the client is where the gate runs: the value used to be
    /// hardcoded in the browser, so the setting was never read by anything.
    pub live_voice_end_of_utterance_ms: u32,
    pub read_image: bool,
    pub read_image_settings: Option<ReadImageToolSettings>,
    pub image_gen: bool,
    pub image_gen_settings: Option<ImageGenToolSettings>,
    pub embedding: Option<EmbeddingConfig>,
    pub indexer: Option<IndexerConfig>,
    /// What the signed-in person may do on this agent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<crate::access::AgentAccess>,
    /// Work that cannot run because of a role limit or a missing collection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stopped_work: Vec<crate::schema::StoppedWork>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CreateAgentRequest {
    pub agent_id: String,
    pub name: String,
    pub description: Option<String>,
    pub provider: crate::config::provider::ProviderId,
    pub model: String,
    /// How hard the chat model thinks. A save that leaves it out keeps what it was; `null` is
    /// the model's own default.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<Effort>))]
    pub effort: Option<Option<Effort>>,
    /// The models the agent's other work runs on. What a save leaves out keeps what it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activities: Option<ActivitiesPatch>,
    #[serde(default)]
    pub system_prompt: Option<String>,
    #[serde(default)]
    pub thinking_depth: Option<usize>,
    #[serde(default)]
    pub checkpoint_threshold: Option<f64>,
    #[serde(default)]
    pub max_tokens: Option<u64>,
    #[serde(default)]
    pub context_window: Option<u64>,
    #[serde(default)]
    pub tools: Option<CreateAgentTools>,
    #[serde(default)]
    pub prompt_timeout: Option<String>,
    /// Whether it learns from each chat once the chat is quiet. On for a new agent; a save that
    /// leaves it out keeps what it was.
    #[serde(default)]
    pub reflection_enabled: Option<bool>,
    #[serde(default)]
    pub dream_enabled: Option<bool>,
    #[serde(default)]
    pub dream_schedule: Option<String>,
    /// The learning model's provider, under its old name. Ignored beside `activities.learning`.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<crate::config::provider::ProviderId>))]
    pub dream_provider: Option<Option<crate::config::provider::ProviderId>>,
    /// The learning model, under its old name. Ignored beside `activities.learning`.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<String>))]
    pub dream_model: Option<Option<String>>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    /// The generated face the agent starts with. Absent means the plain sigil.
    #[serde(default)]
    pub profile: Option<AgentProfile>,
    #[serde(default)]
    pub silent_read_initiative_chance: Option<f32>,
    #[serde(default)]
    pub embedding: Option<EmbeddingConfig>,
    #[serde(default)]
    pub indexer: Option<IndexerConfig>,
}

/// The live voice block a person may send when saving an agent.
///
/// Without this the session could never be turned on: `into_config` used to hard-code
/// `enabled: false`, so every API call was ignored and `agent_detail` reported `live_voice: false`
/// no matter what anyone asked for.
///
/// `settings` is the same [`LiveVoiceSettings`] the config stores: the call's timings. The
/// recogniser and voice are always the agent's own `stt` / `tts`.
#[derive(Debug, Deserialize, Serialize, Clone, Default)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct LiveVoiceInput {
    pub enabled: bool,
    #[serde(default)]
    #[cfg_attr(feature = "utoipa", schema(value_type = Object))]
    pub settings: Option<crate::schema::agent::LiveVoiceSettings>,
}

impl LiveVoiceInput {
    pub fn into_tool(self) -> crate::schema::agent::ToolConfig<crate::schema::agent::LiveVoiceSettings> {
        crate::schema::agent::ToolConfig {
            enabled: self.enabled,
            settings: self.settings.unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CreateAgentTools {
    #[serde(default)]
    pub shell: Option<ShellConfig>,
    #[serde(default)]
    pub fetch: Option<bool>,
    #[serde(default)]
    pub http_client: Option<bool>,
    #[serde(default)]
    pub timeout: Option<String>,
    #[serde(default)]
    pub tts: Option<bool>,
    #[serde(default)]
    pub tts_settings: Option<TtsToolSettings>,
    #[serde(default)]
    pub stt: Option<bool>,
    #[serde(default)]
    pub stt_settings: Option<SttToolSettings>,
    #[serde(default)]
    pub read_image: Option<bool>,
    #[serde(default)]
    pub read_image_settings: Option<ReadImageToolSettings>,
    #[serde(default)]
    pub image_gen: Option<bool>,
    #[serde(default)]
    pub image_gen_settings: Option<ImageGenToolSettings>,
    /// Its own switch, and never turned on by the speech tools. `None` on an update means
    /// "leave it as it is", which is what keeps saving an agent from silently ending the session.
    #[serde(default)]
    pub live_voice: Option<LiveVoiceInput>,
}

impl CreateAgentRequest {
    pub fn into_config(self) -> AgentConfig {
        let tools = self.tools.unwrap_or(CreateAgentTools {
            shell: None,
            fetch: None,
            http_client: None,
            timeout: None,
            tts: None,
            tts_settings: None,
            stt: None,
            stt_settings: None,
            read_image: None,
            read_image_settings: None,
            image_gen: None,
            image_gen_settings: None,
            live_voice: None,
        });

        let mut activities = Activities::default();
        self.activities.unwrap_or_default().apply(self.dream_provider, self.dream_model, &mut activities);

        AgentConfig {
            name: self.name,
            owner_id: None,
            shared_to: Vec::new(),
            system_prompt: self.system_prompt,
            description: self.description,
            provider: self.provider,
            model: self.model,
            effort: self.effort.flatten(),
            activities,
            thinking_depth: self.thinking_depth.unwrap_or(100),
            checkpoint_threshold: self.checkpoint_threshold.unwrap_or(0.8).clamp(0.0, 1.0),
            max_tokens: self.max_tokens,
            context_window: self.context_window,
            tools: AgentToolsConfig {
                timeout: duration_string::DurationString::from_string(
                    tools.timeout.unwrap_or_else(|| "30m".into()),
                )
                .unwrap_or(duration_string::DurationString::from_string("30m".into()).unwrap()),
                shell: tools.shell,
                fetch: ToolConfig {
                    enabled: tools.fetch.unwrap_or(false),
                    settings: (),
                },
                http_client: ToolConfig {
                    enabled: tools.http_client.unwrap_or(false),
                    settings: (),
                },
                tts: ToolConfig {
                    enabled: tools.tts.unwrap_or(false),
                    settings: tools.tts_settings.unwrap_or_default(),
                },
                stt: ToolConfig {
                    enabled: tools.stt.unwrap_or(false),
                    settings: tools.stt_settings.unwrap_or_default(),
                },
                // Its own switch, and never turned on by the speech tools. A body that
                // does not mention it leaves the session off, which is the behaviour every agent
                // had before T041.
                live_voice: tools
                    .live_voice
                    .map(LiveVoiceInput::into_tool)
                    .unwrap_or(ToolConfig {
                        enabled: false,
                        settings: crate::schema::agent::LiveVoiceSettings::default(),
                    }),
                read_image: ToolConfig {
                    enabled: tools.read_image.unwrap_or(false),
                    settings: tools.read_image_settings.unwrap_or_default(),
                },
                image_gen: ToolConfig {
                    enabled: tools.image_gen.unwrap_or(false),
                    settings: tools.image_gen_settings.unwrap_or_default(),
                },
            },
            silent_read_initiative_chance: self.silent_read_initiative_chance.unwrap_or(0.0),
            include_documents: None,
            prompt_timeout: duration_string::DurationString::from_string(
                self.prompt_timeout.unwrap_or("60m".into()),
            )
            .unwrap(),
            documents: vec![],
            heartbeat_interval: duration_string::DurationString::from_string("30m".into()).unwrap(),
            core: None,
            reflection_enabled: self.reflection_enabled,
            dream_enabled: self.dream_enabled.unwrap_or(false),
            dream_schedule: self.dream_schedule,
            avatar_url: self.avatar_url,
            profile: self.profile.map(clean_profile).filter(|profile| !profile.is_empty()),
            embedding: Some(self.embedding.unwrap_or(EmbeddingConfig {
                provider: EmbeddingProvider::Local,
                model: "all_mini_lml6_v2".into(),
            })),
            indexer: Some(self.indexer.unwrap_or(IndexerConfig {
                kind: IndexerKind::Sqlite,
            })),
            chunking: Default::default(),
            limits: Default::default(),
            auto_context: Default::default(),
            completion_retry: Default::default(),
        }
    }
}

/// A saved agent, with anything about its model worth knowing.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentSaved {
    #[serde(flatten)]
    pub summary: AgentSummary,
    pub warnings: Vec<crate::catalogue::AgentWarning>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SharingResponse {
    /// The ids of everyone the agent is shared with.
    pub shared_to: Vec<String>,
    /// Each sharee with what they may do.
    pub shares: Vec<ShareView>,
}

/// One sharee, as the owner sees them.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
// Its own schema name: `ShareView` is also the share link's view.
#[cfg_attr(feature = "utoipa", schema(as = AgentSharee))]
pub struct ShareView {
    pub user_id: String,
    /// `None` when the account no longer exists.
    pub username: Option<String>,
    /// `chat`, `collaborator`, `full`, or `custom` for grants no preset matches.
    pub preset: String,
    /// What this person may do on the agent: `chat`, `memory:read`, `memory:write`,
    /// `artifacts:read`, `artifacts:manage`, `tasks:read`, `tasks:manage`, `platform_chats`,
    /// `share_conversations`, `model_override`.
    pub grants: Vec<String>,
    /// Grants that have no effect because this person's role lacks the matching permission.
    pub unavailable: Vec<String>,
}

/// One share to create or change.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SetShare {
    pub user_id: String,
    pub preset: crate::schema::Preset,
}

/// Applied in order: `add`, then `set`, then `remove`.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct UpdateSharingRequest {
    /// User ids to share with at the Chat level. Someone already shared with keeps their level.
    #[serde(default)]
    pub add: Vec<String>,
    /// Shares to create or change, each at a preset.
    #[serde(default)]
    pub set: Vec<SetShare>,
    /// User ids to stop sharing with.
    #[serde(default)]
    pub remove: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PingResponse {
    pub alive: bool,
}

/// An explicit per-chat model choice. Provider and complete model id remain separate.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ModelOverrideRequest {
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ChatRequest {
    pub channel_id: String,
    pub topic_id: String,
    pub content: String,
    #[serde(default)]
    pub attachments: Option<Vec<VizierAttachment>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_override: Option<ModelOverrideRequest>,
    /// How hard the model thinks on this turn. Follows the rules of `model_override`, and may be
    /// sent without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort_override: Option<Effort>,
}


/// Filters `mine`/`live`/`failed`; sorts `last_active` (newest first) and `name`.
pub struct AgentListing;

impl Listing<AgentListItem> for AgentListing {
    fn matches(&self, item: &AgentListItem, q: &str) -> bool {
        item.summary.name.to_lowercase().contains(q)
            || item.summary.agent_id.to_lowercase().contains(q)
            || item
                .summary
                .description
                .as_deref()
                .is_some_and(|d| d.to_lowercase().contains(q))
    }

    fn filter_keys(&self, _: &[AgentListItem]) -> Vec<String> {
        vec!["mine".into(), "live".into(), "failed".into()]
    }

    fn in_filter(&self, filter: &str, item: &AgentListItem) -> bool {
        match filter {
            "mine" => item.mine,
            "live" => item.live,
            "failed" => item.failed,
            _ => false,
        }
    }

    fn sort_key(&self, item: &AgentListItem, sort: &str) -> SortKey {
        match sort {
            "name" => SortKey::text(&item.summary.name),
            _ => SortKey::Num(item.last_active.map_or(0, |t| t.timestamp_millis())),
        }
    }

    fn sorts(&self) -> &'static [&'static str] {
        &["last_active", "name"]
    }

    fn default_order(&self, sort: &str) -> SortOrder {
        if sort == "last_active" {
            SortOrder::Desc
        } else {
            SortOrder::Asc
        }
    }
}


/// Settings that moved to Integrations: a body that still carries any is
/// refused rather than silently ignored.
const MOVED_TO_INTEGRATIONS: &[&str] = &["discord_token", "telegram_token"];
const TOOLS_MOVED_TO_INTEGRATIONS: &[&str] =
    &["discord", "telegram", "brave_search", "mcp_servers"];

/// The moved fields `body` carries, as `tools.x` for those under `tools`.
fn moved_fields(body: &serde_json::Value) -> Vec<String> {
    let mut fields: Vec<String> = MOVED_TO_INTEGRATIONS
        .iter()
        .filter(|key| body.get(**key).is_some())
        .map(|key| key.to_string())
        .collect();
    if let Some(tools) = body.get("tools") {
        fields.extend(
            TOOLS_MOVED_TO_INTEGRATIONS
                .iter()
                .filter(|key| tools.get(**key).is_some())
                .map(|key| format!("tools.{key}")),
        );
    }
    fields
}

/// Reads an agent body as a client sent it. Settings that moved elsewhere are refused with
/// `422` (`use_grants_endpoint`, or `moved_to_integrations` naming the fields, in `data`); a body
/// that doesn't parse is `400`.
pub fn parse_body(body: serde_json::Value) -> Result<CreateAgentRequest, ServiceError> {
    if body.get("self_management").is_some() {
        return Err(ServiceError::Unprocessable {
            code: "use_grants_endpoint".into(),
            message: "self-management is set through /agents/{id}/integrations/grants, by someone who manages the agent's integrations".into(),
            data: serde_json::json!({"error": "use_grants_endpoint"}),
        });
    }
    let moved = moved_fields(&body);
    if !moved.is_empty() {
        return Err(ServiceError::Unprocessable {
            code: "moved_to_integrations".into(),
            message: format!(
                "{} moved to Integrations; manage them under /agents/{{id}}/integrations",
                moved.join(", ")
            ),
            data: serde_json::json!({"error": "moved_to_integrations", "fields": moved}),
        });
    }
    serde_json::from_value(body).map_err(|e| ServiceError::invalid(e.to_string()))
}

#[cfg(test)]
mod model_override_request_tests {
    use super::{ChatRequest, ModelOverrideRequest};

    #[test]
    fn legacy_rest_chat_requests_omit_model_override_and_slash_ids_round_trip() {
        let legacy: ChatRequest = serde_json::from_value(serde_json::json!({
            "channel_id": "vizier-webui",
            "topic_id": "topic",
            "content": "hello"
        }))
        .unwrap();
        assert!(legacy.model_override.is_none());
        assert!(serde_json::to_value(&legacy).unwrap().get("model_override").is_none());

        let selected: ChatRequest = serde_json::from_value(serde_json::json!({
            "channel_id": "vizier-webui",
            "topic_id": "topic",
            "content": "hello",
            "model_override": { "provider": "opencode", "model": "deepseek/deepseek-flash" }
        }))
        .unwrap();
        assert_eq!(selected.model_override.unwrap().model, "deepseek/deepseek-flash");
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ChatResponse {
    pub content: String,
    pub stats: Option<VizierResponseStats>,
    pub attachments: Vec<VizierAttachment>,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct BtwRequest {
    pub channel_id: String,
    pub topic_id: String,
    /// Trimmed; 1–4,000 characters
    pub question: String,
    /// Earlier turns of this side chat, oldest first
    #[serde(default)]
    pub turns: Vec<crate::schema::SideChatTurn>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct BtwResponse {
    pub answer: String,
    pub stats: Option<VizierResponseStats>,
}

/// The side chat's answer, or how long to wait before asking again.
#[allow(clippy::large_enum_variant)]
pub enum BtwReply {
    Answer(BtwResponse),
    RetryAfter { secs: u64 },
}

/// The longest range a usage read covers.
const MAX_USAGE_RANGE_DAYS: i64 = 366;

fn internal(e: impl std::fmt::Display) -> ServiceError {
    ServiceError::Internal(e.to_string())
}

fn with_code(status: u16, message: impl Into<String>, code: &str) -> ServiceError {
    ServiceError::Invalid {
        status,
        message: message.into(),
        code: Some(code.into()),
    }
}

pub(super) async fn load(s: &Services, agent_id: &str) -> Result<AgentConfig, ServiceError> {
    match s.deps().storage.get_agent(agent_id).await {
        Ok(Some(config)) => Ok(config),
        Ok(None) => Err(ServiceError::NotFound("Agent not found".into())),
        Err(e) => Err(internal(e)),
    }
}

/// Every agent `who` may see. `paged` also fetches what the listing's filters and sorts need.
pub async fn list(
    s: &Services,
    who: &Principal,
    paged: bool,
) -> Result<Vec<AgentListItem>, ServiceError> {
    let deps = s.deps();
    let agents = deps.storage.list_agents().await.map_err(internal)?;
    // Only what the listing needs: skipped without a `limit`, which has always been just names.
    let (last_active, live, failed) = if paged {
        // The agents' health comes from the published views, not from the manager's memory.
        let failed: std::collections::HashSet<String> = failed_agents(deps).await;
        (
            deps.storage.last_activity_by_agent().await.unwrap_or_default(),
            deps.storage.thinking_agents().await.unwrap_or_default(),
            failed,
        )
    } else {
        Default::default()
    };

    let mut res = Vec::new();
    for (id, config) in agents {
        if !can_view_agent(who, &config) {
            continue;
        }

        let owner_username = if let Some(ref owner_id) = config.owner_id {
            deps.storage
                .get_user_by_id(owner_id)
                .await
                .ok()
                .flatten()
                .map(|u| u.username)
        } else {
            None
        };
        let access = crate::access::access_of(crate::access::Caller::from(who), &config);
        let stopped_work = crate::model_access::stopped_work(&deps.storage, &id, &config).await;
        res.push(AgentListItem {
            last_active: last_active.get(&id).copied(),
            mine: config.owner_id.as_deref() == Some(who.user_id.as_str()),
            live: live.contains(&id),
            failed: failed.contains(&id),
            summary: AgentSummary {
                agent_id: id,
                name: config.name,
                description: config.description,
                avatar_url: config.avatar_url,
                profile: config.profile,
                owner_username,
                owner_id: config.owner_id.clone(),
                shared_to: config.shared_to.iter().map(|s| s.user_id.clone()).collect(),
                stopped_work,
            },
            access,
        });
    }
    Ok(res)
}

/// Whether this agent can hear: its Speech-to-Text is switched on.
pub fn has_recogniser(config: &AgentConfig) -> bool {
    config.tools.stt.enabled
}

/// Whether this agent can speak: its Text-to-Speech is switched on.
pub fn has_voice(config: &AgentConfig) -> bool {
    config.tools.tts.enabled
}

/// Whether this agent offers a live voice call from any client. There is no switch of its own: an
/// agent that can hear can hold a call, and one without a voice answers in text. `tools.live_voice`
/// keeps the call's timings; its `enabled` flag is no longer read (#82).
///
/// `false` for one that listens on the person's own computer: a client that doesn't know
/// `speech` could not hold the call (#82).
pub fn live_voice_available(config: &AgentConfig, local: LocalSpeech) -> bool {
    speech::hears(config, local) == SpeechPlace::Server
}

/// What a live voice call still needs.
pub fn live_voice_missing(config: &AgentConfig) -> Option<&'static str> {
    (!has_recogniser(config)).then_some("recognizer")
}

/// Apply the live voice block of an update: `Some` sets it, `None` leaves what is stored.
///
/// Extracted so the rule can be tested without a `Services` handle. The "leave it" half is the one
/// that matters: the agent form does not send the block, and a save that quietly ended a call would
/// look like the feature breaking a second time.
fn merge_live_voice(
    config: &mut AgentConfig,
    input: Option<LiveVoiceInput>,
    existing: &AgentConfig,
) {
    config.tools.live_voice = match input {
        Some(input) => input.into_tool(),
        None => existing.tools.live_voice.clone(),
    };
}

pub async fn detail(
    s: &Services,
    who: &Principal,
    agent_id: &str,
) -> Result<AgentDetail, ServiceError> {
    let config = match s.deps().storage.get_agent(agent_id).await {
        Ok(Some(config)) => config,
        Ok(None) => return Err(ServiceError::NotFound("not found".into())),
        Err(e) => return Err(internal(e)),
    };
    if !can_view_agent(who, &config) {
        return Err(ServiceError::Forbidden("Access denied".into()));
    }

    let local_speech = s.deps().config.local_speech;
    let live_voice = live_voice_available(&config, local_speech);
    let speech = speech::places(&config, local_speech);
    let live_voice_missing = live_voice_missing(&config);
    let access = crate::access::access_of(crate::access::Caller::from(who), &config);
    let stopped_work = crate::model_access::stopped_work(&s.deps().storage, agent_id, &config).await;

    let reflection_enabled = config.reflects();
    Ok(AgentDetail {
        access,
        stopped_work,
        agent_id: agent_id.to_string(),
        name: config.name,
        description: config.description,
        provider: config.provider,
        model: config.model,
        system_prompt: config.system_prompt,
        thinking_depth: config.thinking_depth,
        checkpoint_threshold: config.checkpoint_threshold,
        max_tokens: config.max_tokens,
        context_window: config.context_window,
        shell: config.tools.shell,
        fetch: config.tools.fetch.enabled,
        http_client: config.tools.http_client.enabled,
        prompt_timeout: config.prompt_timeout.to_string(),
        reflection_enabled,
        dream_enabled: config.dream_enabled,
        dream_schedule: config.dream_schedule,
        dream_provider: config.activities.learning.provider.clone(),
        dream_model: config.activities.learning.model.clone(),
        effort: config.effort,
        activities: config.activities,
        tools_timeout: config.tools.timeout.to_string(),
        avatar_url: config.avatar_url,
        profile: config.profile,
        silent_read_initiative_chance: config.silent_read_initiative_chance,
        tts: config.tools.tts.enabled,
        tts_settings: if config.tools.tts.settings.provider
            != crate::schema::agent::TtsProvider::default()
            || config.tools.tts.settings.model.is_some()
            || config.tools.tts.settings.voice.is_some()
            || config.tools.tts.settings.speed.is_some()
        {
            Some(config.tools.tts.settings.clone())
        } else {
            None
        },
        stt: config.tools.stt.enabled,
        stt_settings: if config.tools.stt.settings.provider
            != crate::schema::agent::SttProvider::default()
            || config.tools.stt.settings.model.is_some()
            || config.tools.stt.settings.language.is_some()
        {
            Some(config.tools.stt.settings.clone())
        } else {
            None
        },
        live_voice,
        speech,
        live_voice_missing,
        live_voice_end_of_utterance_ms: match config.tools.live_voice.settings.end_of_utterance_ms {
            crate::schema::agent::OLD_END_OF_UTTERANCE_MS => crate::schema::agent::END_OF_UTTERANCE_MS,
            chosen => chosen,
        },
        read_image: config.tools.read_image.enabled,
        read_image_settings: if config.tools.read_image.settings.provider.is_some()
            || config.tools.read_image.settings.model.is_some()
        {
            Some(config.tools.read_image.settings.clone())
        } else {
            None
        },
        image_gen: config.tools.image_gen.enabled,
        image_gen_settings: if config.tools.image_gen.settings.provider
            != crate::schema::agent::ImageGenProvider::default()
            || config.tools.image_gen.settings.model.is_some()
            || config.tools.image_gen.settings.size.is_some()
            || config.tools.image_gen.settings.collection.is_some()
        {
            Some(config.tools.image_gen.settings.clone())
        } else {
            None
        },
        embedding: config.embedding,
        indexer: config.indexer,
    })
}

pub(super) async fn saved_with_warnings(s: &Services, config: &AgentConfig, summary: AgentSummary) -> AgentSaved {
    use crate::storage::provider::CustomProviderStorage;
    let deps = s.deps();
    let custom = deps.storage.list_custom_providers().await.unwrap_or_default();
    AgentSaved {
        summary,
        warnings: crate::catalogue::agent_warnings(&deps.catalogue, &custom, config),
    }
}

fn check_embedding(body: &CreateAgentRequest) -> Result<(), ServiceError> {
    if let Some(emb) = &body.embedding {
        // Bedrock's empty model selects the documented Titan V2 default; every other
        // remote provider needs an explicit model.
        if emb.model.trim().is_empty() && emb.provider != EmbeddingProvider::Bedrock {
            return Err(ServiceError::invalid("embedding.model is required"));
        }
    }
    Ok(())
}

/// A seam failure, as the command path reports it: a refusal is the `400` it has always
/// been, and an agent that could not be reached is the `500` a command that was not
/// delivered returns.
pub(super) fn command_error(e: crate::error::VizierError) -> ServiceError {
    match crate::agents_client::refusal(&e.0) {
        Some(message) => ServiceError::invalid(message),
        None => ServiceError::Internal(format!("failed to send command: {}", e.0)),
    }
}

/// A seam failure, as the read path reports it: an agent that could not be reached is
/// the `503` the health reads have always returned.
fn unavailable(e: crate::error::VizierError) -> ServiceError {
    ServiceError::Unavailable(e.0)
}

/// Agent settings that need an engine flag, each with whether a config uses it. Document tools
/// are the Office addon, so the integration kinds hold that requirement, not this table.
/// A Cargo flag and whether a config uses what it gates.
type Requirement = (&'static str, fn(&AgentConfig) -> bool);

const CONFIG_REQUIREMENTS: &[Requirement] = &[
    ("addon-docker", |c| matches!(c.tools.shell, Some(crate::config::shell::ShellConfig::Docker(_)))),
    // Only the local engines are compiled behind the flag; the hosted ones work without it.
    ("provider-media", |c| {
        c.tools.tts.enabled && c.tools.tts.settings.provider == crate::schema::agent::TtsProvider::Kokoro
    }),
    ("provider-media", |c| {
        c.tools.stt.enabled && c.tools.stt.settings.provider == crate::schema::agent::SttProvider::Whisper
    }),
];

/// Refuse a setting this build cannot run. One the agent already had is left alone, so an
/// agent moved to a leaner build can still be edited.
fn check_capabilities(config: &AgentConfig, existing: Option<&AgentConfig>) -> Result<(), ServiceError> {
    for (flag, uses) in CONFIG_REQUIREMENTS {
        if crate::build::has_flag(flag) || !uses(config) || existing.is_some_and(uses) {
            continue;
        }
        return Err(ServiceError::missing_flag(flag));
    }
    Ok(())
}

pub async fn create(
    s: &Services,
    who: &Principal,
    body: CreateAgentRequest,
) -> Result<AgentSaved, ServiceError> {
    let (agent_id, config) = prepare_create(who, body)?;
    super::model_limits::check_agent_changes(s.deps(), None, who, &config).await?;
    super::files::check_picture(s, who, config.avatar_url.as_deref(), None).await?;
    if super::agent_file::importing(s.deps(), &agent_id) {
        return Err(id_being_imported(&agent_id));
    }
    let saved = config.clone();

    let summary = s
        .deps()
        .agents
        .create(&agent_id, config)
        .await
        .map_err(command_error)?;
    Ok(saved_with_warnings(s, &saved, summary).await)
}

/// The checks every new agent passes, and its config as it will be stored: owned by `who`, with
/// learning on unless the request says otherwise. Import runs the same ones.
pub(super) fn prepare_create(who: &Principal, body: CreateAgentRequest) -> Result<(String, AgentConfig), ServiceError> {
    check_embedding(&body)?;
    if let Some(profile) = &body.profile {
        check_profile(profile)?;
    }
    crate::access::require(who, crate::access::perm::CREATE)?;

    let agent_id = body.agent_id.clone();
    let mut config = body.into_config();
    if config.tools.shell.is_some() {
        crate::access::require(who, crate::access::perm::SHELL)?;
    }
    check_capabilities(&config, None)?;
    super::agent_patch::whole_models(&config.activities).map_err(ServiceError::invalid)?;
    config.owner_id = Some(who.user_id.clone());
    config.shared_to.clear();
    config.reflection_enabled.get_or_insert(true);
    Ok((agent_id, config))
}

pub(super) fn id_being_imported(agent_id: &str) -> ServiceError {
    ServiceError::Conflict {
        code: Some("id_taken".into()),
        message: format!("An agent with the ID '{agent_id}' is being imported right now"),
        data: None,
    }
}

/// What a live voice call hears and speaks through, to tell whether a save changed it.
fn speech_of(config: &AgentConfig) -> serde_json::Value {
    serde_json::json!([config.tools.stt, config.tools.tts])
}

pub async fn update(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    body: CreateAgentRequest,
) -> Result<AgentSaved, ServiceError> {
    check_embedding(&body)?;

    // Whether the body said anything about live voice, read before `into_config` consumes it.
    // `None` must mean "leave it alone": the agent form does not send the block today, and a save
    // that silently ended a running session would be a bug the person could not see.
    let live_voice = body
        .tools
        .as_ref()
        .and_then(|tools| tools.live_voice.clone());

    let effort = body.effort;
    let activities = (body.activities.clone(), body.dream_provider.clone(), body.dream_model.clone());

    let mut config = body.into_config();

    // Preserve existing owner_id and shared_to when updating
    let existing = load(s, agent_id).await?;
    // A client from before these settings says nothing about them, which must not clear them.
    config.effort = effort.unwrap_or(existing.effort);
    config.activities = existing.activities.clone();
    let (patch, dream_provider, dream_model) = activities;
    patch.unwrap_or_default().apply(dream_provider, dream_model, &mut config.activities);
    super::agent_patch::whole_models(&config.activities).map_err(ServiceError::invalid)?;
    may(who, &existing, AgentAction::EditConfig)?;
    if config.tools.shell != existing.tools.shell {
        may(who, &existing, AgentAction::Shell)?;
    }
    merge_live_voice(&mut config, live_voice, &existing);

    // The face is written by its own call and applies at once; a save of the form never carries
    // it, so it is kept. A body that leaves the picture out keeps the stored one for the same reason.
    config.profile = existing.profile.clone();
    if config.avatar_url.is_none() {
        config.avatar_url = existing.avatar_url.clone();
    }
    super::files::check_picture(s, who, config.avatar_url.as_deref(), existing.avatar_url.as_deref()).await?;
    super::model_limits::check_agent_changes(s.deps(), Some(&existing), who, &config).await?;
    save(s, agent_id, &existing, config).await
}

/// Store `config` over `existing` and start the agent again with it. Who owns the agent and whom
/// it is shared with are never part of a save.
pub(super) async fn save(
    s: &Services,
    agent_id: &str,
    existing: &AgentConfig,
    mut config: AgentConfig,
) -> Result<AgentSaved, ServiceError> {
    check_capabilities(&config, Some(existing))?;
    config.owner_id = existing.owner_id.clone();
    config.shared_to = existing.shared_to.clone();
    // Stored once resolved, so turning dreams off later leaves it as it is.
    config.reflection_enabled.get_or_insert(existing.reflects());
    let saved = config.clone();
    let speech_changed = speech_of(existing) != speech_of(&saved);

    // Turned on: what was said while it was off stays unread. Written before the agent
    // restarts with the setting, and not worth failing the save.
    if !existing.reflects()
        && config.reflects()
        && let Err(e) = crate::learning::run::start_from(&s.deps().storage, agent_id, crate::time::now()).await
    {
        tracing::warn!(agent_id = %agent_id, "could not record where reflection starts: {e}");
    }

    let agent_id = agent_id.to_string();
    let summary = s
        .deps()
        .agents
        .update(&agent_id, config)
        .await
        .map_err(command_error)?;
    // A call that is running hears and speaks through the agent's new settings from its next
    // utterance, rather than the ones it started with.
    if speech_changed {
        s.deps().live_voice.follow_agent(s.deps(), &agent_id, &saved).await;
    }
    Ok(saved_with_warnings(s, &saved, summary).await)
}

pub async fn delete(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    delete_workspace: bool,
) -> Result<String, ServiceError> {
    may(who, &load(s, agent_id).await?, AgentAction::Delete)?;

    let agent_id = agent_id.to_string();
    s.deps()
        .agents
        .delete(&agent_id, delete_workspace)
        .await
        .map_err(command_error)?;
    // Cascading revoke for any active shared chat links of this agent.
    let now = crate::time::now().timestamp_millis();
    let _ = s
        .deps()
        .storage
        .revoke_shares_by_agent(&agent_id, &who.user_id, now)
        .await;

    // The agent's notifications went with it, and it can no longer be checked for who may
    // view it, so every client reloads.
    s.deps().transport.publish_inbox_event(crate::transport::InboxEvent::Stale {
        user: None,
        agent_id: None,
    });
    Ok("deleted".into())
}

pub async fn restart(
    s: &Services,
    who: &Principal,
    agent_id: &str,
) -> Result<AgentHealthStatus, ServiceError> {
    let deps = s.deps();
    let config = match deps.storage.get_agent(agent_id).await {
        Ok(Some(config)) => config,
        Ok(None) => return Err(ServiceError::NotFound("agent not found".into())),
        Err(e) => return Err(internal(e)),
    };
    may(who, &config, AgentAction::EditConfig)?;

    // The restart goes through the seam, like every other operation on an agent.
    match deps.agents.restart(agent_id).await {
        Ok(_) => {}
        Err(e) => {
            let message = match crate::agents_client::refusal(&e.0) {
                Some(message) => message,
                None => return Err(command_error(e)),
            };
            if message.contains("still being created or updated") {
                return Err(ServiceError::Conflict {
                    message,
                    code: None,
                    data: None,
                });
            }
            return Err(ServiceError::invalid(message));
        }
    }

    match deps.agents.health(agent_id).await {
        Ok(status) => Ok(status),
        Err(e) => Err(unavailable(e)),
    }
}

/// The storage query for a usage read, or the `400` refusing it.
fn usage_query(
    agent_id: &str,
    start_date: Option<&str>,
    end_date: Option<&str>,
    activity: Option<&str>,
    kind: Option<&str>,
) -> Result<crate::storage::usage::UsageQuery, ServiceError> {
    let parse = |s: &str| DateTime::parse_from_rfc3339(s).map(|dt| dt.with_timezone(&Local));
    let bad_range = |message: &str| with_code(400, message, "invalid_range");

    let end = match end_date {
        Some(s) => parse(s).map_err(|_| bad_range("end_date is not RFC 3339"))?,
        None => crate::time::now(),
    };
    let start = match start_date {
        Some(s) => parse(s).map_err(|_| bad_range("start_date is not RFC 3339"))?,
        None => end - chrono::Duration::days(30),
    };
    if start > end {
        return Err(bad_range("start_date is after end_date"));
    }
    if end - start > chrono::Duration::days(MAX_USAGE_RANGE_DAYS) {
        return Err(bad_range("the range is longer than 366 days"));
    }
    let activity = match activity.filter(|a| !a.is_empty()) {
        Some(a) => Some(
            a.parse::<crate::schema::usage::UsageActivity>()
                .map_err(|_| with_code(400, format!("unknown activity '{a}'"), "unknown_activity"))?,
        ),
        None => None,
    };
    // Spec 065 FR-015: one kind of call, composing with the activity.
    let kind = match kind.filter(|k| !k.is_empty()) {
        Some(k) => Some(
            k.parse::<crate::schema::usage::UsageKind>()
                .map_err(|_| with_code(400, format!("unknown kind '{k}'"), "unknown_kind"))?,
        ),
        None => None,
    };
    Ok(crate::storage::usage::UsageQuery {
        agent_id: agent_id.to_string(),
        start,
        end,
        activity,
        kind,
        conversation: None,
    })
}

fn not_found_lowercase() -> ServiceError {
    ServiceError::NotFound("agent not found".into())
}

async fn exists(s: &Services, agent_id: &str) -> bool {
    s.deps()
        .storage
        .get_agent(agent_id)
        .await
        .ok()
        .flatten()
        .is_some()
}

pub async fn usage(
    s: &Services,
    _who: &Principal,
    agent_id: &str,
    start_date: Option<&str>,
    end_date: Option<&str>,
    activity: Option<&str>,
    kind: Option<&str>,
) -> Result<crate::schema::usage::UsageReport, ServiceError> {
    if !exists(s, agent_id).await {
        return Err(not_found_lowercase());
    }
    let q = usage_query(agent_id, start_date, end_date, activity, kind)?;
    let deps = s.deps();
    crate::usage::build_report(&deps.storage, &deps.catalogue, &deps.integration_kinds, q)
        .await
        .map_err(internal)
}

#[allow(clippy::too_many_arguments)]
pub async fn usage_conversation(
    s: &Services,
    _who: &Principal,
    agent_id: &str,
    channel: Option<String>,
    topic: Option<String>,
    start_date: Option<&str>,
    end_date: Option<&str>,
    activity: Option<&str>,
    kind: Option<&str>,
    limit: Option<usize>,
) -> Result<crate::schema::usage::ConversationUsage, ServiceError> {
    if !exists(s, agent_id).await {
        return Err(not_found_lowercase());
    }
    let Some(channel) = channel.filter(|c| !c.is_empty()) else {
        return Err(with_code(400, "channel is required", "missing_channel"));
    };
    let limit = limit.unwrap_or(20);
    if !(1..=100).contains(&limit) {
        return Err(with_code(400, "limit must be between 1 and 100", "invalid_limit"));
    }
    let mut q = usage_query(agent_id, start_date, end_date, activity, kind)?;
    q.conversation = Some((channel, topic.filter(|t| !t.is_empty())));
    let deps = s.deps();
    crate::usage::conversation_usage(&deps.storage, &deps.catalogue, &deps.integration_kinds, q, limit)
        .await
        .map_err(internal)
}

/// The most call ids one `GET …/usage/calls` may name.
pub const MAX_USAGE_CALL_IDS: usize = 50;

/// The media records a chat step's `execute_python` calls made, priced.
pub async fn usage_calls(
    s: &Services,
    _who: &Principal,
    agent_id: &str,
    ids: Option<&str>,
) -> Result<crate::schema::usage::MediaCalls, ServiceError> {
    if !exists(s, agent_id).await {
        return Err(not_found_lowercase());
    }
    let ids: Vec<String> = ids
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect();
    if ids.is_empty() || ids.len() > MAX_USAGE_CALL_IDS {
        return Err(with_code(
            400,
            format!("ids must name 1 to {MAX_USAGE_CALL_IDS} call ids"),
            "invalid_ids",
        ));
    }
    let deps = s.deps();
    crate::usage::media_calls(&deps.storage, &deps.catalogue, agent_id, &ids)
        .await
        .map_err(internal)
}

/// The agent, when `who` may do `action` on it.
pub async fn authorize(s: &Services, who: &Principal, agent_id: &str, action: AgentAction) -> Result<AgentConfig, ServiceError> {
    let config = match s.deps().storage.get_agent(agent_id).await {
        Ok(Some(config)) => config,
        Ok(None) => return Err(ServiceError::NotFound(format!("agent {agent_id} not found"))),
        Err(e) => return Err(internal(e)),
    };
    may(who, &config, action)?;
    Ok(config)
}

pub async fn get_sharing(
    s: &Services,
    who: &Principal,
    agent_id: &str,
) -> Result<SharingResponse, ServiceError> {
    let config = load(s, agent_id).await?;
    may(who, &config, AgentAction::ManageSharing)?;
    Ok(sharing_of(s, &config).await)
}

/// The feature limit each grant also needs in the sharee's role.
fn grant_limit(grant: crate::schema::ShareGrant) -> Option<&'static str> {
    use crate::schema::ShareGrant;
    match grant {
        ShareGrant::ShareConversations => Some(crate::access::perm::SHARE_CONVERSATIONS),
        ShareGrant::ModelOverride => Some(crate::access::perm::MODEL_OVERRIDE),
        _ => None,
    }
}

async fn sharing_of(s: &Services, config: &AgentConfig) -> SharingResponse {
    use crate::storage::user::UserStorage;
    let storage = &s.deps().storage;
    let mut shares = Vec::with_capacity(config.shared_to.len());
    for share in &config.shared_to {
        let user = storage.get_user_by_id(&share.user_id).await.ok().flatten();
        let role = match &user {
            Some(u) => storage.get_role(&u.role_id).await.ok().flatten(),
            None => None,
        };
        let unavailable = share
            .grants
            .iter()
            .filter(|g| {
                grant_limit(**g).is_some_and(|limit| {
                    !role.as_ref().is_some_and(|r| r.is_system || r.permissions.iter().any(|p| p == limit))
                })
            })
            .map(|g| g.to_string())
            .collect();
        shares.push(ShareView {
            user_id: share.user_id.clone(),
            username: user.map(|u| u.username),
            preset: share.preset_name().to_string(),
            grants: share.grants.iter().map(|g| g.to_string()).collect(),
            unavailable,
        });
    }
    SharingResponse { shared_to: config.shared_to.iter().map(|s| s.user_id.clone()).collect(), shares }
}

/// What `PUT /agents/{id}/profile` replaces: the generated face and the uploaded picture.
#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct UpdateProfileRequest {
    /// The drawing style. Absent means `sigil`.
    #[serde(default)]
    pub style: Option<crate::schema::agent::ProfileStyle>,
    /// The color slot. Absent means `plain`.
    #[serde(default)]
    pub color: Option<crate::schema::agent::ProfileColor>,
    /// The text the pattern is drawn from, 1 to 64 characters. Absent means the agent's id.
    #[serde(default)]
    pub seed: Option<String>,
    /// The uploaded picture's file reference. Absent or empty means no picture.
    #[serde(default)]
    pub avatar_url: Option<String>,
}

/// What `PUT /agents/{id}/profile` saved.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ProfileSaved {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<AgentProfile>,
    pub avatar_url: Option<String>,
}

/// A seed with its surrounding space gone.
fn clean_profile(mut profile: AgentProfile) -> AgentProfile {
    profile.seed = profile.seed.map(|seed| seed.trim().to_string());
    profile
}

fn check_profile(profile: &AgentProfile) -> Result<(), ServiceError> {
    if let Some(seed) = &profile.seed {
        let seed = seed.trim();
        if seed.is_empty() || seed.chars().count() > crate::schema::agent::PROFILE_SEED_MAX {
            return Err(ServiceError::invalid(format!(
                "The pattern seed must be 1 to {} characters",
                crate::schema::agent::PROFILE_SEED_MAX
            )));
        }
    }
    Ok(())
}

/// Replace the agent's face. It writes the stored config and returns: the agent is not rebuilt
/// and a running turn is not touched, because nothing in the agent reads its profile.
pub async fn update_profile(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    body: UpdateProfileRequest,
) -> Result<ProfileSaved, ServiceError> {
    let mut config = load(s, agent_id).await?;
    may(who, &config, AgentAction::EditConfig)?;

    let profile = clean_profile(AgentProfile {
        style: body.style,
        color: body.color,
        seed: body.seed,
    });
    check_profile(&profile)?;
    config.profile = Some(profile).filter(|profile| !profile.is_empty());
    let picture = body.avatar_url.filter(|url| !url.trim().is_empty());
    super::files::check_picture(s, who, picture.as_deref(), config.avatar_url.as_deref()).await?;
    config.avatar_url = picture;

    s.deps().storage.update_agent(agent_id, &config).await.map_err(internal)?;
    Ok(ProfileSaved {
        profile: config.profile,
        avatar_url: config.avatar_url,
    })
}

pub async fn update_sharing(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    body: UpdateSharingRequest,
) -> Result<SharingResponse, ServiceError> {
    use crate::schema::{Preset, Share};
    use crate::storage::user::UserStorage;
    let mut config = load(s, agent_id).await?;
    may(who, &config, AgentAction::ManageSharing)?;

    let storage = &s.deps().storage;
    let wanted = body
        .add
        .iter()
        .map(|id| (id, None))
        .chain(body.set.iter().map(|set| (&set.user_id, Some(set.preset))));
    for (user_id, preset) in wanted {
        if config.owner_id.as_deref() == Some(user_id.as_str()) || *user_id == who.user_id {
            return Err(ServiceError::invalid("An agent can't be shared with its owner or with yourself"));
        }
        if storage.get_user_by_id(user_id).await.map_err(internal)?.is_none() {
            return Err(ServiceError::invalid(format!("No user {user_id}")));
        }
        match (config.shared_to.iter_mut().find(|s| &s.user_id == user_id), preset) {
            (Some(existing), Some(preset)) => existing.grants = preset.grants(),
            (Some(_), None) => {}
            (None, preset) => config.shared_to.push(Share::new(user_id.clone(), preset.unwrap_or(Preset::Chat))),
        }
    }
    config.shared_to.retain(|share| !body.remove.contains(&share.user_id));

    storage.update_agent(agent_id, &config).await.map_err(internal)?;
    Ok(sharing_of(s, &config).await)
}

/// The ids of the agents whose published health says they failed.
///
/// A missing or expired view reads as *unknown*, never as a stale value, so an agent the
/// fleet says nothing about is simply not failed.
async fn failed_agents(deps: &crate::dependencies::VizierDependencies) -> std::collections::HashSet<String> {
    let Ok(agents) = deps.storage.list_agents().await else {
        return Default::default();
    };
    let mut failed = std::collections::HashSet::new();
    for (id, _) in agents {
        let Some(status) = crate::agents::views::read_health(deps, &id).await else {
            continue;
        };
        if status.state == crate::schema::AgentRunState::Failed {
            failed.insert(id);
        }
    }
    failed
}

pub async fn health(s: &Services, _who: &Principal) -> Result<Vec<AgentHealthStatus>, ServiceError> {
    let deps = s.deps();
    // The health of every agent, read from the views the host published. An agent with no
    // live view is not in the list: its state is unknown, which is not the same as failed.
    let agents = deps.storage.list_agents().await.map_err(internal)?;
    let live = deps.storage.thinking_agents().await.unwrap_or_default();
    let mut statuses = Vec::new();
    for (id, _) in agents {
        let Some(mut status) = crate::agents::views::read_health(deps, &id).await else {
            continue;
        };
        status.live = status.alive && live.contains(&id);
        statuses.push(status);
    }
    Ok(statuses)
}

pub async fn ping(s: &Services, _who: &Principal, agent_id: &str) -> Result<PingResponse, ServiceError> {
    if !exists(s, agent_id).await {
        return Err(not_found_lowercase());
    }
    match s.deps().agents.health(agent_id).await {
        Ok(status) => Ok(PingResponse { alive: status.alive }),
        Err(e) => Err(unavailable(e)),
    }
}

pub async fn chat(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    body: ChatRequest,
) -> Result<ChatResponse, ServiceError> {
    let deps = s.deps();
    let overrides = body.model_override.is_some() || body.effort_override.is_some();
    let who = if overrides {
        s.resolve(&who.user_id, who.method.clone()).await?
    } else {
        who.clone()
    };
    if overrides && !crate::schema::is_webui_channel(&body.channel_id) {
        return Err(ServiceError::Invalid {
            status: 422,
            message: "model override is supported only for WebUI chat channels".into(),
            code: Some("model_override_unsupported".into()),
        });
    }
    if let Some(choice) = &body.model_override {
        let choice = ModelOverride { provider: choice.provider.clone(), model: choice.model.clone() };
        crate::service::catalogue::validate_chat_model_override(deps, &choice).await?;
        let provider = crate::config::provider::ProviderId::parse(&choice.provider)
            .map_err(|e| ServiceError::invalid(e.to_string()))?;
        let allowed = crate::model_access::for_person(&deps.storage, &who.user_id)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!("could not read the role model limit; refusing: {e}");
                crate::model_access::Allowed::Only(Vec::new())
            });
        super::model_limits::check(&allowed, &provider, &choice.model)?;
    }
    let config = match deps.storage.get_agent(agent_id).await {
        Ok(Some(config)) => config,
        Ok(None) => return Err(not_found_lowercase()),
        Err(e) => return Err(ServiceError::Internal(format!("failed to get agent: {}", e))),
    };
    if !can_view_agent(&who, &config) {
        return Err(ServiceError::Forbidden("Access denied".into()));
    }
    if overrides {
        may(&who, &config, AgentAction::OverrideModel)?;
    }
    // A REST chat naming an app channel goes through the same check as its socket.
    super::topics::authorize_web_channel(s, &who, &body.channel_id).await?;

    let transport = deps.transport.clone();
    let session = VizierSession(
        agent_id.to_string(),
        VizierChannelId::from_web(&who.username, &body.channel_id),
        Some(body.topic_id.clone()),
    );

    // A request attachment is a person's upload. Artifact references are created only by the
    // agent/tool response path, so a client cannot ask agent A to read agent B's artifact by id.
    if body.attachments.as_ref().is_some_and(|list| {
        list.iter().any(|attachment| {
            matches!(
                attachment.content,
                crate::schema::VizierAttachmentContent::Artifact { .. }
            )
        })
    }) {
        return Err(ServiceError::Invalid {
            status: 422,
            message: "request attachments must be uploads; artifact references are created by the agent"
                .into(),
            code: None,
        });
    }
    let mut attachments = body.attachments.unwrap_or_default();
    super::files::accept_attachments(s, &who, &mut attachments).await?;

    let request = VizierRequest {
        trace: Default::default(),
        client_tools: vec![],
        client_categories: vec![],
        client: None,
        timestamp: crate::time::now(),
        user: who.username.clone(),
        sender: Some(who.as_sender()),
        content: VizierRequestContent::Chat(body.content),
        effort_override: body.effort_override,
        model_override: body.model_override.map(|choice| ModelOverride {
            provider: choice.provider,
            model: choice.model,
        }),
        platform_message_id: None,
        metadata: serde_json::json!({}),
        attachments,
        expect_audio_reply: None,
        scheduled_task: None,
        background_depth: 0,
        ..Default::default()
    };

    let (response_tx, response_rx) = transport.reply_channel().await.map_err(|e| ServiceError::Internal(format!("failed to open a reply stream: {e}")))?;
    if let Err(err) = transport
        .send_request(session.clone(), request, Some(response_tx))
        .await
    {
        return Err(ServiceError::Internal(format!("failed to send request: {}", err)));
    }

    let timeout_duration = *config.prompt_timeout;
    // The same send-and-await loop the side chat's `ask` uses, mapped to
    // agent_chat's responses.
    match crate::channels::side_chat::await_reply(response_rx, timeout_duration).await {
        Ok(SideChatOutcome::Answered(reply)) => Ok(ChatResponse {
            content: reply.content,
            stats: reply.stats,
            attachments: reply.attachments,
        }),
        Ok(SideChatOutcome::Aborted) => Err(ServiceError::Internal("Agent aborted the request".into())),
        Ok(SideChatOutcome::AgentError { kind, message }) => {
            Err(ServiceError::Internal(format!("{}: {}", kind.label(), message)))
        }
        Ok(SideChatOutcome::NoAgent) => {
            Err(ServiceError::Internal("Agent response channel closed".into()))
        }
        Err(_) => Err(ServiceError::Invalid {
            status: 408,
            message: "Agent response timeout".into(),
            code: None,
        }),
    }
}

pub async fn btw(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    body: BtwRequest,
) -> Result<BtwReply, ServiceError> {
    let deps = s.deps();
    let config = match deps.storage.get_agent(agent_id).await {
        Ok(Some(config)) => config,
        Ok(None) => return Err(not_found_lowercase()),
        Err(e) => return Err(ServiceError::Internal(format!("failed to get agent: {}", e))),
    };
    if !can_view_agent(who, &config) {
        return Err(ServiceError::Forbidden("Access denied".into()));
    }
    super::topics::authorize_web_channel(s, who, &body.channel_id).await?;

    let session = VizierSession(
        agent_id.to_string(),
        VizierChannelId::from_web(&who.username, &body.channel_id),
        Some(body.topic_id.clone()),
    );
    let side_chat = crate::schema::SideChat {
        question: body.question.trim().to_string(),
        turns: body.turns,
    };

    use crate::channels::side_chat::SideChatError;
    let result = crate::channels::side_chat::ask(
        deps,
        session,
        &format!("http:{}", who.username),
        who.username.clone(),
        None,
        side_chat,
        *config.prompt_timeout,
    )
    .await;

    match result {
        Ok(answer) => Ok(BtwReply::Answer(BtwResponse {
            answer: answer.answer,
            stats: answer.stats,
        })),
        Err(SideChatError::Invalid(message)) => Err(ServiceError::Invalid {
            status: 422,
            message,
            code: None,
        }),
        Err(SideChatError::RateLimited { retry_after_secs }) => Ok(BtwReply::RetryAfter {
            secs: retry_after_secs,
        }),
        Err(SideChatError::Timeout) => Err(ServiceError::Invalid {
            status: 408,
            message: "Agent response timeout".into(),
            code: None,
        }),
        Err(SideChatError::Agent { kind, message }) => {
            let text = format!("{kind}: {message}");
            if kind == crate::schema::ErrorKind::AgentUnavailable.label() {
                Err(ServiceError::Unavailable(text))
            } else {
                Err(ServiceError::Internal(text))
            }
        }
    }
}

#[cfg(test)]
mod live_voice_input_tests {
    //! Spec 055: live voice has no switch of its own. An agent that can hear (Speech-to-Text on)
    //! and speak (Text-to-Speech on) offers a call; the `tools.live_voice` block keeps the call's
    //! timings and provider overrides, and a save that leaves it out keeps what was stored.

    use super::*;
    use crate::schema::agent::SttProvider;

    fn body(tools: serde_json::Value) -> CreateAgentRequest {
        serde_json::from_value(serde_json::json!({
            "agent_id": "helper",
            "name": "helper",
            "provider": "openai",
            "model": "gpt",
            "tools": tools,
        }))
        .expect("a request with tools")
    }

    #[test]
    fn an_agent_that_can_hear_offers_a_call() {
        let mut config = body(serde_json::json!({ "tts": true })).into_config();
        assert!(!live_voice_available(&config, LocalSpeech::Server), "a voice alone hears nothing");
        assert_eq!(live_voice_missing(&config), Some("recognizer"));

        config.tools.stt.enabled = true;
        config.tools.tts.enabled = false;
        assert!(live_voice_available(&config, LocalSpeech::Server), "without a voice it answers in text");
        assert_eq!(live_voice_missing(&config), None);
    }

    #[test]
    fn the_old_switch_is_not_read() {
        // A block saved with `enabled: true` before the switch went offers nothing on its own, and
        // `enabled: false` no longer hides a call from an agent that can hear.
        let mut config = body(serde_json::json!({ "live_voice": { "enabled": true } })).into_config();
        assert!(!live_voice_available(&config, LocalSpeech::Server));
        config.tools.live_voice.enabled = false;
        config.tools.stt.enabled = true;
        config.tools.tts.enabled = true;
        assert!(live_voice_available(&config, LocalSpeech::Server));
    }

    #[test]
    fn a_new_speech_model_is_a_speech_change_and_a_rename_is_not() {
        let before = body(serde_json::json!({ "stt": true, "tts": true })).into_config();
        let mut renamed = before.clone();
        renamed.name = "someone else".into();
        assert_eq!(speech_of(&before), speech_of(&renamed));
        let mut new_model = before.clone();
        new_model.tools.stt.settings.model = Some("whisper-large-v3".into());
        assert_ne!(speech_of(&before), speech_of(&new_model));
        let mut new_voice = before.clone();
        new_voice.tools.tts.settings.voice = Some("alloy".into());
        assert_ne!(speech_of(&before), speech_of(&new_voice));
    }

    #[test]
    fn saving_an_agent_without_the_block_keeps_its_timings() {
        // The agent form does not send the block: a save must keep the call's own settings.
        let stored = body(serde_json::json!({
            "live_voice": { "enabled": true, "settings": { "idle_stop_seconds": 30 } }
        }))
        .into_config();
        let mut incoming = body(serde_json::json!({ "fetch": true })).into_config();
        merge_live_voice(&mut incoming, None, &stored);
        assert_eq!(incoming.tools.live_voice.settings.idle_stop_seconds, 30);
    }
}

#[cfg(test)]
mod capability_tests {
    use super::*;
    use crate::config::shell::{DockerShellConfig, ShellConfig};
    use crate::schema::agent::{SttProvider, TtsProvider};

    fn plain() -> AgentConfig {
        serde_json::from_value::<CreateAgentRequest>(serde_json::json!({
            "agent_id": "helper",
            "name": "helper",
            "provider": "openai",
            "model": "gpt",
        }))
        .expect("a request")
        .into_config()
    }

    fn refused_flag(result: Result<(), ServiceError>) -> Option<String> {
        match result {
            Ok(()) => None,
            Err(ServiceError::Unprocessable { code, data, .. }) => {
                assert_eq!(code, "capability_unavailable");
                data["flag"].as_str().map(str::to_string)
            }
            Err(e) => panic!("unexpected refusal: {e}"),
        }
    }

    #[test]
    fn a_docker_shell_needs_addon_docker() {
        let mut config = plain();
        assert_eq!(refused_flag(check_capabilities(&config, None)), None);
        config.tools.shell = Some(ShellConfig::Docker(DockerShellConfig::default()));
        let expected = (!cfg!(feature = "addon-docker")).then(|| "addon-docker".to_string());
        assert_eq!(refused_flag(check_capabilities(&config, None)), expected);
        // Already saved that way: editing the agent is not refused.
        assert_eq!(refused_flag(check_capabilities(&config, Some(&config.clone()))), None);
    }

    #[test]
    fn local_speech_needs_provider_media_and_only_when_switched_on() {
        let expected = (!cfg!(feature = "provider-media")).then(|| "provider-media".to_string());
        let mut config = plain();
        config.tools.tts.settings.provider = TtsProvider::Kokoro;
        config.tools.stt.settings.provider = SttProvider::Whisper;
        assert_eq!(refused_flag(check_capabilities(&config, None)), None, "off: the default provider is no use of it");
        config.tools.tts.enabled = true;
        assert_eq!(refused_flag(check_capabilities(&config, None)), expected);
        config.tools.tts.settings.provider = TtsProvider::Openai;
        config.tools.stt.enabled = true;
        assert_eq!(refused_flag(check_capabilities(&config, None)), expected);
        config.tools.stt.settings.provider = SttProvider::Openai;
        assert_eq!(refused_flag(check_capabilities(&config, None)), None, "hosted speech needs no flag");
    }
}

#[cfg(test)]
mod reflection_setting_tests {
    use std::sync::Arc;

    use super::*;
    use crate::agents_client::{FakeAgentsClient, FakeCall};

    async fn setup() -> (Services, FakeAgentsClient, Principal, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let mut deps = crate::dependencies::VizierDependencies::new(crate::config::VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
        let fake = FakeAgentsClient::new();
        deps.agents = Arc::new(fake.clone());
        let role = crate::storage::user::Role {
            role_id: "r".into(),
            name: "r".into(),
            permissions: vec![crate::access::perm::CREATE.into()],
            is_system: false,
            created_at: crate::time::now(),
            models: None,
        };
        let who = Principal {
            user_id: "ana".into(),
            username: "ana".into(),
            permissions: role.permissions.clone(),
            role,
            method: crate::auth::AuthMethod::Jwt,
        };
        (Services::new(deps), fake, who, dir)
    }

    fn body(extra: serde_json::Value) -> CreateAgentRequest {
        let mut body = serde_json::json!({
            "agent_id": "helper", "name": "Helper", "provider": "dummyplug", "model": "dummyplug"
        });
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(body).unwrap()
    }

    /// What the agent host was last asked to store.
    fn stored(fake: &FakeAgentsClient) -> Option<bool> {
        match fake.last_call() {
            Some(FakeCall::Create { config, .. } | FakeCall::Update { config, .. }) => {
                config.reflection_enabled
            }
            other => panic!("nothing was saved: {other:?}"),
        }
    }

    #[tokio::test]
    async fn learning_turned_on_again_starts_from_then() {
        use crate::storage::state::StateStorage;

        let (s, _fake, who, _dir) = setup().await;
        let storage = &s.deps().storage;
        let since = || async {
            let key = crate::learning::run::since_key("helper");
            storage.get_state(key).await.unwrap()
        };
        let existing = body(serde_json::json!({ "reflection_enabled": false })).into_config();

        save(&s, "helper", &existing, existing.clone()).await.unwrap();
        assert!(since().await.is_none(), "still off");

        let mut on = existing.clone();
        on.reflection_enabled = Some(true);
        save(&s, "helper", &existing, on).await.unwrap();
        assert!(since().await.is_some());
    }

    #[tokio::test]
    async fn learning_is_on_for_a_new_agent_unless_turned_off() {
        let (s, fake, who, _dir) = setup().await;

        create(&s, &who, body(serde_json::json!({}))).await.unwrap();
        assert_eq!(stored(&fake), Some(true));

        create(&s, &who, body(serde_json::json!({ "reflection_enabled": false })))
            .await
            .unwrap();
        assert_eq!(stored(&fake), Some(false));
    }

    #[tokio::test]
    async fn learning_stays_on_when_dreaming_is_turned_off_by_a_save() {
        let (s, fake, who, _dir) = setup().await;
        // Saved before there was such a setting: it follows dreaming.
        let mut old = crate::tests_support::agent_config("helper");
        old.owner_id = Some("ana".into());
        old.dream_enabled = true;
        old.dream_schedule = Some("0 3 * * *".into());
        s.deps().storage.create_agent("helper", &old).await.unwrap();

        update(&s, &who, "helper", body(serde_json::json!({ "dream_enabled": false })))
            .await
            .unwrap();
        assert_eq!(stored(&fake), Some(true));
    }
}
