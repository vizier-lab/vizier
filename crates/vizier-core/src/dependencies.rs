use crate::time::Timestamp;
use std::collections::HashSet;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use rusqlite::OptionalExtension;

use crate::storage::turn::TurnStorage;
use crate::{
    config::{VizierConfig, storage::StorageConfig},
    constant::CORE_MD,
    file_manager::FileManager,
    indexer::{VizierIndexer, noop::NoopIndexer},
    schema::{
        RevisionOrigin, RevisionTrigger, SessionHistory, SessionHistoryContent, VizierAttachment,
    },
    storage::{
        VizierStorage,
        agent::AgentStorage,
        client_call::ClientCallStorage,
        document::{BlobDocumentStore, DocumentStore},
        dream::DreamStorage,
        dream_journal::DreamJournalStorage,
        fs::FileSystemStorage,
        global_config::GlobalConfigStorage,
        memory_bundle::{BundleMemoryStore, MigratedFile, normalize_path},
        scratch::ScratchStorage,
        session::SessionStorage,
        session_file::SessionFileStorage,
        sql::{Backend, SqlStore},
        sqlite::SqlStorage,
        state::StateStorage,
        task::TaskStorage,
        task_run::TaskRunStorage,
        user::{AVAILABLE_PERMISSIONS, UserStorage},
    },
    transport::VizierTransport,
};

const MIGRATION_MEMORY_TO_BUNDLES: &str = "migration_memory_to_bundles_v1";
const MIGRATION_FS_TO_SQLITE: &str = "migration_fs_to_sqlite_v1";
const LEGACY_GLOBAL_AGENT_ID: &str = "_global";

/// What moving one agent's memory files into the database did (spec 070, #82).
#[derive(Debug, Default, PartialEq)]
struct MemoryMoved {
    moved: usize,
    already: usize,
    failed: usize,
    missing: usize,
}

#[derive(Clone)]
pub struct VizierDependencies {
    pub config: Arc<VizierConfig>,
    pub storage: Arc<VizierStorage>,
    pub sql: SqlStore,
    pub transport: VizierTransport,
    pub file_manager: FileManager,
    /// Where uploads and artifact versions live (`specs/045-pluggable-storage`
    /// contracts/blob-store.md).
    pub blobs: Arc<dyn crate::storage::blob::BlobStore>,
    /// Where installed skills are read and written: the workspace, or the blob store in a cluster.
    pub skills: Arc<dyn crate::skill::source::SkillSource>,
    /// Permanent artifacts: metadata in SQLite, content in `blobs`,
    /// and the one resolver for artifact attachment bytes.
    pub artifacts: Arc<crate::artifacts::Artifacts>,
    /// The transient session-file tier's one clear/delete service.
    pub session_files: Arc<crate::session_files::SessionFiles>,
    /// Subagents as temporary workers.
    pub subagents: crate::agents::subagents::Subagents,
    /// Detached `execute_python` scripts.
    pub detached: crate::agents::detached::DetachedScripts,
    /// Agent custom tools: the one write path for agents, dreams and people.
    pub custom_tools: crate::custom_tools::CustomTools,
    /// Interactive pages: versions' HTML in `blobs`, metadata in storage.
    pub ui_pages: crate::ui_pages::UiPages,
    /// Agent IDs an import is creating right now on this install.
    pub agent_imports: crate::agent_file::Imports,
    /// Every background delivery source (detached scripts, subagent workers), claimed together
    /// at the three delivery sites.
    pub deliveries: crate::agents::delivery::Deliveries,
    /// The one HTTP client every model provider request goes through (`llm::http`).
    pub http: reqwest::Client,
    /// The provider and model catalogue.
    pub catalogue: crate::catalogue::Catalogue,
    /// The plugins of this node.
    pub plugins: Arc<crate::plugins::host::Plugins>,
    /// Every integration kind.
    pub integration_kinds: Arc<crate::integrations::IntegrationKinds>,
    /// Addon errors, written by addon tools and read for status.
    pub integration_health: crate::integrations::IntegrationHealth,
    /// Each channel connection's reader health, written by `ChannelConnections` and read by
    /// agent health and integration status.
    pub channel_board: crate::channels::connections::ChannelBoard,
    /// The connections waiting to be paired with an account, written by their readers and read
    /// by integration status.
    pub channel_pairing: crate::channels::connections::ChannelPairing,
    /// The last AWS SSO session failure per connection, written where a credential is refused
    /// and read by agent health and the provider row until a sign-in clears it (spec 044,
    /// FR-018).
    pub sso_failures: Arc<crate::llm::sso::SessionFailures>,
    /// Live agent setup/build progress (model downloads included), read by the WebUI.
    pub setup: crate::setup::SetupBoard,
    /// The embedding and speech models this process runs itself, shared by every agent and call.
    pub(crate) local_models: crate::local_models::LocalModels,
    /// The notification inbox.
    pub notifications: crate::notifications::Notifications,
    /// The side-chat rate limit: 5 asks per 60 s per
    /// platform identity, shared by the HTTP handler and the Discord/Telegram readers.
    pub side_chat_limits: Arc<crate::utils::rate_limit::RateLimiter>,
    /// How often one platform account may ask for a connect code.
    pub connect_issues: Arc<crate::utils::rate_limit::RateLimiter>,
    /// Asking the person: each channel's question surfaces and
    /// the sensitive-input asks waiting on somebody. Process-wide, because a surface outlives a
    /// turn and an ask is answered by a socket that is not running one.
    pub questions: Arc<crate::questions::Questions>,
    /// The client sockets this process owns, by connection id (a request names one, never holds it).
    pub client_connections: crate::agents::client::ClientConnections,
    /// Live voice calls, one per conversation; `VizierRuntime::start`
    /// runs its idle sweeper.
    pub live_voice: Arc<crate::live_voice::LiveVoiceSessions>,
    /// Triggers: the kinds, and which triggers are being worked on.
    pub triggers: Arc<crate::triggers::TriggerHub>,
    /// The one way the gateway side reaches an agent.
    ///
    /// The service layer and the HTTP adapter call this instead of reading a running agent's
    /// memory. The local implementation reaches the agent manager over the bus; a networked
    /// one lands in #168/#169 against the same contract.
    pub agents: Arc<dyn crate::agents_client::AgentsClient>,
    /// What this node's agents share when reflecting on chats.
    pub(crate) learning: crate::learning::run::NodeLearning,
    /// Failed collection models, passed over until their pause ends.
    pub model_pauses: crate::collections::pauses::ModelPauses,
    /// Where the cleanup periods come from: the config file, or the database (the desktop app).
    pub cleanup_source: crate::cleanup::CleanupSource,
    /// Held while a cleanup runs on this node.
    pub cleanup_lock: crate::cleanup::CleanupLock,
}

/// Old (pre-bundle) memory frontmatter shape, kept only so `migrate_memory_to_bundles` can parse
/// concept documents written by a `--storage filesystem` deployment before this feature shipped.
#[derive(Debug, Clone, serde::Deserialize)]
struct LegacyMemoryFrontMatter {
    title: String,
    timestamp: Timestamp,
    agent_id: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    attachments: Vec<VizierAttachment>,
    #[serde(default)]
    read_count: u64,
}

/// Old (pre-bundle) memory row shape, as it was persisted as one flat JSON blob in the legacy
/// sqlite `memory` table (data-model.md's Memory Concept Document is its bundle-aware successor).
#[derive(Debug, serde::Deserialize)]
struct LegacyMemoryRow {
    slug: String,
    title: String,
    #[serde(default)]
    content: String,
    timestamp: Timestamp,
    agent_id: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    attachments: Vec<VizierAttachment>,
    #[serde(default)]
    read_count: u64,
}

/// What the host decides when the dependencies are built. The default is a single node.
#[derive(Clone, Default)]
pub struct DependencyOptions {
    /// Integration kinds only this host has, beside the built-in ones.
    pub kinds: Vec<Arc<dyn crate::integrations::kind::IntegrationKind>>,
    /// The bus to carry requests, commands and events. `None` is a fresh in-process bus.
    pub bus: Option<vizier_schema::Bus>,
    pub key_policy: crate::encryption::KeyPolicy,
    /// The node this process is, stamped on client tool bindings so a turn on another node can
    /// reach the socket. `None` is a single-process server.
    pub node: Option<String>,
    /// A database already open, shared with other engines in this process. `None` opens the
    /// configured one. Cluster nodes share PostgreSQL; a test cluster in one process shares one
    /// SQLite file this way, since each engine still needs a workspace of its own.
    pub database: Option<crate::storage::sql::SqlStore>,
}

impl VizierDependencies {
    pub async fn new(config: VizierConfig) -> Result<Self> {
        Self::with_kinds(config, vec![]).await
    }

    /// [`Self::new`] with integration kinds of the host's own beside the built-in ones.
    pub async fn with_kinds(
        config: VizierConfig,
        kinds: Vec<Arc<dyn crate::integrations::kind::IntegrationKind>>,
    ) -> Result<Self> {
        Self::with_options(config, DependencyOptions { kinds, ..Default::default() }).await
    }

