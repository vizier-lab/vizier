use std::collections::HashMap;

use duration_string::DurationString;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::{ChunkLimits, MemoryLimits};
use crate::config::provider::ProviderId;
use crate::config::shell::ShellConfig;

pub type AgentConfigs = HashMap<String, AgentConfig>;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AgentConfig {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared_to: Vec<super::share::Share>,
    pub system_prompt: Option<String>,
    pub description: Option<String>,
    pub provider: ProviderId,
    pub model: String,
    pub thinking_depth: usize,
    #[serde(default = "default_checkpoint_threshold")]
    pub checkpoint_threshold: f64,
    pub tools: AgentToolsConfig,
    pub silent_read_initiative_chance: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_documents: Option<Vec<String>>,
    pub prompt_timeout: DurationString,
    #[serde(skip)]
    pub documents: Vec<String>,
    pub heartbeat_interval: DurationString,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<String>,
    /// Whether it learns from each chat once the chat is quiet. `None` in a config saved before
    /// there was such a setting; read it through [`Self::reflects`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflection_enabled: Option<bool>,
    #[serde(default)]
    pub dream_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dream_schedule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dream_provider: Option<ProviderId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dream_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    /// How the agent's generated face looks. Absent means the plain sigil drawn from its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<AgentProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding: Option<EmbeddingConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indexer: Option<IndexerConfig>,
    /// Passage sizing bounds used when this agent's memories are chunked.
    #[serde(default)]
    pub chunking: ChunkLimits,
    /// Size bounds for one memory's content. Ordinary
    /// memories use this pair; the identity document uses [`MemoryLimits::identity`].
    #[serde(default)]
    pub limits: MemoryLimits,
    /// Budget for the related-memory block injected into each turn.
    #[serde(default)]
    pub auto_context: AutoContextConfig,
    /// How a failed completion call is retried, and how long one attempt may take (#41).
    #[serde(default)]
    pub completion_retry: CompletionRetryConfig,
}

impl AgentConfig {
    /// Whether it learns from its chats. A config without the setting follows dreaming.
    pub fn reflects(&self) -> bool {
        self.reflection_enabled.unwrap_or(self.dream_enabled)
    }
}

fn default_checkpoint_threshold() -> f64 {
    0.8
}

/// How an agent's face is drawn when it has no uploaded picture. Every member is optional: an
/// agent can set one thing and leave the rest to the defaults.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentProfile {
    /// The drawing style. Absent means `sigil`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<ProfileStyle>,
    /// The color slot. The viewer's theme decides the shade. Absent means `plain`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ProfileColor>,
    /// The text the pattern is drawn from, 1 to 64 characters. Absent means the agent's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
}

impl AgentProfile {
    /// Nothing set: the same as having no profile at all.
    pub fn is_empty(&self) -> bool {
        self.style.is_none() && self.color.is_none() && self.seed.is_none()
    }
}

/// The longest pattern seed, in characters.
pub const PROFILE_SEED_MAX: usize = 64;

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ProfileStyle {
    Sigil,
    Bauhaus,
    Ring,
    Pixel,
}

/// A slot in the theme's accent palette, or `plain` for no color.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ProfileColor {
    Plain,
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    Magenta,
}

/// Retries for transient provider failures (rate limits, 5xx, dropped connections). Never
/// applied to errors that would fail the same way again, such as a bad key or a bad request.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CompletionRetryConfig {
    /// Attempts in all, the first included. 1 disables retrying.
    #[serde(default = "default_retry_max_attempts")]
    pub max_attempts: u32,
    /// Wait before the first retry; doubled for each later one, with jitter.
    #[serde(default = "default_retry_base_delay")]
    pub base_delay: DurationString,
    #[serde(default = "default_retry_max_delay")]
    pub max_delay: DurationString,
    /// How long one attempt may take before it is abandoned and retried. A turn's
    /// `prompt_timeout` still bounds the attempts together.
    #[serde(default = "default_retry_attempt_timeout")]
    pub attempt_timeout: DurationString,
}

