use crate::time::Timestamp;
use std::sync::Arc;

use anyhow::Result;

use crate::{
    config::provider::ProviderId,
    schema::{
        AgentConfig, CoreRevision, CustomProvider, GlobalConfigEntry, PaginatedCoreRevisions,
        ProviderEntry, RevisionDiff, RevisionOrigin, RollbackResponse, SessionFileRecord,
        VizierSession,
    },
    storage::{
        agent::AgentStorage,
        artifact::ArtifactStorage,
        detached_script::DetachedScriptStorage,
        catalogue::{CachedLogo, CatalogueCacheStorage, CatalogueSnapshotRow},
        client_call::ClientCallStorage,
        dream::DreamStorage,
        dream_journal::DreamJournalStorage,
        fence::{Fence, FenceStorage, Scope},
        global_config::GlobalConfigStorage,
        history::HistoryStorage,
        integration::IntegrationStorage,
        media_catalogue::{MediaCatalogueSnapshotRow, MediaCatalogueStorage},
        catalogue_source::{CatalogueSourceRow, CatalogueSourceStorage},
        memory::MemoryStorage,
        notification::NotificationStorage,
        platform_link::PlatformLinkStorage,
        rail::RailStorage,
        agent_change::AgentChangeStorage,
        install_integration::InstallIntegrationStorage,
        provider::{CustomProviderStorage, ProviderStorage},
        collection::CollectionStorage,
        question::{QuestionStorage, SensitiveAskStorage},
        reaction::ReactionStorage,
        scratch::ScratchStorage,
        secret::SecretStorage,
        custom_tool::CustomToolStorage,
        session::SessionStorage,
        session_file::SessionFileStorage,
        sso_session::SsoSessionStorage,
        state::StateStorage,
        subagent::SubagentStorage,
        task::TaskStorage,
        task_run::TaskRunStorage,
        turn::TurnStorage,
        usage::UsageStorage,
        user::UserStorage,
    },
};

pub mod agent;
pub mod artifact;
pub mod detached_script;
pub mod subagent;
pub mod blob;
pub mod catalogue;
pub mod cleanup;
pub mod chunk;
pub mod client_call;
pub mod collection;
pub mod diff;
pub mod document;
pub mod dream;
pub mod dream_journal;
pub mod fence;
pub mod global_config;
pub mod global_secret;
pub mod history;
pub mod install_integration;
pub mod integration;
pub mod learning;
pub mod media_catalogue;
pub mod catalogue_source;
pub mod memory;
pub mod memory_bundle;
pub mod notification;
pub mod platform_link;
pub mod rail;
pub mod conversation_pin;
pub mod agent_change;
pub mod share;
pub mod upload;
pub mod provider;
pub mod question;
pub mod reaction;
pub mod rerank;
pub mod scratch;
pub mod secret;
pub mod custom_tool;
pub mod ui_page;
pub mod session;
pub mod session_file;
pub mod migrate;
pub mod migrations;
pub mod sql;
pub mod sso_session;
pub mod state;
pub mod task;
pub mod task_run;
pub mod trigger;
pub mod turn;
pub mod usage;
pub mod user;
pub mod whatsapp;

pub mod fs;
pub mod sqlite;

/// Open the configured database: the embedded SQLite file (default, and for a legacy
/// `filesystem` config that is about to be migrated into it) or PostgreSQL. PostgreSQL's URL comes
/// from the environment variable the config names; its schema is brought up to date here.
/// Errors are the fixed, credential-free messages of `contracts/configuration-and-cli.md`.
pub fn open_store(config: &crate::config::VizierConfig) -> Result<sql::SqlStore> {
    use crate::config::storage::StorageConfig;
    match &config.storage {
        StorageConfig::Sqlite | StorageConfig::Filesystem => Ok(sql::SqlStore::sqlite(
            sqlite::SqlStorage::open_connection(&config.workspace)?,
        )),
        StorageConfig::Postgres(pg) => {
            let url = std::env::var(&pg.url_env)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .ok_or_else(|| anyhow::anyhow!("storage: {} is not set", pg.url_env))?;
            let ca_pem = pg
                .ca_file
                .as_ref()
                .map(|path| {
                    std::fs::read(path).map_err(|e| {
                        anyhow::anyhow!("storage: cannot read ca_file {} ({})", path.display(), e.kind())
                    })
                })
                .transpose()?;
            let options = sql::PgOptions { max_size: pg.pool_size, ca_pem, ..Default::default() };
            let store = sql::SqlStore::new(Arc::new(sql::PgPool::connect(&url, &options)?));
            sql::postgres::migrate(&store.lock()?)?;
            Ok(store)
        }
    }
}