    /// [`Self::new`] with what the host decides: its own integration kinds, the bus, and where
    /// the encryption key may come from.
    pub async fn with_options(config: VizierConfig, options: DependencyOptions) -> Result<Self> {
        let DependencyOptions { kinds, bus, key_policy, node, database } = options;
        let sql = match database {
            Some(sql) => sql,
            None => crate::storage::open_store(&config)?,
        };

        let blobs = crate::storage::blob::open(&config).await?;
        // Where memory used to live. Only the one-time move into the database reads it (#82).
        let memory_files = BlobDocumentStore::new(
            blobs.clone(),
            crate::storage::blob::BlobKey::new("agents")?,
        );

        // The workspace key must exist and match before anything can write a secret. Loading it
        // here also means a missing/wrong/malformed key fails before the filesystem import adds
        // any plaintext.
        let cipher = crate::encryption::load_or_generate(
            &config.workspace,
            &sql.lock()?,
            &crate::encryption::KeyRequest::from_env().with_policy(key_policy),
        )?;
        let integration_kinds = Arc::new(crate::integrations::IntegrationKinds::builtin().with(kinds));
        let secret_paths: Arc<dyn crate::encryption::IntegrationSecretPaths> =
            integration_kinds.clone();

        // Deployments that were previously on the `filesystem` backend keep their memories on
        // disk as flat files and every other entity as loose files too; both are folded into
        // the sole sqlite backend by the two migrations below before anything else runs.
        // `StorageConfig::Filesystem` survives purely so an old
        // `.vizier.yaml`/env var naming it can still be parsed and detected here — it is never
        // used to select a live backend.
        if matches!(config.storage, StorageConfig::Filesystem) {
            tracing::warn!(
                "the 'filesystem' storage backend is no longer supported at runtime; this deployment's data is being migrated into the embedded sqlite database. Update your config to sqlite (or drop --storage/VIZIER_STORAGE) going forward."
            );
        }

        Self::migrate_memory_to_bundles(&config, sql.clone()).await?;
        // The import below saves history, so its new columns have to exist first.
        crate::storage::migrations::apply(&sql.lock()?, crate::storage::migrations::HISTORY_TEXT)?;
        Self::migrate_filesystem_backend_to_sqlite(
            &config,
            sql.clone(),
            cipher.clone(),
            secret_paths.clone(),
        )
        .await?;

        let catalogue = crate::catalogue::Catalogue::standard(crate::catalogue::seed::load_seed());
        // SQLite-only one-shots: a PostgreSQL database is always created at the current layout,
        // either fresh or by `vizier storage migrate` after these ran on its SQLite source. They
        // read the old documents, so a database already in columns is past them.
        let old_layout = crate::storage::migrations::documents_unconverted(&sql.lock()?)?;
        if old_layout {
            Self::on_sqlite(&sql, |c| {
                crate::provider_migration::migrate_provider_ids_v1(c, &catalogue.snapshot())
            })?;
        }
        Self::warn_about_yaml_providers(&config, &catalogue);

        // One-time plaintext conversion, before the main storage exists. No agent, channel
        // reader or scheduler can read a value mid-conversion.
        if old_layout {
            Self::on_sqlite(&sql, |c| {
                crate::encryption::migrate::migrate_secrets_to_encrypted(c, &cipher, &*secret_paths)
            })?;
        }

        // The schema conversions. After the two rewrites above, which read the old layout, and
        // before anything reads an agent, task, trigger or conversation.
        if old_layout {
            Self::migrate_task_requester(&sql).await?;
        }
        crate::storage::migrations::apply_all(&sql.lock()?)?;

        let storage = VizierStorage::new(SqlStorage::with_secrets(
            sql.clone(),
            cipher,
            secret_paths,
        ));

        // Spec 070: memory moved into the database. Before any agent starts. It never blocks
        // startup: it is retried on the next start until it has finished.
        if let Err(e) = Self::migrate_memory_into_database(&memory_files, &storage, &sql).await {
            tracing::error!("failed to move memory into the database: {e:#}");
        }

        Self::migrate_users(&storage).await?;
        Self::migrate_agent_cores(&storage).await?;
        Self::migrate_one_time_tasks_to_local(&storage).await?;
        // The in-flight work a previous process left (open runs and jobs, pending client calls,
        // open asks, scratch files) is recovered when its scope is claimed, not here: per agent
        // in `AgentHost::take` and for `control` in `VizierRuntime::start`
        // (`specs/057-fleet-row-ownership`, `crate::recovery`).
        crate::skill::builtin::seed_builtin_skills(&config.workspace, &storage).await;
        // Never blocks startup: it is retried on the next start until it has finished.
        if let Err(e) = Self::migrate_reply_usage(&storage, &sql).await {
            tracing::error!("failed to carry reply usage over into usage accounting: {e}");
        }
        Self::mark_media_accounting_since(&storage).await;

        let transport = match bus {
            Some(bus) => VizierTransport::with_bus(bus, storage.clone()),
            None => VizierTransport::durable(storage.clone()),
        };
        let transport = match &node {
            Some(node) => transport.for_node(node),
            None => transport,
        };
        let file_manager = FileManager::new(config.workspace.clone(), blobs.clone());
        let skills = crate::skill::source::open(&config, blobs.clone(), &transport).await;

        // Bytes older versions left on their way between two parts of the engine. Nothing reads
        // them now, and what cannot be removed is tried again at the next start (#82).
        let old = blobs.clone();
        tokio::spawn(async move {
            let swept = async { old.delete_prefix(&crate::storage::blob::BlobKey::new("staging")?).await };
            if let Err(e) = swept.await {
                tracing::warn!("could not remove files left staged by an older version: {e}");
            }
        });

        // The refreshed catalogue cached in SQLite, when it's newer than the seed. Never
        // touches the network.
        catalogue
            .swap(crate::catalogue::cache::newest(&storage, (*catalogue.models_dev()).clone()).await);
        // Every other source's stored snapshot, newer-only; then one merge.
        catalogue.load_cached(&storage).await;
        // The cached OpenRouter media lists, also newer-only, and their stored last failures.
        // Never touches the network.
        catalogue.load_media_cache(&storage).await;

        // Entries saved before history had a text column become searchable meanwhile.
        crate::storage::migrations::history_text_fill::spawn(sql.clone());
        // Files stored before their conversations were recorded.
        match crate::storage::migrations::upload_link_fill::begin(&sql) {
            Ok(()) => crate::storage::migrations::upload_link_fill::spawn(sql.clone()),
            Err(e) => tracing::error!("could not start linking older files, will try on the next start: {e:#}"),
        }

        let storage = Arc::new(storage);
        // Artifacts and session files are constructed once; the file manager gets the artifact
        // resolver installed after construction because the two cannot own each other.
        let artifacts = Arc::new(crate::artifacts::Artifacts::new(
            storage.clone(),
            file_manager.clone(),
        ));
        file_manager.install_artifact_resolver(
            artifacts.clone() as Arc<dyn crate::schema::AttachmentResolver>
        );
        let session_files = Arc::new(crate::session_files::SessionFiles::new(
            storage.clone(),
            file_manager.clone(),
        ));
        // Spec 064: Workspaces were removed; their data goes once, before any agent starts.
        Self::migrate_drop_workspaces(&storage, &sql, &session_files).await?;
        if let Err(e) = Self::migrate_role_permissions(&storage).await {
            tracing::error!("failed to rewrite role permissions, will retry on the next start: {e}");
        }
        let notifications = crate::notifications::Notifications::new(storage.clone());
        // New rows reach the inbox stream; recovery runs later, with it already installed.
        notifications.install_transport(transport.clone());
        // Every node of a cluster purges at start, not only the leader: both are deletes of
        // rows already past their end, so two nodes doing it at once remove the same rows once.
        if let Err(e) = notifications.purge_orphans().await {
            tracing::warn!("failed to clear orphaned notifications: {e}");
        }
        match notifications
            .purge_before(
                crate::time::now()
                    - chrono::Duration::days(crate::storage::notification::RETENTION_DAYS),
            )
            .await
        {
            Ok(0) => {}
            Ok(purged) => tracing::info!("purged {} notification(s) past retention", purged),
            Err(e) => tracing::warn!("failed to purge old notifications: {e}"),
        }
        let subagents = crate::agents::subagents::Subagents::new(
            storage.clone(),
            transport.clone(),
            file_manager.clone(),
        );
        let detached = crate::agents::detached::DetachedScripts::new(
            storage.clone(),
            transport.clone(),
            file_manager.clone(),
            notifications.clone(),
        );

        // Files saved to a session (by any tool or attachment) reach its open sockets as
        // `session_file` frames.
        if let Some(mut files) =
            crate::storage::session_file::SessionFileStorage::subscribe_session_files(&*storage)
        {
            let transport = transport.clone();
            tokio::spawn(async move {
                loop {
                    match files.recv().await {
                        Ok((session, file)) => {
                            transport.publish_session_event(crate::transport::SessionEvent {
                                session,
                                frame: crate::transport::SessionFrame::File(file),
                            })
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
        }

        // The seam reaches the agent manager over the bus, so the local path is the same
        // path a networked implementation takes. Built before the transport
        // is moved into the struct.
        let agents: Arc<dyn crate::agents_client::AgentsClient> =
            Arc::new(crate::agents_client::LocalAgentsClient::new(transport.clone()).with_blobs(blobs.clone()));

        // The setup board publishes the setup views, so it needs the bus.
        let setup = crate::setup::SetupBoard::default();
        setup.install_publisher(crate::agents::views::Publisher::new(&transport));
        setup.install_inbox(transport.clone());

        let custom_tools = crate::custom_tools::CustomTools::new(
            storage.clone(),
            Some(transport.bus().state.clone()),
        );

        let ui_pages = crate::ui_pages::UiPages::new(storage.clone(), blobs.clone());

        let deps = Self {
            custom_tools,
            ui_pages,
            agent_imports: Default::default(),
            config: Arc::new(config.clone()),
            learning: crate::learning::run::NodeLearning::new(&config.reflection),
            model_pauses: Default::default(),
            cleanup_source: crate::cleanup::CleanupSource::default(),
            cleanup_lock: crate::cleanup::CleanupLock::default(),
            storage,
            sql,
            transport,
            file_manager,
            blobs,
            skills,
            artifacts,
            session_files,
            // Detached scripts first, then workers: sections ready together keep this order.
            deliveries: crate::agents::delivery::Deliveries::new(vec![
                std::sync::Arc::new(detached.clone()),
                std::sync::Arc::new(subagents.clone()),
            ]),
            subagents,
            detached,
            http: crate::llm::http::client(),
            catalogue,
            integration_kinds: integration_kinds.clone(),
            integration_health: Default::default(),
            plugins: Default::default(),
            channel_board: Default::default(),
            channel_pairing: Default::default(),
            sso_failures: Arc::new(Default::default()),
            // The board built above, with its view publisher and inbox hook installed: a fresh
            // one here would report every download to nobody until the page was reloaded.
            setup,
            local_models: Default::default(),
            notifications,
            side_chat_limits: Arc::new(crate::utils::rate_limit::RateLimiter::new(
                crate::channels::side_chat::ASKS_PER_WINDOW,
                crate::channels::side_chat::ASK_WINDOW,
            )),
            connect_issues: Arc::new(
                crate::utils::rate_limit::RateLimiter::new(
                    crate::platform_links::connect::ISSUES_PER_WINDOW,
                    crate::platform_links::connect::ISSUE_WINDOW,
                )
                .with_max_keys(10_000),
            ),
            questions: Arc::new(crate::questions::Questions::new()),
            client_connections: match &node {
                Some(node) => crate::agents::client::ClientConnections::for_node(node),
                None => crate::agents::client::ClientConnections::new(),
            },
            live_voice: Arc::new(crate::live_voice::LiveVoiceSessions::default()),
            triggers: Arc::new(crate::triggers::TriggerHub::new(
                crate::triggers::TriggerKinds::with_addons(&integration_kinds, &config.triggers),
                config.triggers.clone(),
            )),
            agents,
        };
        deps.seed_tool_addons().await;
        Ok(deps)
    }


    /// the addons redesign: shell, fetch and http_client were per-agent switches; they are addons now. Give
    /// every agent that had one the matching addon once, carrying its shell directory and
    /// environment across. Docker shells aren't offered as an addon yet, so they are left alone.
    /// The key is set only after every agent was handled.
    pub const TOOLS_AS_ADDONS_SEEDED: &'static str = "migration.tools_as_addons_seeded";

    async fn seed_tool_addons(&self) {
        use crate::{
            config::shell::ShellConfig,
            storage::{agent::AgentStorage, state::StateStorage},
        };

        let key = Self::TOOLS_AS_ADDONS_SEEDED.to_string();
        match self.storage.get_state(key.clone()).await {
            Ok(Some(_)) => return,
            Ok(None) => {}
            Err(e) => {
                tracing::warn!("could not read the addon backfill state: {e}");
                return;
            }
        }
        let agents = match self.storage.list_agents().await {
            Ok(agents) => agents,
            Err(e) => {
                tracing::warn!("could not list agents for the addon backfill: {e}");
                return;
            }
        };
        let mut complete = true;
        for (agent_id, config) in agents {
            let owner = config.owner_id.as_deref();
            if let Some(ShellConfig::Local(local)) = &config.tools.shell {
                let mut settings = serde_json::json!({});
                if let Some(env) = &local.env
                    && !env.is_empty()
                {
                    let mut keys: Vec<&String> = env.keys().collect();
                    keys.sort();
                    let text = keys
                        .iter()
                        .map(|key| format!("{key}={}", env[*key]))
                        .collect::<Vec<_>>()
                        .join("\n");
                    settings["env"] = serde_json::json!(text);
                }
                if let Err(e) = crate::integrations::service::seed_with_settings(
                    self,
                    &agent_id,
                    owner,
                    crate::integrations::kinds::shell::ID,
                    crate::integrations::kinds::shell::DEFAULT_NAME,
                    settings,
                )
                .await
                {
                    complete = false;
                    tracing::warn!("failed to add the Shell addon to agent '{agent_id}': {e}");
                }
            }
            let had_web = config.tools.fetch.enabled || config.tools.http_client.enabled;
            if had_web
                && let Err(e) = crate::integrations::service::seed_default(
                    self,
                    &agent_id,
                    owner,
                    crate::integrations::kinds::http::ID,
                    crate::integrations::kinds::http::DEFAULT_NAME,
                )
                .await
            {
                complete = false;
                tracing::warn!("failed to add the HTTP addon to agent '{agent_id}': {e}");
            }
        }
        if complete && let Err(e) = self.storage.save_state(key, serde_json::json!(true)).await {
            tracing::warn!("failed to record the addon backfill: {e}");
        }
    }

    /// When complete usage accounting started, set once [`Self::migrate_reply_usage`] has finished.
    pub const USAGE_ACCOUNTING_SINCE: &'static str = "usage.accounting_since";

    /// When media calls started being recorded. Set once,
    /// at the first start with media accounting; days before it lack media spend (#82).
    pub const USAGE_MEDIA_ACCOUNTING_SINCE: &'static str = "usage.media_accounting_since";

    async fn mark_media_accounting_since(storage: &VizierStorage) {
        use crate::storage::state::StateStorage;
        let key = Self::USAGE_MEDIA_ACCOUNTING_SINCE.to_string();
        match storage.get_state(key.clone()).await {
            Ok(Some(_)) => {}
            Ok(None) => {
                let now = serde_json::Value::String(crate::time::stored_now());
                if let Err(e) = storage.save_state(key, now).await {
                    tracing::warn!("failed to record when media usage accounting started: {e}");
                }
            }
            Err(e) => tracing::warn!("failed to read when media usage accounting started: {e}"),
        }
    }

    /// Spec 018: copy the usage every saved reply recorded into `usage_event`, so
    /// totals from before the upgrade are unchanged. Runs once; the state key it sets is also
    /// what tells the usage page where complete accounting starts.
    async fn migrate_reply_usage(storage: &VizierStorage, sql: &SqlStore) -> Result<()> {
        use crate::storage::{state::StateStorage, usage::UsageStorage};

        if storage
            .get_state(Self::USAGE_ACCOUNTING_SINCE.to_string())
            .await?
            .is_some()
        {
            return Ok(());
        }

        // A run that failed partway left some batches in: start over, so none count twice.
        if sql.backend() != Backend::Sqlite {
            return Ok(());
        }
        Self::on_sqlite(sql, |c| {
            c.execute("DELETE FROM usage_event WHERE legacy = 1", [])?;
            Ok(())
        })?;

        let mut after: i64 = 0;
        let mut carried = 0usize;
        loop {
            let batch: Vec<(i64, String)> = Self::on_sqlite(sql, |conn| {
                let mut stmt = conn.prepare(
                    "SELECT rowid, data FROM session_history \
                     WHERE content_type = 'Response' AND rowid > ?1 ORDER BY rowid LIMIT 1000",
                )?;
                Ok(stmt
                    .query_map([after], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?)
            })?;
            let Some((last, _)) = batch.last() else {
                break;
            };
            after = *last;
            let events: Vec<_> = batch
                .iter()
                .filter_map(|(_, data)| serde_json::from_str::<SessionHistory>(data).ok())
                .filter_map(|history| reply_usage_event(&history))
                .collect();
            carried += events.len();
            storage.insert_legacy_usage(events).await?;
        }

        storage
            .save_state(
                Self::USAGE_ACCOUNTING_SINCE.to_string(),
                serde_json::Value::String(crate::time::now().to_rfc3339()),
            )
            .await?;
        if carried > 0 {
            tracing::info!(
                replies = carried,
                "carried reply usage over into usage accounting"
            );
        }
        Ok(())
    }

    /// Run a SQLite-only one-shot migration step on the raw `rusqlite` connection. Callers
    /// check `SqlStore::backend()` first and skip the migration on any other backend.
    fn on_sqlite<T>(
        sql: &SqlStore,
        f: impl FnOnce(&rusqlite::Connection) -> Result<T>,
    ) -> Result<T> {
        sql.lock()?.with_rusqlite(f).unwrap_or_else(|| {
            Err(anyhow::anyhow!(
                "this one-shot migration runs on SQLite only"
            ))
        })
    }

    fn migration_done(conn: &rusqlite::Connection, marker: &str) -> Result<bool> {
        let value: Option<String> = conn
            .query_row(
                "SELECT value FROM state WHERE key = ?1",
                rusqlite::params![marker],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value.is_some())
    }

    fn mark_migration_done(conn: &rusqlite::Connection, marker: &str) -> Result<()> {
        conn.execute(
            "INSERT OR REPLACE INTO state (key, value) VALUES (?1, ?2)",
            rusqlite::params![marker, "true"],
        )?;
        Ok(())
    }

    async fn unique_migration_path(
        bundle_store: &BundleMemoryStore,
        agent_id: &str,
        bundle: &str,
        base_path: &str,
    ) -> String {
        let mut candidate = base_path.to_string();
        let mut n = 2;
        loop {
            match bundle_store
                .get_memory_detail(
                    agent_id.to_string(),
                    Some(bundle.to_string()),
                    candidate.clone(),
                )
                .await
            {
                Ok(None) | Err(_) => return candidate,
                Ok(Some(_)) => {
                    candidate = format!("{base_path}-{n}");
                    n += 1;
                }
            }
        }
    }

    /// Part A: every existing memory, regardless of source backend,
    /// becomes a concept document in its owning agent's default bundle. Runs for every
    /// deployment (a fresh sqlite install with no legacy `memory` rows, or one already
    /// migrated, is a no-op).
    async fn migrate_memory_to_bundles(config: &VizierConfig, sql: SqlStore) -> Result<()> {
        if sql.backend() != Backend::Sqlite {
            return Ok(());
        }
        if Self::on_sqlite(&sql, |c| {
            Self::migration_done(c, MIGRATION_MEMORY_TO_BUNDLES)
        })? {
            return Ok(());
        }

        let bundle_store = BundleMemoryStore::new(sql.clone());

        // A cheap, storage-agnostic embedder placeholder for the migration loop itself — real
        // per-agent indexers are resolved lazily below once the sqlite-backed VizierStorage
        // exists (agents must already be readable via AgentStorage to look up embedding config).
        let mut touched: HashSet<String> = HashSet::new();

        match &config.storage {
            StorageConfig::Sqlite => {
                let legacy_rows: Vec<String> = Self::on_sqlite(&sql, |c| {
                    Ok(match c.prepare("SELECT data FROM memory") {
                        Ok(mut stmt) => stmt
                            .query_map([], |row| row.get::<_, String>(0))?
                            .filter_map(|r| r.ok())
                            .collect(),
                        Err(_) => vec![],
                    })
                })?;

                if legacy_rows.is_empty() {
                    Self::on_sqlite(&sql, |c| {
                        Self::mark_migration_done(c, MIGRATION_MEMORY_TO_BUNDLES)
                    })?;
                    return Ok(());
                }

                tracing::info!(
                    "migrating {} legacy memory row(s) into bundle storage",
                    legacy_rows.len()
                );

                let designated_global_agent = Self::on_sqlite(&sql, |c| {
                    Ok(c.query_row(
                        "SELECT agent_id FROM agent_config ORDER BY agent_id LIMIT 1",
                        [],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()?)
                })?;

                for raw in legacy_rows {
                    let parsed: LegacyMemoryRow = match serde_json::from_str(&raw) {
                        Ok(v) => v,
                        Err(e) => {
                            tracing::error!("skipping unreadable legacy memory row: {}", e);
                            continue;
                        }
                    };

                    let target_agent = if parsed.agent_id == LEGACY_GLOBAL_AGENT_ID {
                        match &designated_global_agent {
                            Some(a) => {
                                tracing::warn!(
                                    "legacy global memory '{}' migrated to agent '{}' as private (no more global visibility)",
                                    parsed.title,
                                    a
                                );
                                a.clone()
                            }
                            None => {
                                tracing::warn!(
                                    "legacy global memory '{}' has no agent to migrate to; skipping",
                                    parsed.title
                                );
                                continue;
                            }
                        }
                    } else {
                        parsed.agent_id.clone()
                    };

                    let base_path = parsed.slug.clone();
                    let path = Self::unique_migration_path(
                        &bundle_store,
                        &target_agent,
                        "default",
                        &base_path,
                    )
                    .await;

                    if let Err(e) = bundle_store
                        .write_migrated_memory(
                            target_agent.clone(),
                            "default".to_string(),
                            path,
                            parsed.title.clone(),
                            parsed.content.clone(),
                            parsed.tags.clone(),
                            parsed.timestamp,
                            parsed.timestamp,
                            parsed.read_count,
                            &VizierIndexer::build(NoopIndexer),
                        )
                        .await
                    {
                        tracing::error!(
                            "failed to migrate legacy memory '{}': {}",
                            parsed.title,
                            e
                        );
                        continue;
                    }
                    touched.insert(target_agent);
                }
            }
            // Unreachable: the function returns early on any backend but SQLite.
            StorageConfig::Postgres(_) => return Ok(()),
            StorageConfig::Filesystem => {
                let pattern = crate::utils::build_glob_path(
                    &config.workspace,
                    &["agents", "*", "memory", "*.md"],
                );
                let entries: Vec<std::path::PathBuf> = match glob::glob(&pattern) {
                    Ok(g) => g.filter_map(|e| e.ok()).collect(),
                    Err(_) => vec![],
                };

                if entries.is_empty() {
                    Self::on_sqlite(&sql, |c| {
                        Self::mark_migration_done(c, MIGRATION_MEMORY_TO_BUNDLES)
                    })?;
                    return Ok(());
                }

                tracing::info!(
                    "migrating {} legacy memory file(s) into bundle storage",
                    entries.len()
                );

                let agents_pattern =
                    crate::utils::build_glob_path(&config.workspace, &["agents", "*"]);
                let designated_global_agent = glob::glob(&agents_pattern)
                    .ok()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.ok())
                    .filter(|p| p.is_dir())
                    .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                    .find(|n| n != LEGACY_GLOBAL_AGENT_ID);

                for entry in entries {
                    let (frontmatter, content) = match crate::utils::markdown::read_markdown::<
                        LegacyMemoryFrontMatter,
                    >(entry.clone())
                    {
                        Ok(v) => v,
                        Err(e) => {
                            tracing::error!(
                                "skipping unreadable legacy memory file {:?}: {}",
                                entry,
                                e
                            );
                            continue;
                        }
                    };

                    let target_agent = if frontmatter.agent_id == LEGACY_GLOBAL_AGENT_ID {
                        match &designated_global_agent {
                            Some(a) => {
                                tracing::warn!(
                                    "legacy global memory '{}' migrated to agent '{}' as private (no more global visibility)",
                                    frontmatter.title,
                                    a
                                );
                                a.clone()
                            }
                            None => {
                                tracing::warn!(
                                    "legacy global memory '{}' has no agent to migrate to; skipping",
                                    frontmatter.title
                                );
                                continue;
                            }
                        }
                    } else {
                        frontmatter.agent_id.clone()
                    };

                    let base_path = entry
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "memory".to_string());
                    let path = Self::unique_migration_path(
                        &bundle_store,
                        &target_agent,
                        "default",
                        &base_path,
                    )
                    .await;

                    if let Err(e) = bundle_store
                        .write_migrated_memory(
                            target_agent.clone(),
                            "default".to_string(),
                            path,
                            frontmatter.title.clone(),
                            content,
                            frontmatter.tags.clone(),
                            frontmatter.timestamp,
                            frontmatter.timestamp,
                            frontmatter.read_count,
                            &VizierIndexer::build(NoopIndexer),
                        )
                        .await
                    {
                        tracing::error!("failed to migrate legacy memory file {:?}: {}", entry, e);
                        continue;
                    }
                    touched.insert(target_agent);
                }
            }
        }

        for agent_id in &touched {
            if let Err(e) = bundle_store.finalize_migration(agent_id).await {
                tracing::error!(
                    "failed to finalize the migrated memory of '{}': {}",
                    agent_id,
                    e
                );
            }
        }

        Self::on_sqlite(&sql, |c| {
            Self::mark_migration_done(c, MIGRATION_MEMORY_TO_BUNDLES)
        })?;

        Ok(())
    }

    /// Set once every agent's memory has been moved from files into the database.
    pub const MEMORY_IN_DATABASE: &'static str = "migration.memory_in_database_v1";

    /// Spec 070: memory moved from files (the workspace or the bucket) into the database. Every
    /// stored agent's documents are copied into their rows once. The files are kept, no revision
    /// is recorded and nothing is deleted.
    ///
    /// A file store that cannot be read, or that holds nothing for an agent with documents still
    /// to move (a wrong file-store setting), is an error that leaves the marker unset, so the
    /// next start tries again. The caller logs it and never lets it stop startup. Written over
    /// the SQL connection so it runs on SQLite and PostgreSQL alike. Tracked for removal in #82.
    async fn migrate_memory_into_database(
        files: &dyn DocumentStore,
        storage: &VizierStorage,
        sql: &SqlStore,
    ) -> Result<()> {
        let key = Self::MEMORY_IN_DATABASE.to_string();
        if storage.get_state(key.clone()).await?.is_some() {
            return Ok(());
        }
        let agents: Vec<String> = {
            let conn = sql.lock()?;
            let rows = conn.query_all(
                "SELECT agent_id FROM agent_config ORDER BY agent_id",
                crate::storage::sql::params![],
            )?;
            rows.iter()
                .map(|row| row.get::<_, String>(0))
                .collect::<std::result::Result<_, _>>()?
        };
        let memory = BundleMemoryStore::new(sql.clone());

        let mut moved = 0;
        let mut unfinished = Vec::new();
        for agent_id in &agents {
            match Self::migrate_agent_memory(files, &memory, agent_id).await {
                Ok(report) => moved += report.moved,
                Err(e) => unfinished.push(format!("{agent_id}: {e:#}")),
            }
        }
        if !unfinished.is_empty() {
            return Err(anyhow!(
                "some memory is not in the database yet and does not show until it is; the move \
                 is retried on the next start: {}",
                unfinished.join("; ")
            ));
        }
        storage.save_state(key, serde_json::json!(true)).await?;
        if moved > 0 {
            tracing::info!(
                "moved {moved} memory document(s) into the database; the files under \
                 agents/*/memory/ are no longer read and can be removed after a backup"
            );
        }
        Ok(())
    }

    /// One agent's memory files into its rows. An `Err` means the move is not finished: the file
    /// store could not be read, holds no file for an agent that has documents still to move, or
    /// the database refused a document. Every file that can be moved is moved either way.
    async fn migrate_agent_memory(
        files: &dyn DocumentStore,
        memory: &BundleMemoryStore,
        agent_id: &str,
    ) -> Result<MemoryMoved> {
        let rows = memory.memory_rows(agent_id)?;
        let filled: HashSet<(&str, &str)> = rows
            .iter()
            .filter(|(_, _, has_content)| *has_content)
            .map(|(bundle, path, _)| (bundle.as_str(), path.as_str()))
            .collect();

        let prefix = format!("{agent_id}/memory");
        let mut listed = files
            .list(&prefix)
            .await
            .context("could not list its memory files")?;
        listed.sort();
        // `<bundle>/<path>.md`. A file directly under `memory/` predates bundles (the older
        // migration's), and `index.md`/`log.md` are generated, not documents.
        let candidates: Vec<(String, String, String)> = listed
            .into_iter()
            .filter_map(|file| {
                let (bundle, rest) = file.split_once('/')?;
                if !rest.ends_with(".md") {
                    return None;
                }
                let bundle = bundle.to_string();
                let path = normalize_path(rest);
                let leaf = path.rsplit('/').next().unwrap_or(&path);
                if path.is_empty() || leaf == "index" || leaf == "log" {
                    return None;
                }
                Some((bundle, path, file))
            })
            .collect();

        let pending = rows.len() - filled.len();
        if candidates.is_empty() && pending > 0 {
            return Err(anyhow!(
                "{pending} memory document(s) are recorded but the file store holds none of its \
                 memory files; check the file store setting and that the files were copied"
            ));
        }

        let mut report = MemoryMoved::default();
        let mut seen: HashSet<(&str, &str)> = HashSet::new();
        // The first document that could not be moved for a reason a later start may not have.
        let mut unfinished = None;
        for (bundle, path, file) in &candidates {
            if !seen.insert((bundle, path)) {
                tracing::warn!(agent_id, bundle, path, file, "a second file for one memory; left alone");
                report.failed += 1;
                continue;
            }
            if filled.contains(&(bundle.as_str(), path.as_str())) {
                report.already += 1;
                continue;
            }
            let bytes = match files.get(&format!("{prefix}/{file}")).await {
                Ok(Some(bytes)) => bytes,
                Ok(None) => continue,
                Err(e) => {
                    tracing::warn!(agent_id, bundle, path, "could not read the memory file: {e:#}");
                    unfinished.get_or_insert(e.context("could not read one of its memory files"));
                    continue;
                }
            };
            let outcome = match memory.migrate_file(agent_id, bundle, path, &bytes) {
                Ok(outcome) => outcome,
                Err(e) => {
                    tracing::warn!(agent_id, bundle, path, "could not save the memory: {e:#}");
                    unfinished.get_or_insert(e.context("could not save one of its memories"));
                    continue;
                }
            };
            match outcome {
                MigratedFile::Moved => report.moved += 1,
                MigratedFile::AlreadyThere | MigratedFile::DeletedSince => report.already += 1,
                MigratedFile::Unreadable(why) => {
                    tracing::warn!(
                        agent_id,
                        bundle,
                        path,
                        "could not parse the memory file, which is kept where it is: {why}"
                    );
                    report.failed += 1;
                }
            }
        }
        for (bundle, path, has_content) in &rows {
            if !has_content && !seen.contains(&(bundle.as_str(), path.as_str())) {
                tracing::warn!(agent_id, bundle, path, "a recorded memory has no file to move");
                report.missing += 1;
            }
        }
        // Links may point at documents moved after them.
        memory.finalize_migration(agent_id).await?;

        if report != MemoryMoved::default() {
            tracing::info!(
                agent_id,
                moved = report.moved,
                already = report.already,
                failed = report.failed,
                missing = report.missing,
                "memory moved into the database"
            );
        }
        match unfinished {
            Some(e) => Err(e),
            None => Ok(report),
        }
    }

    /// Part B: for a deployment that was on `--storage
    /// filesystem`, copy every non-memory entity it holds into `SqlStorage` via each side's
    /// already-existing trait methods. A no-op for anything else.
    async fn migrate_filesystem_backend_to_sqlite(
        config: &VizierConfig,
        store: SqlStore,
        cipher: crate::encryption::SecretCipher,
        secret_paths: Arc<dyn crate::encryption::IntegrationSecretPaths>,
    ) -> Result<()> {
        if !matches!(config.storage, StorageConfig::Filesystem)
            || store.backend() != Backend::Sqlite
        {
            return Ok(());
        }
        if Self::on_sqlite(&store, |c| Self::migration_done(c, MIGRATION_FS_TO_SQLITE))? {
            return Ok(());
        }

        let fs = FileSystemStorage::new(config.workspace.clone()).await?;
        let sql = SqlStorage::with_secrets(store.clone(), cipher.clone(), secret_paths);

        tracing::info!("migrating filesystem-backend entities into sqlite");

        // Agents (id-preserving)
        let agents = fs.list_agents().await.unwrap_or_default();
        for (agent_id, agent_config) in &agents {
            if let Err(e) = Self::import_agent(&store, &cipher, agent_id, agent_config) {
                tracing::error!("failed to migrate agent '{}': {}", agent_id, e);
            }
            if let Ok(Some(core)) = fs.get_agent_core(agent_id).await {
                let _ = sql
                    .set_agent_core(
                        agent_id,
                        &core,
                        &RevisionOrigin::system(RevisionTrigger::Baseline),
                    )
                    .await;
            }
        }

        // Providers: copied as they are; `migrate_provider_ids_v1` rewrites them next.
        if let Ok(rows) = fs.legacy_provider_rows() {
            Self::on_sqlite(&store, |c| {
                for (variant, data) in rows {
                    if let Err(e) = c.execute(
                        "INSERT OR REPLACE INTO provider_config (variant, data) VALUES (?1, ?2)",
                        rusqlite::params![variant, data],
                    ) {
                        tracing::error!("failed to migrate provider {variant}: {e}");
                    }
                }
                Ok(())
            })?;
        }

        // Global config
        if let Ok(entries) = fs.list_global_configs().await {
            for entry in entries {
                if let Err(e) = sql.upsert_global_config(&entry).await {
                    tracing::error!("failed to migrate global config '{}': {}", entry.key, e);
                }
            }
        }

        // Tasks
        if let Ok(tasks) = fs.get_task_list(None, None).await {
            for task in tasks {
                if let Err(e) = Self::import_task(&store, &task) {
                    tracing::error!("failed to migrate task '{}': {}", task.slug, e);
                }
            }
        }

        // Users, roles, API keys (best-effort: role/user ids are regenerated by SqlStorage's
        // create_user/create_role, so cross-references to the *old* ids among migrated data are
        // not preserved — usernames, password hashes, and permissions are).
        let mut role_id_map: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        if let Ok(roles) = fs.list_roles().await {
            for role in roles {
                match sql
                    .create_role(&role.name, role.permissions.clone(), role.is_system)
                    .await
                {
                    Ok(new_role) => {
                        role_id_map.insert(role.role_id.clone(), new_role.role_id);
                    }
                    Err(e) => tracing::error!("failed to migrate role '{}': {}", role.name, e),
                }
            }
        }

        if let Ok(users) = fs.list_users().await {
            for user in users {
                let new_role_id = role_id_map
                    .get(&user.role_id)
                    .cloned()
                    .unwrap_or(user.role_id.clone());
                match sql.create_user(&user.username, "", &new_role_id).await {
                    Ok(new_user) => {
                        tracing::warn!(
                            "migrated user '{}' with a regenerated id; existing sessions/API keys tied to the old id are not carried forward automatically",
                            user.username
                        );
                        if let Ok(Some(profile)) = fs.get_user_profile(&user.user_id).await {
                            let _ = sql.upsert_user_profile(&new_user.user_id, &profile).await;
                        }
                    }
                    Err(e) => tracing::error!("failed to migrate user '{}': {}", user.username, e),
                }
            }
        }

        // Sessions, history, dream data, session files: best-effort, per agent.
        for (agent_id, _) in &agents {
            if let Ok(sessions) = fs.get_session_list(agent_id.clone(), None).await {
                for session in sessions {
                    if let Err(e) = Self::import_session_detail(&store, &session) {
                        tracing::error!(
                            "failed to migrate session for agent '{}': {}",
                            agent_id,
                            e
                        );
                    }
                }
            }

            if let Ok(Some(status)) = fs.get_dream_status(agent_id).await {
                let _ = sql.set_dream_status(agent_id, status).await;
            }
            if let Ok(Some(time)) = fs.get_last_dream_time(agent_id).await {
                let _ = sql.set_last_dream_time(agent_id, time).await;
            }
            if let Ok(entries) = fs.list_dream_entries(agent_id.clone(), None, None).await {
                for entry in entries {
                    if let Err(e) = sql.save_dream_entry(entry).await {
                        tracing::error!(
                            "failed to migrate dream journal entry for agent '{}': {}",
                            agent_id,
                            e
                        );
                    }
                }
            }
        }

        Self::on_sqlite(&store, |c| {
            Self::mark_migration_done(c, MIGRATION_FS_TO_SQLITE)
        })?;

        tracing::warn!(
            "filesystem-backend migration complete; 'filesystem' is no longer a valid --storage/VIZIER_STORAGE value going forward"
        );

        Ok(())
    }

    // The filesystem import runs before the schema conversions, so it writes agents, schedules
    // and chats the way the tables held them then; the conversions move them with the rest.
    // Tracked in #82.

    fn import_agent(
        store: &SqlStore,
        cipher: &crate::encryption::SecretCipher,
        agent_id: &str,
        config: &crate::schema::AgentConfig,
    ) -> Result<()> {
        let (protected, _) = crate::encryption::fields::protect_agent_config(
            cipher,
            agent_id,
            config,
            crate::encryption::ProtectMode::Write,
        )?;
        let data = serde_json::to_string(&protected)?;
        Self::on_sqlite(store, |c| {
            c.execute(
                "INSERT INTO agent_config (agent_id, data) VALUES (?1, ?2)",
                rusqlite::params![agent_id, data],
            )?;
            Ok(())
        })
    }

    fn import_task(store: &SqlStore, task: &crate::schema::Task) -> Result<()> {
        let data = serde_json::to_string(task)?;
        Self::on_sqlite(store, |c| {
            c.execute(
                "INSERT OR REPLACE INTO task (id, agent_id, slug, is_active, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    format!("{}/{}", task.agent_id, task.slug),
                    task.agent_id,
                    task.slug,
                    task.is_active as i64,
                    data
                ],
            )?;
            Ok(())
        })
    }

    fn import_session_detail(store: &SqlStore, session: &crate::schema::VizierSessionDetail) -> Result<()> {
        let data = serde_json::to_string(session)?;
        let id = crate::storage::sqlite::session::session_detail_id(&session.agent_id, &session.channel, &session.topic);
        Self::on_sqlite(store, |c| {
            c.execute(
                "INSERT OR REPLACE INTO session_detail (id, agent_id, channel, topic, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![id, session.agent_id, session.channel.to_slug(), session.topic, data],
            )?;
            Ok(())
        })
    }

    async fn migrate_users(storage: &VizierStorage) -> Result<()> {
        let system_role = match storage.get_system_role().await? {
            Some(role) => role,
            None => {
                tracing::info!("Creating system role (superadmin)");
                storage
                    .create_role(
                        "superadmin",
                        AVAILABLE_PERMISSIONS
                            .to_vec()
                            .into_iter()
                            .map(String::from)
                            .collect(),
                        true,
                    )
                    .await?
            }
        };

        // The system role holds every permission, including ones added since it was seeded
        // (the integration permissions, spec 016). No other role is rewritten.
        let missing: Vec<String> = AVAILABLE_PERMISSIONS
            .iter()
            .filter(|p| !system_role.permissions.iter().any(|have| have == *p))
            .map(|p| p.to_string())
            .collect();
        if !missing.is_empty() {
            let mut permissions = system_role.permissions.clone();
            permissions.extend(missing);
            storage
                .update_role(&system_role.role_id, &system_role.name, permissions)
                .await?;
        }

        if storage.user_exists().await? {
            let users = storage.list_users().await?;
            for user in users {
                if storage.get_role(&user.role_id).await?.is_none() {
                    tracing::info!("Migrating user '{}' to superadmin role", user.username);
                    storage
                        .update_user(&user.user_id, None, Some(&system_role.role_id))
                        .await?;
                }
            }
        }

        Ok(())
    }

    /// FR-028: `providers` in the config file is no longer read. Each leftover key gets one
    /// warning naming the env var that replaces it.
    fn warn_about_yaml_providers(config: &VizierConfig, catalogue: &crate::catalogue::Catalogue) {
        let Some(serde_yaml::Value::Mapping(map)) = &config.providers else {
            return;
        };
        let data = catalogue.snapshot();
        for key in map.keys().filter_map(|k| k.as_str()) {
            let env = crate::config::provider::ProviderId::parse(key)
                .ok()
                .and_then(|id| {
                    crate::catalogue::builtin::builtin(&id)
                        .and_then(|b| b.env.first().map(|e| e.to_string()))
                        .or_else(|| {
                            data.providers.get(&id).and_then(|p| {
                                p.env
                                    .iter()
                                    .find(|e| e.contains("KEY") || e.contains("TOKEN"))
                                    .cloned()
                            })
                        })
                });
            match env {
                Some(var) => tracing::warn!(
                    "providers.{key} is ignored; set {var} or add it in Settings › Providers"
                ),
                None => {
                    tracing::warn!("providers.{key} is ignored; add it in Settings › Providers")
                }
            }
        }
    }

    pub async fn run(&self) -> Result<()> {
        self.transport.run().await?;

        Ok(())
    }

    /// Two one-time fixups per agent: (1) a CORE that still lives in the legacy
    /// `agent_config.core` JSON field is moved into the `agent_core` table (recorded as the
    /// document's `baseline` revision) so history has a single home to hook into; (2) an agent
    /// with no CORE anywhere gets the default template.
    async fn migrate_agent_cores(storage: &VizierStorage) -> Result<()> {
        let agents = storage.list_agents().await?;
        if agents.is_empty() {
            return Ok(());
        }

        let baseline = RevisionOrigin::system(RevisionTrigger::Baseline);
        let mut seeded = 0;
        let mut moved = 0;
        for (agent_id, mut config) in agents {
            if let Some(legacy_core) = config.core.take() {
                // `set_agent_core` writes the table; clearing the config field afterwards
                // makes `agent_core` the only source of truth.
                match storage
                    .set_agent_core(&agent_id, &legacy_core, &baseline)
                    .await
                {
                    Ok(()) => {
                        if let Err(e) = storage.update_agent(&agent_id, &config).await {
                            tracing::warn!(
                                "moved CORE for agent '{}' but failed to clear legacy field: {}",
                                agent_id,
                                e
                            );
                        }
                        moved += 1;
                    }
                    Err(e) => {
                        tracing::warn!("failed to move legacy CORE for agent '{}': {}", agent_id, e)
                    }
                }
                continue;
            }

            match storage.get_agent_core(&agent_id).await {
                Ok(Some(_)) => continue,
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!("skipping CORE backfill for agent '{}': {}", agent_id, e);
                    continue;
                }
            }

            if let Err(e) = storage
                .set_agent_core(
                    &agent_id,
                    CORE_MD,
                    &RevisionOrigin::system(RevisionTrigger::Baseline),
                )
                .await
            {
                tracing::warn!(
                    "failed to backfill default CORE for agent '{}': {}",
                    agent_id,
                    e
                );
            } else {
                seeded += 1;
            }
        }

        if moved > 0 {
            tracing::info!("moved legacy CORE into agent_core for {} agent(s)", moved);
        }
        if seeded > 0 {
            tracing::info!("backfilled default CORE for {} agent(s)", seeded);
        }

        Ok(())
    }
    /// Every stored task's `user: "x"` becomes `requester: {"user": "x"}`.
    ///
    /// This works on the raw `task.data` blob rather than through `TaskStorage`, because a
    /// row still carrying `user` no longer deserializes into `Task` at all — and
    /// `get_task_list` drops a row it cannot parse silently, so going through it would
    /// migrate nothing while reporting success.
    ///
    /// **Imprecise by construction, and plainly so**: nothing recorded before this change
    /// distinguishes a task the agent set up on its own initiative, so every pre-existing
    /// task becomes person-attributed. Guessing an agent from the string would be worse than
    /// being approximate.
    /// Set once every one-time task has been rewritten in local time.
    pub const ONE_TIME_TASK_LOCAL: &'static str = "migration.one_time_task_local_v1";

    /// Set once every Workspace's data has been removed.
    pub const WORKSPACES_DROPPED: &'static str = "migration.drop_workspaces_v1";

    /// The Workspace tables, children first.
    const WORKSPACE_TABLES: [&'static str; 6] = [
        "workspace_read",
        "workspace_mention",
        "workspace_entry",
        "workspace_member",
        "workspace_topic",
        "workspace",
    ];

    /// Spec 064 (FR-033, clarification Q2): Workspaces were removed, and their data goes with
    /// them, once. Each member agent's record of a Workspace topic is deleted through the one
    /// conversation-delete path (history, files, scratch, pending turns, notifications), then the
    /// `workspace_message` rows, the two permissions in every role, and the tables. Agents'
    /// memory, their other conversations and recorded usage are untouched. Written over the SQL
    /// connection so it runs on SQLite and PostgreSQL alike (PostgreSQL's migration `0013` drops
    /// the tables too). A run stopped partway is repeated safely: every step finds less to do.
    /// Tracked for removal in #82.
    async fn migrate_drop_workspaces(
        storage: &VizierStorage,
        sql: &SqlStore,
        files: &crate::session_files::SessionFiles,
    ) -> Result<()> {
        use crate::{
            schema::{VizierChannelId, VizierSession},
            storage::{state::StateStorage, user::UserStorage},
        };
        const PREFIX: &str = "workspace__";

        let key = Self::WORKSPACES_DROPPED.to_string();
        if storage.get_state(key.clone()).await?.is_some() {
            return Ok(());
        }
        let sessions: Vec<VizierSession> = {
            let conn = sql.lock()?;
            // A pending turn would make the conversation's delete refuse; nothing will run it.
            conn.execute(
                "DELETE FROM session_turn WHERE substr(channel, 1, 11) = ?1",
                crate::storage::sql::params![PREFIX],
            )?;
            let rows = conn.query_all(
                "SELECT agent_id, channel, topic FROM session_history WHERE substr(channel, 1, 11) = ?1 \
                 UNION SELECT agent_id, channel, topic FROM session_detail WHERE substr(channel, 1, 11) = ?1",
                crate::storage::sql::params![PREFIX],
            )?;
            let mut sessions = vec![];
            for row in rows {
                let agent: String = row.get(0)?;
                let channel: String = row.get(1)?;
                let topic: Option<String> = row.get(2)?;
                if let Some(id) = channel.strip_prefix(PREFIX) {
                    let session = VizierSession(agent, VizierChannelId::Workspace(id.to_string()), topic);
                    if !sessions.contains(&session) {
                        sessions.push(session);
                    }
                }
            }
            sessions
        };
        for session in &sessions {
            if let Err(e) = files.delete_conversation(session).await {
                tracing::warn!(session = %session.to_slug(), "could not delete a Workspace conversation: {e}");
            }
        }
        {
            let conn = sql.lock()?;
            conn.execute(
                "DELETE FROM notification WHERE category = ?1",
                crate::storage::sql::params!["workspace_message"],
            )?;
            for table in Self::WORKSPACE_TABLES {
                conn.execute_batch(&format!("DROP TABLE IF EXISTS {table}"))?;
            }
        }
        for role in storage.list_roles().await? {
            let kept: Vec<String> = role
                .permissions
                .iter()
                .filter(|p| !matches!(p.as_str(), "workspaces:create" | "all_workspaces:manage"))
                .cloned()
                .collect();
            if kept.len() != role.permissions.len() {
                storage.update_role(&role.role_id, &role.name, kept).await?;
            }
        }
        storage.save_state(key, serde_json::json!(true)).await?;
        if !sessions.is_empty() {
            tracing::info!("removed {} Workspace conversation(s) (Workspaces were removed)", sessions.len());
        }
        Ok(())
    }

    /// Set once every role holds only permissions of the current catalogue.
    pub const ROLE_PERMISSIONS_V1: &'static str = "migration.role_permissions_v1";

    /// Roles used to hold per-agent permissions in `all_agents:` / `owned_agents:` pairs; owning
    /// an agent and its shares answer those now. Every role, the system one included, is rewritten
    /// once through [`crate::storage::user::current_permissions`]. Never blocks startup: on failure
    /// the marker stays unset and the next start tries again. Tracked for removal in #82.
    pub(crate) async fn migrate_role_permissions(storage: &VizierStorage) -> Result<()> {
        use crate::storage::{state::StateStorage, user::UserStorage};
        let key = Self::ROLE_PERMISSIONS_V1.to_string();
        if storage.get_state(key.clone()).await?.is_some() {
            return Ok(());
        }
        let mut changed = 0;
        for role in storage.list_roles().await? {
            let current = crate::storage::user::current_permissions(&role.permissions);
            if current != role.permissions {
                storage.update_role(&role.role_id, &role.name, current).await?;
                changed += 1;
            }
        }
        storage.save_state(key, serde_json::json!(true)).await?;
        if changed > 0 {
            tracing::info!("rewrote the permissions of {changed} role(s) for the new permission model");
        }
        Ok(())
    }

    /// Spec 052: one-time tasks were stored with a `Z` (UTC) time; rewrite each to the local form
    /// of the same instant, so a task keeps its moment and now reads in the instance's zone.
    ///
    /// Only `OneTimeTask` rows are saved. A cron task's text is never rewritten (it now means local
    /// time, which is the change the upgrade notes describe), and a row that doesn't parse is
    /// skipped by the task list, so it can't hold the others back. Saving a task whose time is
    /// already local writes the same text, so a run interrupted before the marker is repeated
    /// safely, on SQLite and PostgreSQL alike. Tracked for removal in #82.
    async fn migrate_one_time_tasks_to_local(storage: &VizierStorage) -> Result<()> {
        use crate::{
            schema::TaskSchedule,
            storage::{state::StateStorage, task::TaskStorage},
        };

        let key = Self::ONE_TIME_TASK_LOCAL.to_string();
        if storage.get_state(key.clone()).await?.is_some() {
            return Ok(());
        }
        let mut rewritten = 0;
        for task in storage.get_task_list(None, None).await? {
            if matches!(task.schedule, TaskSchedule::OneTimeTask(_)) {
                storage.save_task(task).await?;
                rewritten += 1;
            }
        }
        storage.save_state(key, serde_json::json!(true)).await?;
        if rewritten > 0 {
            tracing::info!("rewrote {rewritten} one-time task(s) in local time");
        }
        Ok(())
    }

    async fn migrate_task_requester(sql: &SqlStore) -> Result<()> {
        if sql.backend() != Backend::Sqlite {
            return Ok(());
        }
        Self::on_sqlite(sql, Self::migrate_task_requester_sqlite)
    }

    fn migrate_task_requester_sqlite(conn: &rusqlite::Connection) -> Result<()> {
        const MARKER: &str = "migration__task_requester__v1";

        if Self::migration_done(conn, MARKER)? {
            return Ok(());
        }

        let rows: Vec<(String, String)> = {
            let mut stmt = conn.prepare("SELECT id, data FROM task")?;
            let mapped = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            mapped.filter_map(|r| r.ok()).collect()
        };

        let mut migrated = 0;
        for (id, data) in rows {
            let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&data) else {
                tracing::warn!(
                    "skipping requester migration for task '{}': unparseable data",
                    id
                );
                continue;
            };
            let Some(object) = value.as_object_mut() else {
                continue;
            };
            if object.contains_key("requester") {
                continue;
            }
            // A task with neither field is already broken; `"user"` is the literal the web
            // form used to default to, and it migrates as faithfully as anything else would.
            let user = match object.remove("user") {
                Some(serde_json::Value::String(user)) => user,
                _ => continue,
            };
            object.insert("requester".to_string(), serde_json::json!({ "user": user }));

            match serde_json::to_string(&value) {
                Ok(data) => {
                    conn.execute(
                        "UPDATE task SET data = ?1 WHERE id = ?2",
                        rusqlite::params![data, id],
                    )?;
                    migrated += 1;
                }
                Err(e) => tracing::warn!("failed to re-encode task '{}': {}", id, e),
            }
        }

        Self::mark_migration_done(conn, MARKER)?;

        if migrated > 0 {
            tracing::info!("migrated {} task(s) from user to requester", migrated);
        }

        Ok(())
    }
}

/// The usage event a saved reply carried, for [`VizierDependencies::migrate_reply_usage`]: its
/// totals as one row, `legacy`, with no turn, round or served model.
fn reply_usage_event(history: &SessionHistory) -> Option<crate::schema::usage::UsageEvent> {
    use crate::schema::{VizierResponseContent, metrics::TokenCounts};

    let SessionHistoryContent::Response(response) = &history.content else {
        return None;
    };
    let stats = match &response.content {
        VizierResponseContent::Message { stats, .. } => stats.as_ref(),
        VizierResponseContent::AudioReply(_, _, stats) => stats.as_ref(),
        _ => None,
    }?;
    let session = &history.vizier_session;
    Some(crate::schema::usage::UsageEvent {
        agent_id: session.0.clone(),
        at: history.timestamp,
        activity: session.1.usage_activity(),
        channel: Some(session.1.to_slug()),
        topic: session.2.clone(),
        place: session.usage_place(),
        turn_id: None,
        round: None,
        provider: stats
            .provider
            .as_ref()
            .map(|p| p.to_string())
            .unwrap_or_default(),
        model: stats.model.clone().unwrap_or_default(),
        served_model: None,
        tokens: TokenCounts::from(stats),
        duration_ms: stats.duration.as_millis() as u64,
        legacy: true,
        kind: crate::schema::usage::UsageKind::Text,
        variant: None,
        units: Default::default(),
        measured: false,
        local: false,
        call_id: None,
    })
}

#[cfg(test)]
mod usage_migration_tests {
    use super::*;
    use crate::{
        schema::{
            VizierChannelId, VizierResponse, VizierResponseContent, VizierResponseStats,
            VizierSession, usage::UsageActivity,
        },
        storage::{
            history::HistoryStorage,
            sqlite::SqlStorage,
            usage::{UsageGrouping, UsageQuery, UsageStorage},
        },
    };

    fn setup() -> (VizierStorage, SqlStore, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::storage::sqlite::init_artifact_schema(&conn).unwrap();
        crate::storage::sqlite::init_history_schema(&conn).unwrap();
        crate::storage::sqlite::init_reaction_schema(&conn).unwrap();
        crate::storage::sqlite::init_usage_schema(&conn).unwrap();
        conn.execute_batch("CREATE TABLE state (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .unwrap();
        let conn = SqlStore::sqlite(conn);
        let storage = VizierStorage::new(SqlStorage::new(
            conn.clone(),
        ));
        (storage, conn, dir)
    }

    fn reply(input: u64, output: u64, model: Option<&str>) -> SessionHistoryContent {
        SessionHistoryContent::Response(VizierResponse {
            timestamp: crate::time::now(),
            content: VizierResponseContent::Message {
                content: "hi".into(),
                stats: Some(VizierResponseStats {
                    total_input_tokens: input,
                    total_cached_input_tokens: input / 2,
                    total_output_tokens: output,
                    total_tokens: input + output,
                    provider: model.map(|_| "anthropic".parse().unwrap()),
                    model: model.map(str::to_string),
                    ..Default::default()
                }),
            },
            ..Default::default()
        })
    }

    #[tokio::test]
    async fn carried_over_replies_keep_their_totals_and_the_carry_over_runs_once() {
        let (storage, conn, _d) = setup();
        let discord = VizierSession("a".into(), VizierChannelId::DiscordChanel(1), None);
        let task = VizierSession(
            "a".into(),
            VizierChannelId::Task("brief".into(), crate::time::now()),
            None,
        );
        storage
            .save_session_history(discord.clone(), reply(1000, 100, Some("sonnet")))
            .await
            .unwrap();
        storage
            .save_session_history(discord, reply(500, 50, None))
            .await
            .unwrap();
        storage
            .save_session_history(task.clone(), reply(200, 20, Some("sonnet")))
            .await
            .unwrap();
        // Not a reply with stats: carries nothing.
        storage
            .save_session_history(task, SessionHistoryContent::Command("checkpoint".into()))
            .await
            .unwrap();

        VizierDependencies::migrate_reply_usage(&storage, &conn)
            .await
            .unwrap();
        VizierDependencies::migrate_reply_usage(&storage, &conn)
            .await
            .unwrap();

        let q = UsageQuery {
            agent_id: "a".into(),
            start: crate::time::epoch(),
            end: crate::time::now() + chrono::Duration::days(1),
            activity: None,
            kind: None,
            conversation: None,
        };
        let groups = storage
            .usage_groups(&q, UsageGrouping::Activity)
            .await
            .unwrap();
        let sum = |a: UsageActivity| -> (u64, u64, u64) {
            groups
                .iter()
                .filter(|g| g.activity == Some(a))
                .fold((0, 0, 0), |(c, i, o), g| {
                    (c + g.calls, i + g.tokens.input, o + g.tokens.output)
                })
        };
        assert_eq!(
            sum(UsageActivity::Chat),
            (2, 1500, 150),
            "no double count on the second run"
        );
        assert_eq!(sum(UsageActivity::Scheduled), (1, 200, 20));
        assert!(
            groups
                .iter()
                .any(|g| g.provider.is_empty() && g.model.is_empty())
        );
        assert!(
            storage
                .get_state(VizierDependencies::USAGE_ACCOUNTING_SINCE.into())
                .await
                .unwrap()
                .is_some()
        );
    }
}

#[cfg(test)]
mod encryption_startup_tests {
    use super::*;
    use crate::storage::secret::SecretStorage;

    /// T022: `VizierDependencies::new` converts plaintext before constructing the main storage,
    /// so no consumer can run mid-conversion; `migrate_agent_cores` still sees `core`; and a
    /// second start is a no-op.
    #[tokio::test]
    async fn startup_migrates_before_consumers_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_string_lossy().to_string();

        // A pre-encryption workspace: schema plus one plaintext secret.
        {
            let conn = SqlStorage::open_connection(&workspace).unwrap();
            conn.execute_batch(
                "INSERT INTO agent_secret (agent_id, name, value, created_at, updated_at, updated_by)
                 VALUES ('dp-a', 'TOKEN', 'startup-secret-abc123', 'now', 'now', '\"admin\"');",
            )
            .unwrap();
        }

        let config = VizierConfig {
            workspace: workspace.clone(),
            ..Default::default()
        };

        let deps = VizierDependencies::new(config.clone()).await.unwrap();
        assert_eq!(
            deps.storage
                .get_agent_secret("dp-a", "TOKEN")
                .await
                .unwrap()
                .as_deref(),
            Some("startup-secret-abc123")
        );
        let raw: String = {
            let conn = deps.sql.lock().unwrap();
            conn.query_row(
                "SELECT value FROM agent_secret WHERE agent_id = 'dp-a' AND name = 'TOKEN'",
                [],
                |row| row.get(0),
            )
            .unwrap()
        };
        assert!(raw.starts_with("enc:v1:"), "{raw}");
        let marker: Option<String> = {
            let conn = deps.sql.lock().unwrap();
            conn.query_row(
                "SELECT value FROM state WHERE key = 'migration.secrets_encrypted_v1'",
                [],
                |row| row.get(0),
            )
            .ok()
        };
        assert_eq!(marker.as_deref(), Some("true"));
        drop(deps);

        // Second start: same value, no re-encryption.
        let deps = VizierDependencies::new(config).await.unwrap();
        assert_eq!(
            deps.storage
                .get_agent_secret("dp-a", "TOKEN")
                .await
                .unwrap()
                .as_deref(),
            Some("startup-secret-abc123")
        );
        let raw_again: String = {
            let conn = deps.sql.lock().unwrap();
            conn.query_row(
                "SELECT value FROM agent_secret WHERE agent_id = 'dp-a' AND name = 'TOKEN'",
                [],
                |row| row.get(0),
            )
            .unwrap()
        };
        assert_eq!(raw, raw_again);
    }

    #[tokio::test]
    async fn the_tool_backfill_carries_a_local_shell_and_http_once() {
        use crate::{
            config::shell::{LocalShellConfig, ShellConfig},
            storage::{agent::AgentStorage, integration::IntegrationStorage},
        };

        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        let deps = VizierDependencies::new(config).await.unwrap();

        let mut with_shell = crate::tests_support::agent_config("shell");
        with_shell.tools.shell = Some(ShellConfig::Local(LocalShellConfig {
            path: "/srv/work".into(),
            env: Some(std::collections::HashMap::from([(
                "A".to_string(),
                "1".to_string(),
            )])),
        }));
        deps.storage
            .create_agent("shell", &with_shell)
            .await
            .unwrap();

        let mut with_web = crate::tests_support::agent_config("web");
        with_web.tools.http_client.enabled = true;
        deps.storage.create_agent("web", &with_web).await.unwrap();

        // The first start had no agents, so it only set the flag. Simulate an upgrade.
        {
            let conn = deps.sql.lock().unwrap();
            conn.execute(
                "DELETE FROM state WHERE key = ?1",
                [VizierDependencies::TOOLS_AS_ADDONS_SEEDED],
            )
            .unwrap();
        }
        deps.seed_tool_addons().await;

        let shells = deps.storage.list_agent_integrations("shell").await.unwrap();
        assert_eq!(shells.len(), 1);
        assert_eq!(shells[0].kind, "shell");
        assert_eq!(shells[0].settings["env"], "A=1");
        let web = deps.storage.list_agent_integrations("web").await.unwrap();
        assert_eq!(web.len(), 1);
        assert_eq!(web[0].kind, "http");

        // A second run adds nothing back after a removal.
        let event = crate::schema::EventDraft::new(
            crate::schema::Requester::User("p".into()),
            crate::schema::EventAction::Deleted,
        );
        deps.storage
            .delete_integration(&shells[0].id, &event)
            .await
            .unwrap();
        deps.seed_tool_addons().await;
        assert!(
            deps.storage
                .list_agent_integrations("shell")
                .await
                .unwrap()
                .is_empty()
        );
    }
}

#[cfg(test)]
mod one_time_task_tests {
    use super::*;
    use crate::{
        schema::{Requester, Task, TaskSchedule},
        storage::sqlite::SqlStorage,
    };

    fn setup() -> (VizierStorage, SqlStore, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE state (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .unwrap();
        let conn = SqlStore::sqlite(conn);
        let storage = VizierStorage::new(SqlStorage::new(
            conn.clone(),
        ));
        (storage, conn, dir)
    }

    fn task(slug: &str, schedule: TaskSchedule) -> Task {
        Task {
            slug: slug.into(),
            requester: Requester::User("alice".into()),
            agent_id: "a".into(),
            title: slug.into(),
            instruction: "do".into(),
            is_active: true,
            schedule,
            last_executed_at: None,
            timestamp: "2026-11-01T00:00:00Z".parse().unwrap(),
        }
    }

    async fn stored(storage: &VizierStorage, slug: &str) -> serde_json::Value {
        serde_json::to_value(storage.get_task("a".into(), slug.into()).await.unwrap().unwrap()).unwrap()
    }

    #[tokio::test]
    async fn one_time_tasks_keep_their_moment_and_cron_rows_are_untouched() {
        use crate::storage::{state::StateStorage, task::TaskStorage};

        let (storage, sql, _dir) = setup();
        {
            let conn = sql.lock().unwrap();
            conn.execute_batch(
                "CREATE TABLE task (id TEXT PRIMARY KEY, agent_id TEXT NOT NULL, slug TEXT NOT NULL, \
                 is_active INTEGER NOT NULL DEFAULT 1, data TEXT NOT NULL);",
            )
            .unwrap();
            crate::storage::migrations::task::up(&conn).unwrap();
        }
        let expected: crate::time::Timestamp = "2099-01-01T02:00:00Z".parse().unwrap();
        storage.save_task(task("once", TaskSchedule::OneTimeTask(expected))).await.unwrap();
        storage.save_task(task("cron", TaskSchedule::CronTask("0 9 * * *".into()))).await.unwrap();
        let cron = stored(&storage, "cron").await;

        VizierDependencies::migrate_one_time_tasks_to_local(&storage).await.unwrap();

        // The same instant, in the instance's local form.
        let after = stored(&storage, "once").await;
        assert_eq!(after["schedule"]["OneTimeTask"], serde_json::to_value(expected).unwrap());
        assert_eq!(stored(&storage, "cron").await, cron);
        assert!(storage.get_state(VizierDependencies::ONE_TIME_TASK_LOCAL.into()).await.unwrap().is_some());

        // A second run changes nothing.
        VizierDependencies::migrate_one_time_tasks_to_local(&storage).await.unwrap();
        assert_eq!(stored(&storage, "once").await, after);
    }
}


/// A workspace of the removed filesystem backend keeps its agents, schedules and chats.
#[cfg(test)]
mod filesystem_import_tests {
    use super::*;
    use crate::{
        config::storage::StorageConfig,
        schema::{Requester, Task, TaskSchedule, VizierChannelId, VizierSessionDetail},
        storage::{
            agent::AgentStorage, fs::FileSystemStorage, session::SessionStorage, task::TaskStorage,
        },
    };

    #[tokio::test]
    async fn the_import_survives_the_table_conversions() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_string_lossy().to_string();
        let fs = FileSystemStorage::new(workspace.clone()).await.unwrap();
        fs.create_agent("pele", &crate::tests_support::agent_config("pele")).await.unwrap();
        fs.save_task(Task {
            slug: "weekly".into(),
            requester: Requester::User("ana".into()),
            agent_id: "pele".into(),
            title: "Weekly".into(),
            instruction: "count".into(),
            is_active: true,
            schedule: TaskSchedule::CronTask("0 9 * * 1".into()),
            last_executed_at: None,
            timestamp: crate::time::now(),
        })
        .await
        .unwrap();
        let channel = VizierChannelId::HTTP("ana".into(), "vizier-webui".into());
        fs.save_session_detail(VizierSessionDetail {
            agent_id: "pele".into(),
            channel: channel.clone(),
            topic: Some("q4".into()),
            title: "Q4 invoices".into(),
            is_thinking: false,
        })
        .await
        .unwrap();

        // The removed backend's files are read by today's lenient reader, which takes the person
        // as a map, not as the YAML tag its writer would use now.
        let file = format!("{workspace}/agents/pele/tasks/weekly.md");
        let written = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, written.replace("requester: !user ana", "requester:\n  user: ana")).unwrap();
        let deps = VizierDependencies::new(VizierConfig {
            workspace,
            storage: StorageConfig::Filesystem,
            ..Default::default()
        })
        .await
        .unwrap();

        assert_eq!(deps.storage.get_agent("pele").await.unwrap().unwrap().name, "Agent pele");
        assert_eq!(deps.storage.get_task_list(None, None).await.unwrap().len(), 1);
        let chats = deps.storage.get_session_list("pele".into(), Some(channel)).await.unwrap();
        assert_eq!(chats.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Q4 invoices"]);
    }
}

/// Spec 064: the one-time removal of Workspace data.
#[cfg(test)]
mod drop_workspaces_tests {
    use std::sync::Arc;

    use super::VizierDependencies;
    use crate::{
        schema::{SessionHistoryContent, VizierChannelId, VizierRequest, VizierRequestContent, VizierSession},
        storage::{
            VizierStorage, history::HistoryStorage, sql::SqlStore,
            sqlite::SqlStorage, state::StateStorage, user::UserStorage,
        },
    };

    fn chat(text: &str) -> SessionHistoryContent {
        SessionHistoryContent::Request(VizierRequest {
            content: VizierRequestContent::Chat(text.into()),
            ..Default::default()
        })
    }

    #[tokio::test]
    async fn workspace_data_goes_once_and_nothing_else_does() {
        let dir = tempfile::tempdir().unwrap();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        SqlStorage::init_schema(&conn).unwrap();
        // What a 053 install left: a Workspace table and a member agent's record of a topic.
        conn.execute_batch("CREATE TABLE workspace (id TEXT PRIMARY KEY); INSERT INTO workspace VALUES ('w1');")
            .unwrap();
        let sql = SqlStore::sqlite(conn);
        let storage = VizierStorage::new(SqlStorage::new(
            sql.clone(),
        ));
        let files = crate::session_files::SessionFiles::new(
            Arc::new(storage.clone()),
            crate::file_manager::FileManager::new(
                dir.path(),
                Arc::new(crate::storage::blob::LocalBlobStore::new(dir.path())),
            ),
        );
        let topic = VizierSession("a".into(), VizierChannelId::Workspace("w1".into()), Some("t1".into()));
        let chat_session = VizierSession(
            "a".into(),
            VizierChannelId::HTTP("ana".into(), "webui".into()),
            Some("c".into()),
        );
        storage.save_session_history(topic.clone(), chat("in the workspace")).await.unwrap();
        storage.save_session_history(chat_session.clone(), chat("in a chat")).await.unwrap();
        let role = storage
            .create_role("maker", vec!["workspaces:create".into(), "all_agents:view".into()], false)
            .await
            .unwrap();

        VizierDependencies::migrate_drop_workspaces(&storage, &sql, &files).await.unwrap();

        assert!(storage.list_session_history(topic.clone(), None, None, None).await.unwrap().is_empty());
        assert_eq!(storage.list_session_history(chat_session.clone(), None, None, None).await.unwrap().len(), 1);
        let role = storage.get_role(&role.role_id).await.unwrap().unwrap();
        assert_eq!(role.permissions, vec!["all_agents:view".to_string()]);
        let left: i64 = sql
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'workspace'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0, "the table is dropped");
        assert!(storage.get_state(VizierDependencies::WORKSPACES_DROPPED.into()).await.unwrap().is_some());

        // Once: a second run does nothing, even to rows that look like Workspace ones.
        storage.save_session_history(topic.clone(), chat("late")).await.unwrap();
        VizierDependencies::migrate_drop_workspaces(&storage, &sql, &files).await.unwrap();
        assert_eq!(storage.list_session_history(topic, None, None, None).await.unwrap().len(), 1);
    }
}

#[cfg(test)]
mod role_permissions_tests {
    use super::VizierDependencies;
    use crate::storage::{VizierStorage, sql::SqlStore, sqlite::SqlStorage, state::StateStorage, user::UserStorage};