impl Default for CompletionRetryConfig {
    fn default() -> Self {
        Self {
            max_attempts: default_retry_max_attempts(),
            base_delay: default_retry_base_delay(),
            max_delay: default_retry_max_delay(),
            attempt_timeout: default_retry_attempt_timeout(),
        }
    }
}

fn default_retry_max_attempts() -> u32 {
    4
}

fn default_retry_base_delay() -> DurationString {
    std::time::Duration::from_secs(1).into()
}

fn default_retry_max_delay() -> DurationString {
    std::time::Duration::from_secs(30).into()
}

fn default_retry_attempt_timeout() -> DurationString {
    std::time::Duration::from_secs(300).into()
}

/// What the per-turn related-memory lookup is allowed to spend, budgeted separately per request
/// kind. `SilentRead` fires for every non-mention message in a Discord guild channel and every
/// Telegram group message, so its cost scales with channel traffic rather than with conversation
/// volume — it defaults to zero and `Chat` does not.
#[derive(Debug, Serialize, Deserialize, Clone, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AutoContextConfig {
    /// Passages injected on the `Chat` / `AudioChat` path.
    #[serde(default = "default_auto_context_chat_passages")]
    pub chat_passages: usize,
    /// Passages injected on the `SilentRead` path. Zero disables retrieval there entirely.
    #[serde(default)]
    pub silent_read_passages: usize,
    /// Relevance floor for automatic context, independent of and stricter than the search
    /// threshold.
    #[serde(default = "default_auto_context_threshold")]
    pub threshold: f64,
    /// Total byte budget for the assembled block, spent in rank order.
    #[serde(default = "default_auto_context_size_cap")]
    pub size_cap: usize,
    /// How many passages one document may contribute to a single turn.
    #[serde(default = "default_auto_context_per_document")]
    pub per_document: usize,
}

fn default_auto_context_chat_passages() -> usize {
    5
}

/// **0.45**, revised down from a provisional 0.6 after measuring a real index (quickstart Step 3).
///
/// Against fastembed `all-MiniLM-L6-v2`, genuine topical matches scored 0.30–0.49 and unrelated
/// queries 0.04–0.08. **Nothing in that corpus reached 0.6 at all**, so 0.6 would have left this
/// block empty on every turn — safe, because FR-026 omits the section entirely rather than filling
/// it, but it would have meant the per-turn half of this feature never fired in practice while
/// looking configured.
///
/// 0.45 fires only on the strong end of the observed match range, which is the intent: five
/// passages cost roughly 15x the ten titles they replaced, so the saving comes entirely from how
/// often the block is *correctly empty* (SC-010 wants that on at least 70% of real messages). It
/// stays stricter than `SEARCH_THRESHOLD` (0.20) as FR-023 requires.
///
/// This is calibrated to one embedding model on one corpus. Deriving it per deployment by replaying
/// stored session history (research Decision 10, task T051) is still the right way to settle it, and
/// `HistoryStorage` already persists what that needs.
fn default_auto_context_threshold() -> f64 {
    0.45
}

fn default_auto_context_size_cap() -> usize {
    6000
}

fn default_auto_context_per_document() -> usize {
    2
}