pub trait VizierStorageProvider
where
    Self: MemoryStorage
        + ArtifactStorage
        + TaskStorage
        + TaskRunStorage
        + trigger::TriggerStorage
        + DetachedScriptStorage
        + SubagentStorage
        + HistoryStorage
        + SessionStorage
        + StateStorage
        + UserStorage
        + AgentStorage
        + ProviderStorage
        + CustomProviderStorage
        + CollectionStorage
        + CatalogueCacheStorage
        + MediaCatalogueStorage
        + CatalogueSourceStorage
        + GlobalConfigStorage
        + DreamJournalStorage
        + DreamStorage
        + SessionFileStorage
        + SsoSessionStorage
        + ReactionStorage
        + IntegrationStorage
        + UsageStorage
        + ClientCallStorage
        + ScratchStorage
        + TurnStorage
        + SecretStorage
        + CustomToolStorage
        + ui_page::UiPageStorage
        + NotificationStorage
        + PlatformLinkStorage
        + RailStorage
        + conversation_pin::ConversationPinStorage
        + upload::UploadStorage
        + AgentChangeStorage
        + InstallIntegrationStorage
        + global_secret::GlobalSecretStorage
        + learning::LearningStorage
        + whatsapp::WhatsAppStorage
        + share::ShareStorage
        + cleanup::CleanupStorage
        + QuestionStorage
        + SensitiveAskStorage
        + FenceStorage,
{
}

#[derive(Clone)]
pub struct VizierStorage(Arc<Box<dyn VizierStorageProvider + Sync + Send + 'static>>);

impl VizierStorage {
    pub fn new<Storage: VizierStorageProvider + Sync + Send + 'static>(storage: Storage) -> Self {
        Self(Arc::new(Box::new(storage)))
    }
}

impl VizierStorageProvider for VizierStorage {}

#[async_trait::async_trait]
impl FenceStorage for VizierStorage {
    async fn claim(
        &self,
        scope: &Scope,
        node: &str,
        lease: Option<vizier_schema::FencingToken>,
    ) -> Result<Fence> {
        self.0.claim(scope, node, lease).await
    }

    fn ownership_lost(&self, scope: &Scope) -> tokio::sync::watch::Receiver<bool> {
        self.0.ownership_lost(scope)
    }
}

#[async_trait::async_trait]
impl SsoSessionStorage for VizierStorage {
    async fn get_sso_session(
        &self,
        profile: &str,
    ) -> Result<Option<crate::schema::SsoSessionSecret>> {
        self.0.get_sso_session(profile).await
    }

    async fn put_sso_session(
        &self,
        profile: &str,
        secret: &crate::schema::SsoSessionSecret,
        expected_revision: Option<u64>,
    ) -> Result<crate::storage::sso_session::SsoWrite> {
        self.0.put_sso_session(profile, secret, expected_revision).await
    }

    async fn delete_sso_session(&self, profile: &str) -> Result<()> {
        self.0.delete_sso_session(profile).await
    }
}

#[async_trait::async_trait]
impl UserStorage for VizierStorage {
    async fn get_user(&self, username: &str) -> Result<Option<crate::storage::user::User>> {
        self.0.get_user(username).await
    }

    async fn get_user_by_id(&self, user_id: &str) -> Result<Option<crate::storage::user::User>> {
        self.0.get_user_by_id(user_id).await
    }

    async fn create_user(
        &self,
        username: &str,
        password_hash: &str,
        role_id: &str,
    ) -> Result<crate::storage::user::User> {
        self.0.create_user(username, password_hash, role_id).await
    }

    async fn update_user(
        &self,
        user_id: &str,
        username: Option<&str>,
        role_id: Option<&str>,
    ) -> Result<()> {
        self.0.update_user(user_id, username, role_id).await
    }