    fn storage() -> VizierStorage {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        SqlStorage::init_schema(&conn).unwrap();
        VizierStorage::new(SqlStorage::new(SqlStore::sqlite(conn)))
    }

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|x| x.to_string()).collect()
    }

    #[tokio::test]
    async fn roles_are_rewritten_once() {
        let storage = storage();
        let member = storage
            .create_role(
                "Member",
                v(&["all_agents:create", "owned_agents:edit", "owned_agents:secret", "agents:shell_config", "model_override"]),
                false,
            )
            .await
            .unwrap();
        let admin = storage
            .create_role("Admin", v(&["all_agents:view", "all_agents:edit", "all_agents:view_artifacts"]), false)
            .await
            .unwrap();
        let narrow = storage.create_role("Narrow", v(&["all_agents:view_artifacts"]), false).await.unwrap();

        VizierDependencies::migrate_role_permissions(&storage).await.unwrap();

        let get = |id: String| {
            let storage = storage.clone();
            async move { storage.get_role(&id).await.unwrap().unwrap().permissions }
        };
        assert_eq!(get(member.role_id.clone()).await, v(&["agents:create", "agents:secrets", "agents:shell", "agents:model_override"]));
        assert_eq!(get(admin.role_id.clone()).await, v(&["agents:view_all", "agents:manage_all"]));
        assert!(get(narrow.role_id.clone()).await.is_empty());
        assert!(storage.get_state(VizierDependencies::ROLE_PERMISSIONS_V1.into()).await.unwrap().is_some());

        // Once: a role written in the old names afterwards is left as it is.
        storage.update_role(&narrow.role_id, "Narrow", v(&["all_agents:view"])).await.unwrap();
        VizierDependencies::migrate_role_permissions(&storage).await.unwrap();
        assert_eq!(get(narrow.role_id).await, v(&["all_agents:view"]));
    }
}

