use std::num::NonZeroUsize;
use std::{
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub mod base_url;
pub mod embedding;
pub mod fleet;
pub mod provider;
pub mod shell;
pub mod storage;
pub mod tools;

use crate::{
    config::{
        storage::{ObjectsConfig, StorageConfig},
    },
    constant,
};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ChannelsConfig {
    pub http: Option<HTTPChannelConfig>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct HTTPChannelConfig {
    pub port: u32,
    pub jwt_secret: String,
    #[serde(default = "default_jwt_expiry")]
    pub jwt_expiry_hours: u64,
    #[serde(default = "default_ws_idle_timeout_secs")]
    pub ws_idle_timeout_secs: u64,
    /// Allowed browser origins; `None` allows any (the server's behaviour).
    #[serde(default)]
    pub cors_origins: Option<Vec<String>>,
    /// Address to bind; `None` binds every interface (the server's behaviour).
    #[serde(default)]
    pub host: Option<String>,
}

fn default_jwt_expiry() -> u64 {
    720 // 30 days
}

fn default_ws_idle_timeout_secs() -> u64 {
    300 // 5 minutes
}

/// Passage sizing bounds for the memory chunker (`src/storage/chunk.rs`). Byte-denominated
/// rather than token-denominated so the chunker stays synchronous and provider-agnostic — no
/// tokenizer dependency. `target_size` is what the packer aims for, `min_size` is a constraint
/// that overrides boundary preference, and `max_size` is a hard ceiling except where an
/// indivisible block is permitted to overflow it.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct ChunkLimits {
    #[serde(default = "default_chunk_target_size")]
    pub target_size: usize,
    #[serde(default = "default_chunk_min_size")]
    pub min_size: usize,
    #[serde(default = "default_chunk_max_size")]
    pub max_size: usize,
}

fn default_chunk_target_size() -> usize {
    1200
}

fn default_chunk_min_size() -> usize {
    400
}

fn default_chunk_max_size() -> usize {
    2400
}

impl Default for ChunkLimits {
    fn default() -> Self {
        Self {
            target_size: default_chunk_target_size(),
            min_size: default_chunk_min_size(),
            max_size: default_chunk_max_size(),
        }
    }
}

/// Size bounds for one memory document's **content** (specs/043-unify-core-and-memory,
/// FR-016/FR-019/FR-022/FR-023). Both values are denominated in bytes of the markdown body
/// only — never the serialised file, whose frontmatter carries titles, tags, links and
/// timestamps the system rewrites.
///
/// `content_cap` refuses a write; `warn_at` only warns, so a document may legitimately sit
/// between them. Sits beside [`ChunkLimits`] so it rides the same per-agent config plumbing a
/// memory write already receives.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct MemoryLimits {
    /// Hard ceiling: content larger than this is refused, never truncated.
    #[serde(default = "default_content_cap")]
    pub content_cap: usize,
    /// Soft limit: content larger than this still writes, and the result carries a warning.
    /// Values above `content_cap` are treated as `content_cap` (no warning band).
    #[serde(default = "default_warn_at")]
    pub warn_at: usize,
}

fn default_content_cap() -> usize {
    8192
}

fn default_warn_at() -> usize {
    4096
}

impl Default for MemoryLimits {
    fn default() -> Self {
        Self {
            content_cap: default_content_cap(),
            warn_at: default_warn_at(),
        }
    }
}

impl MemoryLimits {
    /// The tighter pair the identity document is held to, because it is paid for on every
    /// turn. Selected by address, not by a second config field (data-model rule 8).
    pub fn identity() -> Self {
        Self {
            content_cap: 4096,
            warn_at: 1536,
        }
    }

    /// The soft limit actually applied. A pair where `warn_at > content_cap` is a config
    /// mistake, and it degrades to "no warning band" rather than erroring — a bad value must
    /// never break writes (data-model rule 7).
    pub fn warn_threshold(&self) -> usize {
        self.warn_at.min(self.content_cap)
    }

    /// True when `len` exceeds the ceiling.
    pub fn exceeds_cap(&self, len: usize) -> bool {
        len > self.content_cap
    }