    async fn delete_user(&self, user_id: &str) -> Result<()> {
        self.0.delete_user(user_id).await
    }

    async fn list_users(&self) -> Result<Vec<crate::storage::user::User>> {
        self.0.list_users().await
    }

    async fn update_password(&self, user_id: &str, password_hash: &str) -> Result<()> {
        self.0.update_password(user_id, password_hash).await
    }

    async fn user_exists(&self) -> Result<bool> {
        self.0.user_exists().await
    }

    async fn record_visit(
        &self,
        user_id: &str,
        now: Timestamp,
    ) -> Result<crate::storage::user::Visit> {
        self.0.record_visit(user_id, now).await
    }

    async fn get_visit(&self, user_id: &str) -> Result<crate::storage::user::Visit> {
        self.0.get_visit(user_id).await
    }

    async fn create_role(
        &self,
        name: &str,
        permissions: Vec<String>,
        is_system: bool,
    ) -> Result<crate::storage::user::Role> {
        self.0.create_role(name, permissions, is_system).await
    }

    async fn get_role(&self, role_id: &str) -> Result<Option<crate::storage::user::Role>> {
        self.0.get_role(role_id).await
    }

    async fn list_roles(&self) -> Result<Vec<crate::storage::user::Role>> {
        self.0.list_roles().await
    }

    async fn update_role(&self, role_id: &str, name: &str, permissions: Vec<String>) -> Result<()> {
        self.0.update_role(role_id, name, permissions).await
    }

    async fn update_role_models(
        &self,
        role_id: &str,
        models: Option<Vec<ProviderId>>,
    ) -> Result<()> {
        self.0.update_role_models(role_id, models).await
    }

    async fn delete_role(&self, role_id: &str) -> Result<()> {
        self.0.delete_role(role_id).await
    }

    async fn get_system_role(&self) -> Result<Option<crate::storage::user::Role>> {
        self.0.get_system_role().await
    }

    async fn get_user_profile(
        &self,
        user_id: &str,
    ) -> Result<Option<crate::storage::user::UserProfile>> {
        self.0.get_user_profile(user_id).await
    }

    async fn upsert_user_profile(
        &self,
        user_id: &str,
        profile: &crate::storage::user::UserProfile,
    ) -> Result<()> {
        self.0.upsert_user_profile(user_id, profile).await
    }

    async fn change_user_profile(
        &self,
        user_id: &str,
        patch: crate::storage::user::ProfilePatch,
    ) -> Result<crate::storage::user::ProfileChange> {
        self.0.change_user_profile(user_id, patch).await
    }

    async fn people(
        &self,
        ids: Option<&[String]>,
    ) -> Result<Vec<(crate::storage::user::User, Option<crate::storage::user::UserProfile>)>> {
        self.0.people(ids).await
    }

    async fn create_api_key(
        &self,
        user_id: &str,
        name: &str,
        key_hash: &str,
        prefix: &str,
        expires_at: Option<Timestamp>,
        capabilities: Option<Vec<String>>,
    ) -> Result<crate::storage::user::ApiKey> {
        self.0
            .create_api_key(user_id, name, key_hash, prefix, expires_at, capabilities)
            .await
    }

    async fn get_api_key_by_hash(
        &self,
        key_hash: &str,
    ) -> Result<Option<crate::storage::user::ApiKey>> {
        self.0.get_api_key_by_hash(key_hash).await
    }

    async fn list_api_keys(&self, user_id: &str) -> Result<Vec<crate::storage::user::ApiKey>> {
        self.0.list_api_keys(user_id).await
    }

    async fn delete_api_key(&self, key_id: &str) -> Result<()> {
        self.0.delete_api_key(key_id).await
    }

    async fn update_api_key_last_used(&self, key_id: &str) -> Result<()> {
        self.0.update_api_key_last_used(key_id).await
    }
}

#[async_trait::async_trait]
impl AgentStorage for VizierStorage {
    async fn list_agents(&self) -> Result<Vec<(String, AgentConfig)>> {
        self.0.list_agents().await
    }

    async fn agents_visible_to(&self, user_id: &str, all: bool) -> Result<Vec<(String, AgentConfig)>> {
        self.0.agents_visible_to(user_id, all).await
    }