/// Spec 070: the one-time move of memory files into the database.
#[cfg(test)]
mod memory_migration_tests {
    use anyhow::{Result, anyhow};

    use super::VizierDependencies;
    use crate::{
        config::{ChunkLimits, VizierConfig},
        indexer::{VizierIndexer, noop::NoopIndexer},
        schema::RevisionOrigin,
        storage::{
            VizierStorage,
            document::{BlobDocumentStore, DocumentStore},
            memory_bundle::BundleMemoryStore,
            sql::{SqlStore, params},
            sqlite::SqlStorage,
            state::StateStorage,
        },
    };

    struct Fixture {
        files: BlobDocumentStore,
        storage: VizierStorage,
        sql: SqlStore,
        memory: BundleMemoryStore,
        dir: tempfile::TempDir,
    }

    fn fixture(agents: &[&str]) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        SqlStorage::init_schema(&conn).unwrap();
        for agent in agents {
            conn.execute(
                "INSERT INTO agent_config (agent_id, name, provider, model, settings) VALUES (?1, ?1, 'p', 'm', '{}')",
                [agent],
            )
            .unwrap();
        }
        let sql = SqlStore::sqlite(conn);
        Fixture {
            files: BlobDocumentStore::local(dir.path().to_path_buf()),
            storage: VizierStorage::new(SqlStorage::new(sql.clone())),
            memory: BundleMemoryStore::new(sql.clone()),
            sql,
            dir,
        }
    }

    /// A concept file as earlier releases wrote it.
    fn concept(path: &str, title: &str, body: &str) -> String {
        format!(
            "---\nslug: {path}\ntitle: {title}\ncreated_at: 2024-01-01T10:00:00Z\n\
             updated_at: 2024-02-02T10:00:00Z\nagent_id: a\nbundle: default\ntags:\n- t\n\
             keywords: []\nrelations: []\nattachments: []\nattachment_count: 0\n\
             read_count: 3\n---\n{body}"
        )
    }

    impl Fixture {
        async fn file(&self, path: &str, text: &str) {
            self.files.put(path, text.as_bytes().to_vec()).await.unwrap();
        }

        /// A cached row as earlier releases kept one beside a file: no body.
        fn cached_row(&self, agent: &str, bundle: &str, path: &str) {
            self.sql
                .lock()
                .unwrap()
                .execute(
                    "INSERT INTO memory_node
                        (agent_id, bundle, path, slug, title, tags_json, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?3, 'cached', '[]',
                             '2024-01-01T00:00:00+00:00', '2024-01-01T00:00:00+00:00')",
                    params![agent, bundle, path],
                )
                .unwrap();
        }

        fn count(&self, sql: &str) -> i64 {
            self.sql
                .lock()
                .unwrap()
                .query_row(sql, params![], |row| row.get(0))
                .unwrap()
        }

        async fn run(&self, files: &dyn DocumentStore) -> Result<()> {
            VizierDependencies::migrate_memory_into_database(files, &self.storage, &self.sql).await
        }

        async fn done(&self) -> bool {
            self.storage
                .get_state(VizierDependencies::MEMORY_IN_DATABASE.into())
                .await
                .unwrap()
                .is_some()
        }

        async fn read(&self, agent: &str, bundle: &str, path: &str) -> Option<crate::schema::Memory> {
            self.memory
                .get_memory_detail(agent.into(), Some(bundle.into()), path.into())
                .await
                .unwrap()
        }
    }

    /// A file store that fails to list one agent, or to read one file.
    struct Flaky<'a> {
        inner: &'a BlobDocumentStore,
        no_list: &'a str,
        no_get: &'a str,
    }

    #[async_trait::async_trait]
    impl DocumentStore for Flaky<'_> {
        async fn get(&self, path: &str) -> Result<Option<Vec<u8>>> {
            if path == self.no_get {
                return Err(anyhow!("unreachable"));
            }
            self.inner.get(path).await
        }
        async fn put(&self, _path: &str, _bytes: Vec<u8>) -> Result<()> {
            panic!("the migration never writes a file");
        }
        async fn delete(&self, _path: &str) -> Result<()> {
            panic!("the migration never deletes a file");
        }
        async fn list(&self, prefix: &str) -> Result<Vec<String>> {
            if prefix == self.no_list {
                return Err(anyhow!("unreachable"));
            }
            self.inner.list(prefix).await
        }
    }

    #[tokio::test]
    async fn memory_files_move_into_the_database() {
        let f = fixture(&["a", "b"]);
        let note = concept("note", "Note", "the body, linking [[other/x]]");
        let broken = "---\ntitle: [unclosed\n---\nbody";
        f.file("a/memory/default/note.md", &note).await;
        f.file("a/memory/default/people/bred.md", &concept("people/bred", "Bred", "runs"))
            .await;
        f.file("a/memory/other/x.md", &concept("x", "X", "x")).await;
        f.file("a/memory/default/broken.md", broken).await;
        f.file("a/memory/default/index.md", "# default\n").await;
        f.file("a/memory/default/log.md", "# default log\n").await;
        f.file("a/memory/flat.md", &concept("flat", "Flat", "pre-bundle")).await;
        f.file("nobody/memory/default/y.md", &concept("y", "Y", "orphan")).await;
        f.cached_row("a", "default", "note");
        f.cached_row("a", "default", "gone");

        // Through the guard that panics on any write or delete.
        let guarded = Flaky { inner: &f.files, no_list: "", no_get: "" };
        f.run(&guarded).await.unwrap();

        let moved = f.read("a", "default", "note").await.unwrap();
        assert_eq!(moved.title, "Note");
        assert_eq!(moved.content, "the body, linking [[other/x]]");
        assert_eq!(moved.tags, vec!["t".to_string()]);
        assert_eq!(moved.read_count, 3);
        assert_eq!(moved.created_at.timestamp(), 1_704_103_200);
        assert_eq!(moved.updated_at.timestamp(), 1_706_868_000);
        assert!(f.read("a", "default", "people/bred").await.is_some());
        let related = f
            .memory
            .get_related_memories("a".into(), Some("default".into()), "note".into())
            .await
            .unwrap();
        assert_eq!(related.len(), 1);
        assert_eq!(related[0].slug, "x");

        assert!(f.read("a", "default", "broken").await.is_none());
        assert!(f.read("a", "default", "gone").await.is_none());
        assert_eq!(
            f.count("SELECT COUNT(*) FROM memory_node WHERE content IS NULL"),
            2,
            "the unparseable and the missing document keep their rows"
        );
        assert_eq!(f.count("SELECT COUNT(*) FROM memory_node"), 5);
        assert_eq!(f.count("SELECT COUNT(*) FROM memory_revision"), 0);
        assert!(f.done().await);
        assert_eq!(
            std::fs::read_to_string(f.dir.path().join("a/memory/default/note.md")).unwrap(),
            note
        );
    }

    #[tokio::test]
    async fn an_interrupted_memory_migration_finishes_without_duplicates() {
        let f = fixture(&["a"]);
        for path in ["one", "two", "three"] {
            f.file(&format!("a/memory/default/{path}.md"), &concept(path, path, path))
                .await;
        }
        let flaky = Flaky {
            inner: &f.files,
            no_list: "",
            no_get: "a/memory/default/two.md",
        };
        assert!(f.run(&flaky).await.is_err());
        assert!(!f.done().await);
        assert!(f.read("a", "default", "one").await.is_some());
        assert!(f.read("a", "default", "two").await.is_none());

        // Between the runs one moved document is edited and another deleted.
        let indexer = VizierIndexer::build(NoopIndexer);
        let origin = RevisionOrigin::system(crate::schema::RevisionTrigger::Conversation);
        f.memory
            .write_memory(
                "a".into(),
                None,
                Some("one".into()),
                false,
                "one".into(),
                "edited since".into(),
                vec![],
                &origin,
                &indexer,
                &ChunkLimits::default(),
            )
            .await
            .unwrap();
        f.memory
            .delete_memory("a".into(), None, "three".into(), &origin, &indexer)
            .await
            .unwrap();

        f.run(&f.files).await.unwrap();
        assert!(f.done().await);
        assert_eq!(
            f.read("a", "default", "one").await.unwrap().content,
            "edited since",
            "never overwritten"
        );
        assert!(f.read("a", "default", "two").await.is_some());
        assert!(f.read("a", "default", "three").await.is_none(), "not brought back");
        assert_eq!(f.count("SELECT COUNT(*) FROM memory_node"), 2);

        // Once: a later file is not picked up.
        f.file("a/memory/default/late.md", &concept("late", "Late", "late")).await;
        f.run(&f.files).await.unwrap();
        assert!(f.read("a", "default", "late").await.is_none());
    }

    #[tokio::test]
    async fn a_store_failure_leaves_the_marker_unset() {
        let f = fixture(&["a", "b"]);
        f.file("a/memory/default/note.md", &concept("note", "A", "a")).await;
        f.file("b/memory/default/note.md", &concept("note", "B", "b")).await;
        let flaky = Flaky {
            inner: &f.files,
            no_list: "a/memory",
            no_get: "",
        };
        let err = f.run(&flaky).await.unwrap_err();
        assert!(err.to_string().contains("a: "), "{err}");
        assert!(!f.done().await);
        assert!(f.read("b", "default", "note").await.is_some(), "the others move");

        f.run(&f.files).await.unwrap();
        assert!(f.done().await);
        assert!(f.read("a", "default", "note").await.is_some());
    }

    /// A wrong file-store setting, or files that were not copied.
    #[tokio::test]
    async fn an_agent_with_rows_and_no_files_leaves_the_marker_unset() {
        let f = fixture(&["a", "fresh"]);
        f.cached_row("a", "core", "soul");
        assert!(f.run(&f.files).await.is_err());
        assert!(!f.done().await);

        // The identity seed leaves the recorded document alone, so nothing is lost.
        let indexer = VizierIndexer::build(NoopIndexer);
        let seeded = f
            .memory
            .seed_identity("a", None, &indexer, &ChunkLimits::default())
            .await
            .unwrap();
        assert!(!seeded);
        // An agent with no recorded memory is seeded as usual, and being only in the database
        // does not make it look unfinished.
        assert!(
            f.memory
                .seed_identity("fresh", None, &indexer, &ChunkLimits::default())
                .await
                .unwrap()
        );

        f.file("a/memory/core/soul.md", &concept("soul", "Core", "who I am")).await;
        f.run(&f.files).await.unwrap();
        assert!(f.done().await);
        assert_eq!(f.read("a", "core", "soul").await.unwrap().content, "who I am");
    }

    #[tokio::test]
    async fn an_unreadable_identity_is_never_overwritten_by_the_seed() {
        let f = fixture(&["a"]);
        f.file("a/memory/core/soul.md", "---\ntitle: [unclosed\n---\nwho I am").await;
        f.run(&f.files).await.unwrap();
        let indexer = VizierIndexer::build(NoopIndexer);
        let seeded = f
            .memory
            .seed_identity("a", Some("template".into()), &indexer, &ChunkLimits::default())
            .await
            .unwrap();
        assert!(!seeded);
        assert!(f.read("a", "core", "soul").await.is_none());
    }

    /// The whole startup, on a workspace whose memory files cannot be found.
    #[tokio::test]
    async fn startup_goes_on_when_the_move_cannot_finish() {
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        {
            let deps = VizierDependencies::new(config.clone()).await.unwrap();
            let conn = deps.sql.lock().unwrap();
            conn.execute(
                "INSERT INTO agent_config (agent_id, name, provider, model, settings) VALUES ('a', 'a', 'p', 'm', '{}')",
                params![],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO memory_node
                    (agent_id, bundle, path, slug, title, tags_json, created_at, updated_at)
                 VALUES ('a', 'core', 'soul', 'soul', 'Core', '[]',
                         '2024-01-01T00:00:00+00:00', '2024-01-01T00:00:00+00:00')",
                params![],
            )
            .unwrap();
            conn.execute(
                "DELETE FROM state WHERE key = ?1",
                params![VizierDependencies::MEMORY_IN_DATABASE],
            )
            .unwrap();
        }
        let deps = VizierDependencies::new(config).await.expect("startup goes on");
        let marker = deps
            .storage
            .get_state(VizierDependencies::MEMORY_IN_DATABASE.into())
            .await
            .unwrap();
        assert!(marker.is_none());
    }
}