impl Default for AutoContextConfig {
    fn default() -> Self {
        Self {
            chat_passages: default_auto_context_chat_passages(),
            silent_read_passages: 0,
            threshold: default_auto_context_threshold(),
            size_cap: default_auto_context_size_cap(),
            per_document: default_auto_context_per_document(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct AgentToolsConfig {
    pub timeout: DurationString,
    #[serde(default)]
    pub shell: Option<ShellConfig>,
    #[serde(default)]
    pub fetch: ToolConfig<()>,
    #[serde(default)]
    pub http_client: ToolConfig<()>,
    #[serde(default)]
    pub tts: ToolConfig<TtsToolSettings>,
    #[serde(default)]
    pub stt: ToolConfig<SttToolSettings>,
    /// Live voice: its own switch, independent of `stt.enabled` and
    /// `tts.enabled`. Absent from a stored agent, it reads `enabled: false` and the
    /// defaults below, so that agent behaves exactly as it does today.
    #[serde(default)]
    pub live_voice: ToolConfig<LiveVoiceSettings>,
    #[serde(default)]
    pub read_image: ToolConfig<ReadImageToolSettings>,
    #[serde(default)]
    pub image_gen: ToolConfig<ImageGenToolSettings>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ToolConfig<Settings> {
    pub enabled: bool,
    pub settings: Settings,
}

/// How long a silence ends what the person was saying, by default. 1.4 s: 0.8 s cut people
/// off at a breath or a pause to think.
pub const END_OF_UTTERANCE_MS: u32 = 1400;

/// The default before 2026-11-21, which agents saved then still carry. Read as the new default,
/// since nobody chose it (#82).
pub const OLD_END_OF_UTTERANCE_MS: u32 = 800;

/// The live voice session's settings (`specs/055-live-voice` data model §5).
///
/// A call hears and speaks through the agent's own `stt` / `tts` settings; it has no recogniser or
/// voice of its own. A row saved with the `stt`/`tts` keys an earlier draft had still loads (unknown
/// keys are ignored) and drops them on its next save. The three numbers are the spec's defaults,
/// exposed so the plan's budgets can be tuned without a rebuild.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct LiveVoiceSettings {
    /// FR-029: a session with no utterance for this long ends itself.
    pub idle_stop_seconds: u64,
    /// FR-010: one utterance is capped here; the server enforces it.
    pub max_utterance_seconds: u32,
    /// FR-010: the client's end-of-utterance hangover.
    pub end_of_utterance_ms: u32,
}

impl Default for LiveVoiceSettings {
    fn default() -> Self {
        Self {
            idle_stop_seconds: 180,
            max_utterance_seconds: 60,
            end_of_utterance_ms: END_OF_UTTERANCE_MS,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct EmbeddingConfig {
    pub provider: EmbeddingProvider,
    pub model: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, Default, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum EmbeddingProvider {
    #[default]
    Local,
    Openrouter,
    Ollama,
    Openai,
    Gemini,
    Voyageai,
    Mistral,
    Together,
    Cohere,
    Copilot,
    Bedrock,
    /// The offline test provider: local, free, deterministic.
    Dummyplug,
}

impl EmbeddingProvider {
    /// Whose saved credentials this feature uses (data-model §8).
    pub fn credentials(&self) -> Option<ProviderId> {
        Some(match self {
            Self::Local | Self::Dummyplug => return None,
            Self::Openrouter => ProviderId::OPENROUTER,
            Self::Ollama => ProviderId::OLLAMA,
            Self::Openai => ProviderId::OPENAI,
            Self::Gemini => ProviderId::GOOGLE,
            Self::Voyageai => ProviderId::VOYAGEAI,
            Self::Mistral => ProviderId::MISTRAL,
            Self::Together => ProviderId::TOGETHERAI,
            Self::Cohere => ProviderId::COHERE,
            Self::Copilot => ProviderId::GITHUB_COPILOT,
            Self::Bedrock => ProviderId::AMAZON_BEDROCK,
        })
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Openrouter => "openrouter",
            Self::Ollama => "ollama",
            Self::Openai => "openai",
            Self::Gemini => "gemini",
            Self::Voyageai => "voyageai",
            Self::Mistral => "mistral",
            Self::Together => "together",
            Self::Cohere => "cohere",
            Self::Copilot => "copilot",
            Self::Bedrock => "bedrock",
            Self::Dummyplug => "dummyplug",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct IndexerConfig {
    #[serde(default)]
    pub kind: IndexerKind,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, Default, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum IndexerKind {
    #[default]
    Sqlite,
}

impl IndexerKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, Default, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TtsProvider {
    Openai,
    Openrouter,
    Elevenlabs,
    Xai,
    Hyperbolic,
    #[default]
    Kokoro,
    /// The offline test provider: local, free, deterministic.
    Dummyplug,
}

impl TtsProvider {
    /// Whose saved credentials this feature uses (data-model §8).
    pub fn credentials(&self) -> Option<ProviderId> {
        Some(match self {
            Self::Openai => ProviderId::OPENAI,
            Self::Openrouter => ProviderId::OPENROUTER,
            Self::Elevenlabs => ProviderId::ELEVENLABS,
            Self::Xai => ProviderId::XAI,
            Self::Hyperbolic => ProviderId::HYPERBOLIC,
            Self::Kokoro | Self::Dummyplug => return None,
        })
    }

    pub fn default_voice(&self) -> &str {
        match self {
            Self::Openai => "alloy",
            // `alloy` is an OpenAI voice; Kokoro publishes `af_alloy`.
            Self::Openrouter => "af_alloy",
            Self::Elevenlabs => "pqHfZKP75CvOlQylNhV4",
            Self::Xai | Self::Hyperbolic | Self::Dummyplug => "default",
            Self::Kokoro => "af",
        }
    }

    /// The model used when the setting leaves it empty.
    pub fn default_model(&self) -> &str {
        match self {
            Self::Openai => "tts-1",
            Self::Openrouter => "hexgrad/kokoro-82m",
            Self::Elevenlabs => "eleven_multilingual_v2",
            Self::Xai => "grok-2-tts",
            Self::Hyperbolic => "Melo-TTS",
            Self::Kokoro => "Kokoro-82M",
            Self::Dummyplug => "dummyplug-speech",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(default)]
pub struct TtsToolSettings {
    pub provider: TtsProvider,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f32>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, Default, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SttProvider {
    Openai,
    Openrouter,
    Elevenlabs,
    Groq,
    Mistral,
    Huggingface,
    Gemini,
    #[default]
    Whisper,
    /// The offline test provider: local, free, deterministic.
    Dummyplug,
}

impl SttProvider {
    /// Whose saved credentials this feature uses (data-model §8).
    pub fn credentials(&self) -> Option<ProviderId> {
        Some(match self {
            Self::Openai => ProviderId::OPENAI,
            Self::Openrouter => ProviderId::OPENROUTER,
            Self::Elevenlabs => ProviderId::ELEVENLABS,
            Self::Groq => ProviderId::GROQ,
            Self::Mistral => ProviderId::MISTRAL,
            Self::Huggingface => ProviderId::HUGGINGFACE,
            Self::Gemini => ProviderId::GOOGLE,
            Self::Whisper | Self::Dummyplug => return None,
        })
    }

    pub fn default_model(&self) -> &str {
        match self {
            Self::Openai => "whisper-1",
            Self::Openrouter => "openai/whisper-large-v3",
            Self::Elevenlabs => "scribe_v1",
            Self::Groq => "whisper-large-v3",
            Self::Mistral => "voxtral-mini-2507",
            Self::Huggingface => "openai/whisper-large-v3",
            Self::Gemini => "gemini-1.5-flash",
            Self::Whisper => "ggml-small",
            Self::Dummyplug => "dummyplug-transcribe",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(default)]
pub struct SttToolSettings {
    pub provider: SttProvider,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(default)]
pub struct ReadImageToolSettings {
    pub provider: Option<ProviderId>,
    pub model: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, Default, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ImageGenProvider {
    #[default]
    Openai,
    Openrouter,
    Xai,
    Huggingface,
    Hyperbolic,
    Bedrock,
    Venice,
    /// Together AI; spelled `together` like the embedding provider.
    Together,
    /// The offline test provider: local, free, deterministic.
    Dummyplug,
}

impl ImageGenProvider {
    /// Whose saved credentials this feature uses (data-model §8).
    pub fn credentials(&self) -> Option<ProviderId> {
        Some(match self {
            Self::Dummyplug => return None,
            Self::Openai => ProviderId::OPENAI,
            Self::Openrouter => ProviderId::OPENROUTER,
            Self::Xai => ProviderId::XAI,
            Self::Huggingface => ProviderId::HUGGINGFACE,
            Self::Hyperbolic => ProviderId::HYPERBOLIC,
            Self::Bedrock => ProviderId::AMAZON_BEDROCK,
            Self::Venice => ProviderId::VENICE,
            Self::Together => ProviderId::TOGETHERAI,
        })
    }

    pub fn default_model(&self) -> &str {
        match self {
            Self::Openai => "dall-e-3",
            Self::Openrouter => "bytedance-seed/seedream-4.5",
            Self::Xai => "grok-2-image-1212",
            Self::Huggingface => "stabilityai/stable-diffusion-xl-base-1.0",
            Self::Hyperbolic => "SDXL1.0-base",
            Self::Bedrock => crate::llm::media::bedrock::DEFAULT_IMAGE_MODEL,
            // The model Venice marks `eliza-default` in its public image list.
            Self::Venice => "venice-sd35",
            Self::Together => "black-forest-labs/FLUX.1-schnell",
            Self::Dummyplug => "dummyplug-image",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(default)]
pub struct ImageGenToolSettings {
    pub provider: ImageGenProvider,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
}

#[cfg(test)]
mod removed_python_config_tests {
    use super::*;

    /// Integration settings moved off the agent: a row saved before
    /// still loads, and the moved keys are dropped when it is next saved.
    #[test]
    fn records_saved_with_the_moved_integration_fields_still_load() {
        let config: AgentConfig = serde_json::from_value(serde_json::json!({
            "name": "a", "system_prompt": null, "description": null, "provider": "dummyplug",
            "model": "m", "thinking_depth": 1, "silent_read_initiative_chance": 0.0,
            "prompt_timeout": "1m", "heartbeat_interval": "1m",
            "discord_token": "x", "telegram_token": "y",
            "tools": {
                "timeout": "30s",
                "discord": {"enabled": true, "settings": null},
                "brave_search": {"enabled": true, "settings": {"api_key": "k"}},
                "mcp_servers": {"fs": {"host": "http", "uri": "http://x"}}
            }
        }))
        .unwrap();
        let saved = serde_json::to_string(&config).unwrap();
        for key in ["discord_token", "telegram_token", "brave_search", "mcp_servers", "\"discord\""] {
            assert!(!saved.contains(key), "{key} survived: {saved}");
        }
    }

    #[test]
    fn records_saved_with_the_removed_python_switches_still_load() {
        let tools: Result<AgentToolsConfig, _> = serde_json::from_str(
            r#"{"timeout": "30s", "python": {"enabled": false, "code_mode": false}}"#,
        );
        assert!(tools.is_ok(), "{tools:?}");
    }
}

#[cfg(test)]
mod media_provider_tests {
    use super::*;

    /// Spec 028 (data-model §7): the OpenRouter media variants and the defaults every empty
    /// override falls back to. The catalogue (`catalogue/media.rs`) delegates to these values.
    #[test]
    fn openrouter_is_selectable_for_every_media_capability() {
        assert_eq!(SttProvider::Openrouter.credentials(), Some(ProviderId::OPENROUTER));
        assert_eq!(ImageGenProvider::Openrouter.credentials(), Some(ProviderId::OPENROUTER));
        assert_eq!(TtsProvider::Openrouter.credentials(), Some(ProviderId::OPENROUTER));

        assert_eq!(SttProvider::Openrouter.default_model(), "openai/whisper-large-v3");
        assert_eq!(ImageGenProvider::Openrouter.default_model(), "bytedance-seed/seedream-4.5");
        assert_eq!(TtsProvider::Openrouter.default_model(), "hexgrad/kokoro-82m");
    }

    #[test]
    fn the_tts_default_model_keeps_every_provider() {
        let models: Vec<_> = [
            TtsProvider::Openai,
            TtsProvider::Openrouter,
            TtsProvider::Elevenlabs,
            TtsProvider::Xai,
            TtsProvider::Hyperbolic,
            TtsProvider::Kokoro,
        ]
        .into_iter()
        .map(|p| p.default_model().to_string())
        .collect();
        assert_eq!(
            models,
            vec![
                "tts-1",
                "hexgrad/kokoro-82m",
                "eleven_multilingual_v2",
                "grok-2-tts",
                "Melo-TTS",
                "Kokoro-82M",
            ]
        );
    }

    #[test]
    fn local_media_providers_use_the_whisper_rs_and_any_tts_artifacts() {
        assert_eq!(SttProvider::Whisper.default_model(), "ggml-small");
        assert_eq!(TtsProvider::Kokoro.default_model(), "Kokoro-82M");
        // A voice id saved for sherpa keeps its meaning at the provider layer.
        assert_eq!(TtsProvider::Kokoro.default_voice(), "af");
    }

    /// A saved agent keeps loading: the new variants are additive, and the old values mean
    /// what they did.
    #[test]
    fn media_settings_round_trip_with_openrouter() {
        let stt: SttToolSettings =
            serde_json::from_str(r#"{"provider": "openrouter", "model": null, "language": "en"}"#).unwrap();
        assert_eq!(stt.provider, SttProvider::Openrouter);
        let image: ImageGenToolSettings =
            serde_json::from_str(r#"{"provider": "openrouter", "model": "x", "size": "2K"}"#).unwrap();
        assert_eq!(image.provider, ImageGenProvider::Openrouter);
        let json = serde_json::to_string(&image).unwrap();
        assert!(json.contains(r#""provider":"openrouter""#), "{json}");
        assert_eq!(serde_json::from_str::<SttProvider>(r#""openai""#).unwrap(), SttProvider::Openai);
    }

    /// Venice and Together use their providers' saved keys and serialize as `venice` and
    /// `together` (the embedding provider's spelling).
    #[test]
    fn venice_and_together_generate_images_with_their_own_keys() {
        assert_eq!(ImageGenProvider::Venice.credentials(), Some(ProviderId::VENICE));
        assert_eq!(ImageGenProvider::Together.credentials(), Some(ProviderId::TOGETHERAI));
        assert_eq!(ImageGenProvider::Venice.default_model(), "venice-sd35");
        assert_eq!(
            ImageGenProvider::Together.default_model(),
            "black-forest-labs/FLUX.1-schnell"
        );
        assert_eq!(
            serde_json::from_str::<ImageGenProvider>(r#""venice""#).unwrap(),
            ImageGenProvider::Venice
        );
        assert_eq!(
            serde_json::from_str::<ImageGenProvider>(r#""together""#).unwrap(),
            ImageGenProvider::Together
        );
    }

    /// FR-040: a stored agent without the block behaves exactly as it does today, and a partial
    /// block fills in the spec's documented defaults.
    #[test]
    fn live_voice_is_off_and_defaulted_until_it_is_configured() {
        let without: AgentToolsConfig =
            serde_json::from_str(r#"{"timeout": "60s"}"#).unwrap();
        assert!(!without.live_voice.enabled, "absent means off");
        assert_eq!(without.live_voice.settings.idle_stop_seconds, 180);
        assert_eq!(without.live_voice.settings.max_utterance_seconds, 60);
        assert_eq!(without.live_voice.settings.end_of_utterance_ms, END_OF_UTTERANCE_MS);

        let partial: AgentToolsConfig = serde_json::from_str(
            r#"{"timeout": "60s", "live_voice": {"enabled": true, "settings": {"idle_stop_seconds": 30}}}"#,
        )
        .unwrap();
        assert!(partial.live_voice.enabled);
        assert_eq!(partial.live_voice.settings.idle_stop_seconds, 30);
        // The fields the block did not name keep their defaults.
        assert_eq!(partial.live_voice.settings.max_utterance_seconds, 60);
        assert_eq!(partial.live_voice.settings.end_of_utterance_ms, END_OF_UTTERANCE_MS);

        // Its own switch: the speech tools stay off, and the session is on regardless.
        assert!(!partial.stt.enabled);
        assert!(!partial.tts.enabled);

        // A row saved with the old per-call recogniser still loads; the keys are dropped.
        let old: AgentToolsConfig = serde_json::from_str(
            r#"{"timeout": "60s", "live_voice": {"enabled": true, "settings": {"stt": {"provider": "openrouter"}, "idle_stop_seconds": 30}}}"#,
        )
        .unwrap();
        assert_eq!(old.live_voice.settings.idle_stop_seconds, 30);
        let saved = serde_json::to_string(&old.live_voice.settings).unwrap();
        assert!(!saved.contains("stt"), "{saved}");
    }

    #[test]
    fn bedrock_is_selectable_for_embeddings_and_images_with_documented_defaults() {
        assert_eq!(
            EmbeddingProvider::Bedrock.credentials(),
            Some(ProviderId::AMAZON_BEDROCK)
        );
        assert_eq!(EmbeddingProvider::Bedrock.display_name(), "bedrock");
        assert_eq!(
            crate::llm::media::bedrock::DEFAULT_EMBEDDING_MODEL,
            "amazon.titan-embed-text-v2:0"
        );

        assert_eq!(
            ImageGenProvider::Bedrock.credentials(),
            Some(ProviderId::AMAZON_BEDROCK)
        );
        assert_eq!(
            ImageGenProvider::Bedrock.default_model(),
            "amazon.nova-canvas-v1:0"
        );

        // Saved agents keep loading; the new values serialise as their snake_case names.
        assert_eq!(
            serde_json::from_str::<EmbeddingProvider>(r#""bedrock""#).unwrap(),
            EmbeddingProvider::Bedrock
        );
        assert_eq!(
            serde_json::from_str::<ImageGenProvider>(r#""bedrock""#).unwrap(),
            ImageGenProvider::Bedrock
        );
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    fn stored(extra: serde_json::Value) -> AgentConfig {
        let mut config = serde_json::json!({
            "name": "a", "system_prompt": null, "description": null, "provider": "dummyplug",
            "model": "m", "thinking_depth": 1, "silent_read_initiative_chance": 0.0,
            "prompt_timeout": "1m", "heartbeat_interval": "1m", "tools": {"timeout": "30s"}
        });
        config.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        serde_json::from_value(config).unwrap()
    }

    /// An agent saved before profiles existed loads with none, and saving it writes none.
    #[test]
    fn an_agent_saved_before_profiles_has_none_and_stays_without() {
        let config = stored(serde_json::json!({}));
        assert!(config.profile.is_none());
        assert!(!serde_json::to_string(&config).unwrap().contains("profile"));
    }

    #[test]
    fn a_profile_round_trips_and_leaves_out_what_it_does_not_set() {
        let config = stored(serde_json::json!({"profile": {"style": "pixel", "color": "cyan"}}));
        let profile = config.profile.clone().unwrap();
        assert_eq!(profile.style, Some(ProfileStyle::Pixel));
        assert_eq!(profile.color, Some(ProfileColor::Cyan));
        assert_eq!(profile.seed, None);
        let saved = serde_json::to_value(&config).unwrap();
        assert_eq!(saved["profile"], serde_json::json!({"style": "pixel", "color": "cyan"}));
    }

    #[test]
    fn an_unknown_style_or_color_is_not_stored() {
        for bad in [r#"{"style": "marble"}"#, r#"{"style": "sunset"}"#, r#"{"color": "teal"}"#] {
            assert!(serde_json::from_str::<AgentProfile>(bad).is_err(), "{bad}");
        }
        assert!(AgentProfile::default().is_empty());
    }
}