    async fn agents_in_common(
        &self,
        a: &agent::AgentViewer,
        b: &agent::AgentViewer,
    ) -> Result<Vec<(String, String)>> {
        self.0.agents_in_common(a, b).await
    }

    async fn get_agent(&self, agent_id: &str) -> Result<Option<AgentConfig>> {
        self.0.get_agent(agent_id).await
    }

    async fn create_agent(&self, agent_id: &str, config: &AgentConfig) -> Result<()> {
        self.0.create_agent(agent_id, config).await
    }

    async fn update_agent(&self, agent_id: &str, config: &AgentConfig) -> Result<()> {
        self.0.update_agent(agent_id, config).await
    }

    async fn delete_agent(&self, agent_id: &str) -> Result<()> {
        self.0.delete_agent(agent_id).await
    }

    async fn purge_agent(&self, agent_id: &str) -> Result<()> {
        self.0.purge_agent(agent_id).await
    }

    async fn get_agent_core(&self, agent_id: &str) -> Result<Option<String>> {
        self.0.get_agent_core(agent_id).await
    }

    async fn set_agent_core(
        &self,
        agent_id: &str,
        core: &str,
        origin: &RevisionOrigin,
    ) -> Result<()> {
        self.0.set_agent_core(agent_id, core, origin).await
    }

    async fn list_core_revisions(
        &self,
        agent_id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<PaginatedCoreRevisions> {
        self.0.list_core_revisions(agent_id, offset, limit).await
    }

    async fn get_core_revision(&self, agent_id: &str, seq: i64) -> Result<Option<CoreRevision>> {
        self.0.get_core_revision(agent_id, seq).await
    }

    async fn diff_core_revisions(
        &self,
        agent_id: &str,
        from: Option<i64>,
        to: i64,
    ) -> Result<RevisionDiff> {
        self.0.diff_core_revisions(agent_id, from, to).await
    }

    async fn rollback_core(
        &self,
        agent_id: &str,
        seq: i64,
        origin: &RevisionOrigin,
    ) -> Result<RollbackResponse> {
        self.0.rollback_core(agent_id, seq, origin).await
    }
}

#[async_trait::async_trait]
impl ProviderStorage for VizierStorage {
    async fn list_providers(&self) -> Result<Vec<ProviderEntry>> {
        self.0.list_providers().await
    }

    async fn get_provider(&self, id: &ProviderId) -> Result<Option<ProviderEntry>> {
        self.0.get_provider(id).await
    }

    async fn upsert_provider(&self, entry: &ProviderEntry) -> Result<()> {
        self.0.upsert_provider(entry).await
    }

    async fn delete_provider(&self, id: &ProviderId) -> Result<()> {
        self.0.delete_provider(id).await
    }
}

#[async_trait::async_trait]
impl CatalogueCacheStorage for VizierStorage {
    async fn get_snapshot(&self) -> Result<Option<CatalogueSnapshotRow>> {
        self.0.get_snapshot().await
    }

    async fn put_snapshot(&self, row: &CatalogueSnapshotRow) -> Result<()> {
        self.0.put_snapshot(row).await
    }

    async fn touch_checked(&self, at: Timestamp) -> Result<()> {
        self.0.touch_checked(at).await
    }

    async fn record_failure(&self, error: &str, at: Timestamp) -> Result<()> {
        self.0.record_failure(error, at).await
    }

    async fn get_logo(&self, id: &str) -> Result<Option<CachedLogo>> {
        self.0.get_logo(id).await
    }

    async fn put_logo(&self, id: &str, svg: Option<&[u8]>) -> Result<()> {
        self.0.put_logo(id, svg).await
    }
}

#[async_trait::async_trait]
impl MediaCatalogueStorage for VizierStorage {
    async fn get_media_snapshot(
        &self,
        capability: &str,
    ) -> Result<Option<MediaCatalogueSnapshotRow>> {
        self.0.get_media_snapshot(capability).await
    }

    async fn put_media_snapshot(&self, row: &MediaCatalogueSnapshotRow) -> Result<()> {
        self.0.put_media_snapshot(row).await
    }