#[cfg(test)]
mod role_upgrade_tests {
    use crate::{
        config::VizierConfig,
        storage::user::{AVAILABLE_PERMISSIONS, UserStorage},
    };

    use super::VizierDependencies;

    /// An upgrade brings a new permission to the administrators and to nobody else.
    async fn reaches_only_the_system_role(new: &str) {
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig { workspace: dir.path().to_string_lossy().to_string(), ..Default::default() };
        let deps = VizierDependencies::new(config).await.unwrap();
        let storage = &deps.storage;
        let before: Vec<String> =
            AVAILABLE_PERMISSIONS.iter().filter(|p| **p != new).map(|p| p.to_string()).collect();
        let system = storage.get_system_role().await.unwrap().unwrap();
        storage.update_role(&system.role_id, &system.name, before.clone()).await.unwrap();
        let operator = storage.create_role("operator", before.clone(), false).await.unwrap();

        VizierDependencies::migrate_users(storage).await.unwrap();

        let system = storage.get_system_role().await.unwrap().unwrap();
        assert!(system.permissions.iter().any(|p| p == new));
        let operator = storage.get_role(&operator.role_id).await.unwrap().unwrap();
        assert_eq!(operator.permissions, before);
    }

    #[tokio::test]
    async fn install_integrations_permission_reaches_only_the_system_role() {
        reaches_only_the_system_role(crate::access::perm::SETTINGS_INTEGRATIONS).await;
    }

    #[tokio::test]
    async fn global_secret_refs_permission_reaches_only_the_system_role() {
        reaches_only_the_system_role(crate::access::perm::SETTINGS_SECRETS).await;
    }

    #[tokio::test]
    async fn cleanup_permission_reaches_only_the_system_role() {
        reaches_only_the_system_role(crate::access::perm::SETTINGS_CLEANUP).await;
    }
}