    /// True when `len` is over the soft limit but still at or under the ceiling, so the write
    /// succeeds and carries a warning.
    pub fn warns_at(&self, len: usize) -> bool {
        len > self.warn_threshold() && !self.exceeds_cap(len)
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct VizierConfig {
    #[serde(skip)]
    pub workspace: String,
    /// Removed in spec 015: providers are configured in Settings › Providers or
    /// through their environment variables. A leftover section is read only to warn about it.
    #[serde(default, skip_serializing)]
    pub providers: Option<serde_yaml::Value>,
    pub storage: StorageConfig,
    /// Where file bytes live; local workspace files unless configured.
    #[serde(default)]
    pub objects: ObjectsConfig,
    pub channels: ChannelsConfig,
    #[serde(default = "default_worker_threads")]
    pub worker_threads: usize,
    /// The model catalogue's lazy refresh (spec 015, data-model §10).
    #[serde(default)]
    pub catalogue: CatalogueConfig,
    /// Subagents as temporary workers.
    #[serde(default)]
    pub subagents: SubagentsConfig,
    /// Triggers.
    #[serde(default)]
    pub triggers: TriggersConfig,
    /// Learning from chats once they are quiet.
    #[serde(default)]
    pub reflection: ReflectionConfig,
    /// Files people upload.
    #[serde(default)]
    pub uploads: UploadsConfig,
    /// Where Vizier's own speech models run.
    #[serde(default)]
    pub local_speech: LocalSpeech,
    /// Deleting old conversations and files. Off unless set; the desktop app keeps its own.
    #[serde(default)]
    pub cleanup: crate::schema::cleanup::CleanupConfig,
    /// Plugins: programs and scripts an administrator installs.
    #[serde(default)]
    pub plugins: PluginsConfig,
    /// Trusted reverse proxy addresses or CIDRs for forwarded headers.
    #[serde(default)]
    pub trusted_proxies: Vec<String>,
    /// The public address people reach this instance at, e.g. `https://vizier.example.com`
    /// (no trailing `/`). Read by the `/connect` link; also kept for sign-in
    /// redirects and push notifications. Checked by [`base_url::normalize`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// How this node joins a cluster. `None` is a node that is the whole deployment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fleet: Option<fleet::FleetConfig>,
}

/// Subagents.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct SubagentsConfig {
    /// How deep workers may hire workers. `1`: only the main agent spawns (a worker is at depth
    /// 1 and is offered no management tool). Raise it to let workers hire their own.
    #[serde(default = "default_subagents_max_depth")]
    pub max_depth: u8,
}

fn default_subagents_max_depth() -> u8 {
    1
}

impl Default for SubagentsConfig {
    fn default() -> Self {
        Self {
            max_depth: default_subagents_max_depth(),
        }
    }
}

/// What plugins may do on this server, whatever a role allows.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct PluginsConfig {
    /// Off starts no plugin at all. Agents that need a required guard don't run then.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Off refuses plugins that have to be built on this server.
    #[serde(default = "yes")]
    pub allow_builds: bool,
}

fn yes() -> bool {
    true
}

impl Default for PluginsConfig {
    fn default() -> Self {
        Self { enabled: true, allow_builds: true }
    }
}

/// Where Vizier's own speech models (Whisper, Kokoro) run. Hosted speech providers don't depend
/// on it.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum LocalSpeech {
    /// On the server, or on the worker that runs the agent.
    #[default]
    Server,
    /// In the desktop app of the person talking. Servers never download or load a speech model.
    Device,
}

/// Files people upload.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct UploadsConfig {
    /// The largest file accepted, in MB. `0`: no limit.
    #[serde(default = "default_max_upload_mb")]
    pub max_mb: u64,
}

fn default_max_upload_mb() -> u64 {
    25
}

impl Default for UploadsConfig {
    fn default() -> Self {
        Self { max_mb: default_max_upload_mb() }
    }
}

impl UploadsConfig {
    /// The largest file accepted, in bytes; `None` for no limit.
    pub fn max_bytes(&self) -> Option<u64> {
        (self.max_mb > 0).then(|| self.max_mb.saturating_mul(1024 * 1024))
    }
}