    async fn record_media_failure(
        &self,
        capability: &str,
        error: &str,
        at: Timestamp,
    ) -> Result<()> {
        self.0.record_media_failure(capability, error, at).await
    }
}

#[async_trait::async_trait]
impl CatalogueSourceStorage for VizierStorage {
    async fn get_source_snapshot(&self, source: &str) -> Result<Option<CatalogueSourceRow>> {
        self.0.get_source_snapshot(source).await
    }

    async fn put_source_snapshot(&self, row: &CatalogueSourceRow) -> Result<()> {
        self.0.put_source_snapshot(row).await
    }

    async fn record_source_failure(&self, source: &str, error: &str, at: Timestamp) -> Result<()> {
        self.0.record_source_failure(source, error, at).await
    }
}

#[async_trait::async_trait]
impl CustomProviderStorage for VizierStorage {
    async fn list_custom_providers(&self) -> Result<Vec<CustomProvider>> {
        self.0.list_custom_providers().await
    }

    async fn get_custom_provider(&self, id: &ProviderId) -> Result<Option<CustomProvider>> {
        self.0.get_custom_provider(id).await
    }

    async fn upsert_custom_provider(&self, provider: &CustomProvider) -> Result<()> {
        self.0.upsert_custom_provider(provider).await
    }

    async fn delete_custom_provider(&self, id: &ProviderId) -> Result<()> {
        self.0.delete_custom_provider(id).await
    }
}

#[async_trait::async_trait]
impl CollectionStorage for VizierStorage {
    async fn list_collections(&self) -> Result<Vec<crate::schema::Collection>> {
        self.0.list_collections().await
    }

    async fn get_collection(
        &self,
        id: &ProviderId,
    ) -> Result<Option<crate::schema::Collection>> {
        self.0.get_collection(id).await
    }

    async fn upsert_collection(&self, collection: &crate::schema::Collection) -> Result<()> {
        self.0.upsert_collection(collection).await
    }

    async fn delete_collection(&self, id: &ProviderId) -> Result<()> {
        self.0.delete_collection(id).await
    }
}

#[async_trait::async_trait]
impl GlobalConfigStorage for VizierStorage {
    async fn list_global_configs(&self) -> Result<Vec<GlobalConfigEntry>> {
        self.0.list_global_configs().await
    }

    async fn get_global_config(&self, key: &str) -> Result<Option<GlobalConfigEntry>> {
        self.0.get_global_config(key).await
    }

    async fn upsert_global_config(&self, entry: &GlobalConfigEntry) -> Result<()> {
        self.0.upsert_global_config(entry).await
    }

    async fn delete_global_config(&self, key: &str) -> Result<()> {
        self.0.delete_global_config(key).await
    }
}

#[async_trait::async_trait]
impl SessionFileStorage for VizierStorage {
    async fn save_session_file(
        &self,
        session: &VizierSession,
        filename: &str,
        mime_type: &str,
        size: u64,
        file_id: &str,
    ) -> Result<SessionFileRecord> {
        self.0
            .save_session_file(session, filename, mime_type, size, file_id)
            .await
    }

    async fn add_session_file(
        &self,
        session: &VizierSession,
        filename: &str,
        mime_type: &str,
        size: u64,
        file_id: &str,
    ) -> Result<SessionFileRecord> {
        self.0
            .add_session_file(session, filename, mime_type, size, file_id)
            .await
    }

    async fn import_session_files(&self, session: &VizierSession, records: Vec<SessionFileRecord>) -> Result<()> {
        self.0.import_session_files(session, records).await
    }

    async fn list_session_files(&self, session: &VizierSession) -> Result<Vec<SessionFileRecord>> {
        self.0.list_session_files(session).await
    }

    async fn label_session_file(
        &self,
        session: &VizierSession,
        filename: &str,
        sender: Option<&str>,
        history_uid: Option<&str>,
    ) -> Result<()> {
        self.0
            .label_session_file(session, filename, sender, history_uid)
            .await
    }

    fn subscribe_session_files(
        &self,
    ) -> Option<tokio::sync::broadcast::Receiver<(VizierSession, SessionFileRecord)>> {
        self.0.subscribe_session_files()
    }

    async fn get_session_file(
        &self,
        session: &VizierSession,
        filename: &str,
    ) -> Result<Option<SessionFileRecord>> {
        self.0.get_session_file(session, filename).await
    }