/// How many reflections, the passes that learn from a quiet chat, run at once. A provider with
/// room for more lets a busy server keep up.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct ReflectionConfig {
    /// For one agent.
    #[serde(default = "default_reflections_per_agent")]
    pub max_per_agent: NonZeroUsize,
    /// On one node, over all its agents.
    #[serde(default = "default_reflections_per_node")]
    pub max_per_node: NonZeroUsize,
}

fn default_reflections_per_agent() -> NonZeroUsize {
    NonZeroUsize::MIN
}

fn default_reflections_per_node() -> NonZeroUsize {
    NonZeroUsize::MIN.saturating_add(9)
}

impl Default for ReflectionConfig {
    fn default() -> Self {
        Self {
            max_per_agent: default_reflections_per_agent(),
            max_per_node: default_reflections_per_node(),
        }
    }
}

/// Triggers: the limits an operator may change.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(default)]
pub struct TriggersConfig {
    /// Seconds between a monitor's checks when its settings name none.
    pub monitor_interval_secs: u64,
    /// The shortest interval a monitor may ask for.
    pub monitor_min_interval_secs: u64,
    /// Failed checks in a row before a monitor stops.
    pub monitor_max_failures: u32,
    /// Triggers an agent may have.
    pub max_per_agent: usize,
}

impl Default for TriggersConfig {
    fn default() -> Self {
        Self {
            monitor_interval_secs: 60,
            monitor_min_interval_secs: 5,
            monitor_max_failures: 10,
            max_per_agent: 20,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CatalogueConfig {
    /// Refresh from `url` when someone uses the catalogue and the copy is older than `ttl`.
    /// Off for air-gapped installs; the bundled snapshot is always complete.
    #[serde(default = "default_catalogue_refresh")]
    pub refresh: bool,
    #[serde(default = "default_catalogue_ttl")]
    pub ttl: duration_string::DurationString,
    /// Logos come from the same origin's `/logos/`.
    #[serde(default = "default_catalogue_url")]
    pub url: String,
}

fn default_catalogue_refresh() -> bool {
    true
}

fn default_catalogue_ttl() -> duration_string::DurationString {
    std::time::Duration::from_secs(24 * 3600).into()
}

fn default_catalogue_url() -> String {
    "https://models.dev/api.json".into()
}

impl Default for CatalogueConfig {
    fn default() -> Self {
        Self {
            refresh: default_catalogue_refresh(),
            ttl: default_catalogue_ttl(),
            url: default_catalogue_url(),
        }
    }
}

fn default_worker_threads() -> usize {
    4
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct AllConfig {
    vizier: VizierConfig,
}

#[derive(Debug, Clone, Default)]
pub struct RunOverrides {
    pub workspace: Option<PathBuf>,
    pub port: Option<u32>,
    pub storage: Option<StorageConfig>,
    pub objects: Option<ObjectsConfig>,
    pub workers: Option<usize>,
    pub ws_idle_timeout: Option<u64>,
    pub catalogue_refresh: Option<bool>,
    pub catalogue_ttl: Option<duration_string::DurationString>,
    pub trusted_proxies: Option<Vec<String>>,
    /// Already checked by [`base_url::normalize`]; `Some(None)` would mean "unset", which no
    /// caller needs, so a set override is always an address.
    pub base_url: Option<String>,
    pub reflection_max_per_agent: Option<NonZeroUsize>,
    pub reflection_max_per_node: Option<NonZeroUsize>,
    pub max_upload_mb: Option<u64>,
}

impl VizierConfig {
    /// Reads a config file. `${ENV}` references in its text are expanded, and its workspace is
    /// `.vizier` next to the file, created if missing.
    pub fn from_path(path: &Path) -> Result<Self> {
        let raw_string = fs::read_to_string(path)
            .with_context(|| format!("failed to read config file: {}", path.display()))?;
        let parent_path = if path.parent().map(|p| p.as_os_str().is_empty()).unwrap_or(true) {
            PathBuf::from_str("./").unwrap()
        } else {
            path.parent().unwrap().to_path_buf()
        };

        let config_string = shellexpand::env(&raw_string)?;
        let mut config = serde_yaml::from_str::<AllConfig>(&config_string)?;

        let mut ws = parent_path;
        ws.push(".vizier");
        fs::create_dir_all(&ws)?;
        config.vizier.workspace = ws.to_string_lossy().to_string();

        if let Ok(v) = std::env::var("VIZIER_TRUSTED_PROXIES") {
            let env_proxies: Vec<String> = v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
            config.vizier.trusted_proxies.extend(env_proxies);
        }

        if let Some(raw) = config.vizier.base_url.take() {
            config.vizier.base_url = base_url::normalize(&raw)
                .map_err(|e| anyhow::anyhow!("vizier.base_url in {}: {e}", path.display()))?;
        }

        Ok(config.vizier)
    }

    /// The built-in defaults on an explicit workspace. Reads nothing from the environment.
    pub fn with_workspace(workspace: PathBuf) -> Self {
        let mut cfg = Self {
            workspace: workspace.to_string_lossy().to_string(),
            ..Default::default()
        };
        if let Ok(v) = std::env::var("VIZIER_TRUSTED_PROXIES") {
            cfg.trusted_proxies = v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
        }
        cfg
    }

    /// This config with `${ENV}` references expanded in every value, as
    /// [`VizierConfig::from_path`] expands a file's text.
    pub fn expand_env(&self) -> Result<Self> {
        let yaml = serde_yaml::to_string(&AllConfig {
            vizier: self.clone(),
        })?;
        let expanded = shellexpand::env(&yaml)?;
        Ok(serde_yaml::from_str::<AllConfig>(&expanded)?.vizier)
    }

    pub fn save(&self, path: std::path::PathBuf, addition: String) -> Result<()> {
        if let Some(parent_dir) = path.parent() {
            std::fs::create_dir_all(parent_dir)?;
        }

        fs::write(
            &path,
            format!(
                "{}\n\n{addition}",
                serde_yaml::to_string(&AllConfig {
                    vizier: self.clone(),
                })?
            ),
        )?;

        Ok(())
    }

    pub fn apply_overrides(&mut self, overrides: &RunOverrides) {
        if let Some(ref w) = overrides.workspace {
            self.workspace = w.to_string_lossy().to_string();
            let _ = fs::create_dir_all(w);
        }
        if let Some(p) = overrides.port {
            let http = self.channels.http.get_or_insert_with(default_http_channel);
            http.port = p;
        }
        if let Some(ref s) = overrides.storage {
            self.storage = s.clone();
        }
        if let Some(o) = &overrides.objects {
            self.objects = o.clone();
        }
        if let Some(w) = overrides.workers {
            self.worker_threads = w;
        }
        if let Some(t) = overrides.ws_idle_timeout {
            let http = self.channels.http.get_or_insert_with(default_http_channel);
            http.ws_idle_timeout_secs = t;
        }
        if let Some(r) = overrides.catalogue_refresh {
            self.catalogue.refresh = r;
        }
        if let Some(t) = overrides.catalogue_ttl {
            self.catalogue.ttl = t;
        }
        if let Some(tp) = &overrides.trusted_proxies {
            self.trusted_proxies = tp.clone();
        }
        if let Some(b) = &overrides.base_url {
            self.base_url = Some(b.clone());
        }
        if let Some(n) = overrides.reflection_max_per_agent {
            self.reflection.max_per_agent = n;
        }
        if let Some(n) = overrides.reflection_max_per_node {
            self.reflection.max_per_node = n;
        }
        if let Some(mb) = overrides.max_upload_mb {
            self.uploads.max_mb = mb;
        }
    }
}

fn default_http_channel() -> HTTPChannelConfig {
    HTTPChannelConfig {
        port: 9999,
        jwt_secret: "${VIZIER_JWT_SECRET}".into(),
        jwt_expiry_hours: 720,
        ws_idle_timeout_secs: 300,
        cors_origins: None,
        host: None,
    }
}

impl Default for VizierConfig {
    fn default() -> Self {
        VizierConfig {
            workspace: String::new(),
            storage: StorageConfig::Sqlite,
            objects: ObjectsConfig::Local,
            providers: None,
            channels: ChannelsConfig {
                http: Some(default_http_channel()),
            },
            worker_threads: 4,
            catalogue: CatalogueConfig::default(),
            subagents: SubagentsConfig::default(),
            triggers: TriggersConfig::default(),
            reflection: ReflectionConfig::default(),
            uploads: UploadsConfig::default(),
            local_speech: LocalSpeech::default(),
            cleanup: Default::default(),
            plugins: PluginsConfig::default(),
            trusted_proxies: Vec::new(),
            base_url: None,
            fleet: None,
        }
    }
}

#[cfg(test)]
mod plugins_config_tests {
    use super::PluginsConfig;

    #[test]
    fn plugins_are_on_unless_said_otherwise() {
        let read = |text: &str| serde_yaml::from_str::<PluginsConfig>(text).unwrap();
        assert_eq!(read("{}"), PluginsConfig::default());
        assert_eq!(read("allow_builds: false"), PluginsConfig { enabled: true, allow_builds: false });
        assert_eq!(read("enabled: false"), PluginsConfig { enabled: false, allow_builds: true });
    }
}

#[cfg(test)]
mod memory_limits_tests {
    use super::MemoryLimits;

    #[test]
    fn a_bad_pairing_behaves_as_no_warning_band_instead_of_failing() {
        // `warn_at` above the ceiling is a configuration mistake: degrade, never error.
        let bad = MemoryLimits {
            content_cap: 4096,
            warn_at: 8192,
        };
        assert_eq!(bad.warn_threshold(), 4096);
        // Nothing can be "over the soft limit but under the ceiling" any more.
        assert!(!bad.warns_at(4096));
        assert!(!bad.warns_at(1000));
        // The ceiling itself still refuses.
        assert!(bad.exceeds_cap(4097));
    }

    #[test]
    fn the_warning_band_is_exclusive_at_the_soft_limit_and_inclusive_at_the_ceiling() {
        let limits = MemoryLimits {
            content_cap: 8192,
            warn_at: 4096,
        };
        assert!(!limits.warns_at(4096), "exactly at the soft limit is clean");
        assert!(limits.warns_at(4097), "one byte over warns");
        assert!(limits.warns_at(8192), "exactly at the ceiling still wins");
        assert!(!limits.warns_at(8193), "over the ceiling is a refusal, not a warning");
        assert!(limits.exceeds_cap(8193));
        assert!(!limits.exceeds_cap(8192), "equality is accepted");
    }

    #[test]
    fn the_identity_pair_is_tighter_than_the_ordinary_pair() {
        let ordinary = MemoryLimits::default();
        let identity = MemoryLimits::identity();
        assert_eq!((ordinary.content_cap, ordinary.warn_at), (8192, 4096));
        assert_eq!((identity.content_cap, identity.warn_at), (4096, 1536));
        assert!(identity.content_cap < ordinary.content_cap);
        assert!(identity.warn_at < ordinary.warn_at);
    }

    #[test]
    fn an_absent_config_deserialises_to_the_defaults() {
        // An agent config saved before this existed must load unchanged.
        let limits: MemoryLimits = serde_yaml::from_str("{}").unwrap();
        assert_eq!(limits, MemoryLimits::default());
    }
}

#[cfg(test)]
mod learning_config_tests {
    use super::*;

    fn limits(config: &ReflectionConfig) -> (usize, usize) {
        (config.max_per_agent.get(), config.max_per_node.get())
    }

    #[test]
    fn a_bad_cleanup_period_stops_startup_naming_the_field() {
        // A complete config file with one cleanup section, read as `from_path` reads it.
        let read = |cleanup: &str| {
            let mut vizier = serde_yaml::to_value(VizierConfig::default()).unwrap();
            vizier["cleanup"] = serde_yaml::from_str(cleanup).unwrap();
            let mut file = serde_yaml::Mapping::new();
            file.insert("vizier".into(), vizier);
            serde_yaml::from_str::<super::AllConfig>(&serde_yaml::to_string(&file).unwrap()).map(|c| c.vizier)
        };

        let error = read("{conversations: {after_days: 0}}").unwrap_err().to_string();
        assert!(error.contains("vizier.cleanup.conversations"), "{error}");

        let config = read("{files: {after_days: 30}}").unwrap();
        assert_eq!(config.cleanup.settings().files, Some(30));
        assert_eq!(config.cleanup.settings().conversations, None);
    }

    #[test]
    fn learning_limits_default_and_come_from_the_file() {
        assert_eq!(limits(&VizierConfig::default().reflection), (1, 10));
        let given: ReflectionConfig = serde_yaml::from_str("{}").unwrap();
        assert_eq!(limits(&given), (1, 10));
        let given: ReflectionConfig = serde_yaml::from_str("max_per_agent: 4").unwrap();
        assert_eq!(limits(&given), (4, 10));
        for wrong in ["max_per_agent: 0", "max_per_node: -1", "max_per_node: many"] {
            assert!(serde_yaml::from_str::<ReflectionConfig>(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn learning_limits_given_at_start_win_over_the_file() {
        let mut config = VizierConfig {
            reflection: serde_yaml::from_str("{max_per_agent: 2, max_per_node: 3}").unwrap(),
            ..Default::default()
        };

        config.apply_overrides(&RunOverrides {
            reflection_max_per_node: NonZeroUsize::new(40),
            ..Default::default()
        });

        assert_eq!(limits(&config.reflection), (2, 40));
    }
}

#[cfg(test)]
mod uploads_config_tests {
    use super::*;

    #[test]
    fn the_upload_limit_defaults_and_zero_means_none() {
        let read = |yaml: &str| serde_yaml::from_str::<UploadsConfig>(yaml).unwrap().max_bytes();
        assert_eq!(VizierConfig::default().uploads.max_bytes(), Some(25 * 1024 * 1024));
        assert_eq!(read("{}"), Some(25 * 1024 * 1024));
        assert_eq!(read("max_mb: 1"), Some(1024 * 1024));
        assert_eq!(read("max_mb: 0"), None);
        assert!(serde_yaml::from_str::<UploadsConfig>("max_mb: -1").is_err());
    }

    #[test]
    fn a_limit_given_at_start_wins_over_the_file() {
        let mut config = VizierConfig { uploads: UploadsConfig { max_mb: 5 }, ..Default::default() };
        config.apply_overrides(&RunOverrides::default());
        assert_eq!(config.uploads.max_mb, 5);
        config.apply_overrides(&RunOverrides { max_upload_mb: Some(0), ..Default::default() });
        assert_eq!(config.uploads.max_bytes(), None);
    }
}

#[cfg(test)]
mod local_speech_tests {
    use super::*;

    #[test]
    fn speech_models_stay_on_the_server_unless_the_file_says_otherwise() {
        let read = |line: &str| {
            let mut vizier = serde_yaml::to_value(VizierConfig::default()).unwrap();
            let fields = vizier.as_mapping_mut().unwrap();
            fields.remove("local_speech");
            if !line.is_empty() {
                fields.insert("local_speech".into(), line.into());
            }
            serde_yaml::from_value::<VizierConfig>(vizier).map(|config| config.local_speech)
        };
        assert_eq!(read("").unwrap(), LocalSpeech::Server);
        assert_eq!(read("server").unwrap(), LocalSpeech::Server);
        assert_eq!(read("device").unwrap(), LocalSpeech::Device);
        let error = read("phone").unwrap_err().to_string();
        assert!(error.contains("server") && error.contains("device"), "{error}");
    }
}

#[cfg(test)]
mod subagents_config_tests {
    use super::*;

    #[test]
    fn subagents_default_to_main_agent_only() {
        let config: SubagentsConfig = serde_yaml::from_str("{}").unwrap();
        assert_eq!(config.max_depth, 1);
        let set: SubagentsConfig = serde_yaml::from_str("max_depth: 2").unwrap();
        assert_eq!(set.max_depth, 2);
    }
}