    async fn delete_session_file(&self, session: &VizierSession, filename: &str) -> Result<()> {
        self.0.delete_session_file(session, filename).await
    }

    async fn delete_session_files(&self, session: &VizierSession) -> Result<usize> {
        self.0.delete_session_files(session).await
    }

    async fn list_agent_files(&self, agent_id: &str) -> Result<Vec<SessionFileRecord>> {
        self.0.list_agent_files(agent_id).await
    }

    async fn session_file_reference_count(&self, file_id: &str) -> Result<usize> {
        self.0.session_file_reference_count(file_id).await
    }
}

#[async_trait::async_trait]
impl agent_change::AgentChangeStorage for VizierStorage {
    async fn record_agent_change(&self, change: &crate::schema::agent_change::AgentChange) -> Result<()> {
        self.0.record_agent_change(change).await
    }

    async fn list_agent_changes(
        &self,
        viewer: &str,
        all: bool,
        agent_id: Option<&str>,
        before: Option<(crate::time::Timestamp, String)>,
        limit: usize,
    ) -> Result<Vec<crate::schema::agent_change::AgentChange>> {
        self.0.list_agent_changes(viewer, all, agent_id, before, limit).await
    }
}

#[async_trait::async_trait]
impl rail::RailStorage for VizierStorage {
    async fn get_rail(&self, user_id: &str) -> Result<Option<rail::StoredRail>> {
        self.0.get_rail(user_id).await
    }

    async fn update_rail(
        &self,
        user_id: &str,
        agents: Vec<rail::RailEntry>,
    ) -> Result<rail::StoredRail> {
        self.0.update_rail(user_id, agents).await
    }
}

#[async_trait::async_trait]
impl conversation_pin::ConversationPinStorage for VizierStorage {
    async fn pinned_conversations(&self, user_id: &str, agent_id: &str) -> Result<Vec<String>> {
        self.0.pinned_conversations(user_id, agent_id).await
    }

    async fn set_conversation_pin(&self, user_id: &str, agent_id: &str, conversation: &str, pinned: bool) -> Result<()> {
        self.0.set_conversation_pin(user_id, agent_id, conversation, pinned).await
    }
}

#[async_trait::async_trait]
impl platform_link::PlatformLinkStorage for VizierStorage {
    async fn issue_connect_code(
        &self,
        person: &crate::platform_links::PlatformPerson,
        code_hash: &str,
        now_ms: i64,
        expires_ms: i64,
    ) -> Result<()> {
        self.0
            .issue_connect_code(person, code_hash, now_ms, expires_ms)
            .await
    }

    async fn peek_connect_code(
        &self,
        code_hash: &str,
        now_ms: i64,
    ) -> Result<Option<crate::platform_links::PlatformPerson>> {
        self.0.peek_connect_code(code_hash, now_ms).await
    }

    async fn redeem_connect_code(
        &self,
        code_hash: &str,
        user_id: &str,
        now_ms: i64,
    ) -> Result<platform_link::RedeemOutcome> {
        self.0.redeem_connect_code(code_hash, user_id, now_ms).await
    }

    async fn find_link(
        &self,
        platform: crate::schema::ChannelPlatform,
        platform_user_id: &str,
    ) -> Result<Option<platform_link::PlatformLink>> {
        self.0.find_link(platform, platform_user_id).await
    }

    async fn list_links(&self, user_id: &str) -> Result<Vec<platform_link::PlatformLink>> {
        self.0.list_links(user_id).await
    }

    async fn unlink_platform(
        &self,
        user_id: &str,
        platform: crate::schema::ChannelPlatform,
    ) -> Result<bool> {
        self.0.unlink_platform(user_id, platform).await
    }

    async fn touch_link_names(&self, person: &crate::platform_links::PlatformPerson) -> Result<()> {
        self.0.touch_link_names(person).await
    }

    async fn list_link_events(
        &self,
        user_id: &str,
        limit: u32,
    ) -> Result<Vec<platform_link::PlatformLinkEvent>> {
        self.0.list_link_events(user_id, limit).await
    }

    async fn purge_expired_connect_codes(&self, now_ms: i64) -> Result<u64> {
        self.0.purge_expired_connect_codes(now_ms).await
    }
}
