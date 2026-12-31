//! An agent exported from one install and imported into another arrives whole, and an import
//! that fails part way leaves nothing behind.

use std::collections::BTreeMap;
use std::time::Duration;

use vizier_core::{
    agents_client::{AgentTurn, AgentsClient},
    schema::{
        AgentHealthStatus, AgentSummary, IntegrationStatus, VizierRequest, VizierSession,
        trigger::{CheckOutcome, MonitorCheck},
    },
    agent_file::{ExportChoice, ImportChoices, Part, SecretChoice},
    auth::{AuthMethod, Principal},
    config::{VizierConfig, provider::ProviderId},
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{
        AgentConfig, AgentToolsConfig, Collection, CollectionKind, CollectionModel, RealModel, Requester,
        Task, TaskSchedule, provider::{ProviderCredentials, ProviderEntry},
        revision::{RevisionActor, RevisionOrigin, RevisionTrigger},
    },
    service::{ServiceError, agent_file},
    storage::{
        agent::AgentStorage,
        artifact::ArtifactStorage,
        collection::CollectionStorage,
        custom_tool::{CustomToolActor, CustomToolDefinition, CustomToolStorage, NewVersion, VersionTrigger},
        memory::MemoryStorage,
        provider::ProviderStorage,
        secret::SecretStorage,
        task::TaskStorage,
        user::{Role, UserStorage},
    },
};

const OWNER: &str = "owner-7f3k";

fn agent_config() -> AgentConfig {
    AgentConfig {
        name: "Pele".into(),
        owner_id: Some(OWNER.into()),
        shared_to: vec![],
        system_prompt: Some("You are Pele.".into()),
        description: None,
        provider: ProviderId::DUMMYPLUG,
        model: "dummyplug".into(),
        thinking_depth: 1,
        checkpoint_threshold: 0.8,
        tools: AgentToolsConfig { timeout: Duration::from_secs(1800).into(), ..Default::default() },
        silent_read_initiative_chance: 0.0,
        max_tokens: None,
        context_window: None,
        include_documents: None,
        prompt_timeout: Duration::from_secs(3600).into(),
        documents: vec![],
        heartbeat_interval: Duration::from_secs(1800).into(),
        core: None,
        reflection_enabled: None,
        dream_enabled: false,
        dream_schedule: None,
        effort: None,
        activities: Default::default(),
        avatar_url: None,
        profile: None,
        embedding: None,
        indexer: None,
        chunking: Default::default(),
        limits: Default::default(),
        auto_context: Default::default(),
        completion_retry: Default::default(),
    }
}

fn person(user_id: &str, permissions: &[&str]) -> Principal {
    let permissions: Vec<String> = permissions.iter().map(|p| p.to_string()).collect();
    Principal {
        user_id: user_id.into(),
        username: user_id.into(),
        role: Role { role_id: "r".into(), name: "r".into(), permissions: permissions.clone(), is_system: false, created_at: vizier_core::time::now(), models: None },
        permissions,
        method: AuthMethod::Jwt,
    }
}

fn importer() -> Principal {
    use vizier_core::access::perm;
    person("importer-q1", &[perm::CREATE, perm::FUNCTIONS, perm::SECRETS, perm::INTEGRATIONS])
}

async fn install() -> (VizierRuntime, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions { config: VizierConfig::with_workspace(dir.path().to_path_buf()), ..Default::default() })
        .await
        .unwrap();
    // The model is never asked: the address only has to make dummyplug count as connected.
    runtime
        .deps()
        .storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials { base_url: Some("http://127.0.0.1:9/v1".into()), ..Default::default() },
        })
        .await
        .unwrap();
    (runtime, dir)
}

const LISBON: &str = "---\nslug: places/lisbon\ntitle: Lisbon\ncreated_at: 2026-12-01T10:00:00+00:00\nupdated_at: 2026-12-01T10:00:00+00:00\nagent_id: pele\nbundle: notes\n---\nTrams and tiles. See [[artifact:map.txt]].\n";
const SOUL: &str = "---\nslug: soul\ntitle: Soul\ncreated_at: 2026-12-01T10:00:00+00:00\nupdated_at: 2026-12-01T10:00:00+00:00\nagent_id: pele\nbundle: core\n---\nI am Pele, a careful traveller.\n";

/// Pele on the first install: two memories, an artifact, a function reading a secret, and a
/// weekly schedule that is on.
async fn pele(runtime: &VizierRuntime) {
    let deps = runtime.deps();
    deps.storage.create_agent("pele", &agent_config()).await.unwrap();
    let origin = RevisionOrigin { actor: RevisionActor::System, trigger: RevisionTrigger::Api, dream_cycle: None, reflection: None };
    deps.storage
        .import_agent_documents(
            "pele",
            vec![
                ("notes".into(), "places/lisbon".into(), LISBON.as_bytes().to_vec()),
                ("core".into(), "soul".into(), SOUL.as_bytes().to_vec()),
            ],
            &origin,
        )
        .await
        .unwrap();
    let now = vizier_core::time::now();
    deps.artifacts
        .import("pele", Requester::User(OWNER.into()), "map.txt", "text/plain", b"north is up", None, now, now)
        .await
        .unwrap();
    deps.storage
        .save_custom_tool_version(
            "pele",
            None,
            None,
            NewVersion {
                definition: CustomToolDefinition {
                    name: "weather".into(),
                    category: "travel".into(),
                    description: "The weather in a city".into(),
                    input_schema: serde_json::json!({ "type": "object" }),
                    output_description: None,
                    script: "secret('OPENWEATHER_KEY')".into(),
                    calls: vec![],
                    sample_input: None,
                },
                trigger: VersionTrigger::Create,
                restored_from: None,
                reason: None,
            },
            &CustomToolActor::Person { user_id: OWNER.into(), name: OWNER.into() },
            Some("Travel"),
        )
        .await
        .unwrap();
    deps.storage.set_agent_secret("pele", "OPENWEATHER_KEY", "k-123456789", &Requester::User(OWNER.into())).await.unwrap();
    deps.storage
        .save_task(Task {
            slug: "weekly-digest".into(),
            requester: Requester::User(OWNER.into()),
            agent_id: "pele".into(),
            title: "Weekly digest".into(),
            instruction: "Sum up the week".into(),
            is_active: true,
            schedule: TaskSchedule::CronTask("0 9 * * 1".into()),
            last_executed_at: None,
            timestamp: now,
        })
        .await
        .unwrap();
}

async fn exported(runtime: &VizierRuntime) -> tempfile::NamedTempFile {
    let choice = ExportChoice { parts: vec![Part::Memories, Part::Journal, Part::Artifacts], schedules: true.into(), ..Default::default() };
    agent_file::export(&runtime.services(), &person(OWNER, &[]), "pele", &choice).await.unwrap().file
}

fn choices(plan: &vizier_core::agent_file::ImportPlan) -> ImportChoices {
    ImportChoices {
        agent: plan.agent.clone(),
        parts: plan.parts.keys().copied().collect(),
        schedules: plan.schedules.iter().map(|s| (s.slug.clone(), s.active)).collect(),
        triggers: BTreeMap::new(),
        integrations: BTreeMap::new(),
        secrets: BTreeMap::from([("OPENWEATHER_KEY".to_string(), SecretChoice::Set { value: "k-987654321".into() })]),
    }
}

#[tokio::test]
async fn an_agent_moves_between_installs_whole() {
    let (from, _a) = install().await;
    pele(&from).await;
    let file = exported(&from).await;

    let (to, _b) = install().await;
    let s = to.services();
    let who = importer();
    let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
    assert_eq!(plan.agent.agent_id, "pele");
    assert_eq!(plan.secrets.len(), 1);
    assert_eq!(plan.schedules.len(), 1);
    assert!(plan.left_out.is_empty(), "{:?}", plan.left_out);

    let saved = agent_file::import(&s, &who, file.path(), choices(&plan)).await.unwrap();
    assert_eq!(saved.summary.agent_id, "pele");

    let storage = &to.deps().storage;
    let config = storage.get_agent("pele").await.unwrap().unwrap();
    assert_eq!(config.owner_id.as_deref(), Some("importer-q1"));
    let lisbon = storage.get_memory_detail("pele".into(), Some("notes".into()), "places/lisbon".into()).await.unwrap().expect("the memory came along");
    assert!(lisbon.content.contains("[[artifact:map.txt]]"), "{}", lisbon.content);
    let soul = storage.get_memory_detail("pele".into(), Some("core".into()), "soul".into()).await.unwrap().expect("the identity came along");
    assert!(soul.content.contains("careful traveller"), "the exported identity, not a fresh one: {}", soul.content);
    let history = storage.list_memory_revisions("pele".into(), Some("notes".into()), "places/lisbon".into(), 0, 10).await.unwrap();
    assert_eq!(history.revisions.len(), 1);
    assert_eq!(history.revisions[0].trigger, RevisionTrigger::Import);

    let artifact = storage.get_artifact_by_name("pele", "map.txt").await.unwrap().expect("the artifact came along");
    assert_eq!(to.deps().artifacts.read_content("pele", &artifact.id).await.unwrap(), b"north is up");
    assert_eq!(storage.list_custom_tools("pele", true).await.unwrap().len(), 1);
    assert_eq!(storage.list_agent_secrets("pele").await.unwrap().len(), 1);
    let tasks = storage.get_task_list(Some("pele".into()), None).await.unwrap();
    assert!(tasks.iter().any(|t| t.slug == "weekly-digest" && t.is_active), "the schedule is on, as it was");
}

#[tokio::test]
async fn an_uploaded_picture_comes_along_as_an_upload_of_the_importers() {
    const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\na volcano at dusk";
    let (first, _a) = install().await;
    let record = first.deps().file_manager.upload("avatar.png", PICTURE.to_vec()).await.unwrap();
    first.deps().storage.create_agent("pele", &AgentConfig { avatar_url: Some(record.url.clone()), ..agent_config() }).await.unwrap();
    // Nothing else picked: the readable file carries it too.
    let owner = person(OWNER, &[]);
    let file = agent_file::export(&first.services(), &owner, "pele", &ExportChoice::default()).await.unwrap();
    assert!(file.file_name.ends_with(".Vizierfile"));

    let (second, _b) = install().await;
    let who = importer();
    let plan = agent_file::inspect(&second.services(), &who, file.file.path()).await.unwrap();
    assert!(plan.agent.avatar_url.as_deref().unwrap().starts_with("data:image/png;base64,"));
    let choices = ImportChoices { secrets: BTreeMap::new(), ..choices(&plan) };
    agent_file::import(&second.services(), &who, file.file.path(), choices).await.unwrap();

    let url = second.deps().storage.get_agent("pele").await.unwrap().unwrap().avatar_url.unwrap();
    assert_ne!(url, record.url);
    let id = url.rsplit('/').next().unwrap();
    assert_eq!(second.deps().file_manager.get(id).await.unwrap(), ("avatar.png".to_string(), PICTURE.to_vec()));
    assert!(vizier_core::service::files::may_read(&second.services(), &who, id).await.unwrap());
}

#[tokio::test]
async fn a_failed_import_leaves_nothing_behind() {
    let (from, _a) = install().await;
    pele(&from).await;
    let file = exported(&from).await;

    let (to, _b) = install().await;
    let s = to.services();
    let who = importer();
    let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
    let choices = choices(&plan);

    // Refused before anything is written: a secret without a value.
    let mut unmet = choices.clone();
    unmet.secrets.clear();
    match agent_file::import(&s, &who, file.path(), unmet).await {
        Err(ServiceError::Unprocessable { code, data, .. }) => {
            assert_eq!(code, "requirement_unmet");
            assert_eq!(data["field"], "requirements.OPENWEATHER_KEY");
        }
        other => panic!("expected requirement_unmet, got {other:?}"),
    }
    assert_nothing_of(&to, "pele").await;

    // Fails while staging, after the memories are in: an unpacked folder, which may come
    // without its manifest, whose journal has a line that isn't an entry.
    let folder = tempfile::tempdir().unwrap();
    let unpacked = folder.path().join("pele");
    let choice = ExportChoice { parts: vec![Part::Memories, Part::Journal, Part::Artifacts], schedules: true.into(), ..Default::default() };
    agent_file::export_unpacked(&from.services(), &person(OWNER, &[]), "pele", &choice, &unpacked).await.unwrap();
    std::fs::remove_file(unpacked.join("manifest.json")).unwrap();
    std::fs::create_dir_all(unpacked.join("journal")).unwrap();
    std::fs::write(unpacked.join("journal/entries.jsonl"), "{\"not\": \"an entry\"}\n").unwrap();
    let mut staged = choices.clone();
    staged.parts = vec![Part::Memories, Part::Journal, Part::Artifacts];
    match agent_file::import(&s, &who, &unpacked, staged).await {
        Err(ServiceError::Invalid { code, .. }) => assert_eq!(code.as_deref(), Some("import_failed")),
        other => panic!("expected import_failed, got {other:?}"),
    }
    assert_nothing_of(&to, "pele").await;

    // The ID is free again, and the import goes through.
    agent_file::import(&s, &who, file.path(), choices).await.unwrap();
}

async fn assert_nothing_of(runtime: &VizierRuntime, agent_id: &str) {
    let storage = &runtime.deps().storage;
    assert!(storage.get_agent(agent_id).await.unwrap().is_none(), "no agent");
    assert!(storage.get_all_agent_memory(agent_id.into(), None).await.unwrap().is_empty(), "no memories");
    assert!(storage.list_custom_tools(agent_id, true).await.unwrap().is_empty(), "no functions");
    assert!(storage.list_agent_secrets(agent_id).await.unwrap().is_empty(), "no secrets");
    assert!(storage.get_task_list(Some(agent_id.into()), None).await.unwrap().is_empty(), "no schedules");
    let artifacts = vizier_core::agent_file::export::all_artifacts(runtime.deps(), agent_id).await.unwrap();
    assert!(artifacts.is_empty(), "no artifacts");
}


/// Where the fake agents client breaks the import.
#[derive(Clone, Copy, PartialEq)]
enum BreakAt {
    /// The agent is refused when built, after every row is staged.
    Create,
    /// The agent is created, then turning its schedules on fails.
    Activate,
}

/// The real agents client, with one step made to fail.
struct Breaks {
    inner: std::sync::Arc<dyn AgentsClient>,
    storage: std::sync::Arc<vizier_core::storage::VizierStorage>,
    at: BreakAt,
}

#[async_trait::async_trait]
impl AgentsClient for Breaks {
    async fn request(&self, a: &str, s: &VizierSession, r: VizierRequest) -> vizier_core::Result<AgentTurn> {
        self.inner.request(a, s, r).await
    }
    async fn abort(&self, a: &str, s: &VizierSession) -> vizier_core::Result<()> {
        self.inner.abort(a, s).await
    }
    async fn transcribe(&self, a: &str, s: &VizierSession, r: &vizier_core::schema::VizierAttachment) -> vizier_core::Result<String> {
        self.inner.transcribe(a, s, r).await
    }
    async fn speak(&self, a: &str, s: &VizierSession, t: &str) -> vizier_core::Result<Vec<u8>> {
        self.inner.speak(a, s, t).await
    }
    async fn create(&self, agent_id: &str, config: AgentConfig) -> vizier_core::Result<AgentSummary> {
        if self.at == BreakAt::Create {
            return vizier_core::error::throw_vizier_error("create", std::io::Error::other("the provider refused the key"));
        }
        let summary = self.inner.create(agent_id, config).await?;
        // Takes away a staged schedule, so turning it on fails.
        self.storage.delete_task(agent_id.into(), "weekly-digest".into()).await.unwrap();
        Ok(summary)
    }
    async fn update(&self, a: &str, c: AgentConfig) -> vizier_core::Result<AgentSummary> {
        self.inner.update(a, c).await
    }
    async fn delete(&self, a: &str, w: bool) -> vizier_core::Result<AgentSummary> {
        self.inner.delete(a, w).await
    }
    async fn restart(&self, a: &str) -> vizier_core::Result<AgentSummary> {
        self.inner.restart(a).await
    }
    async fn health(&self, a: &str) -> vizier_core::Result<AgentHealthStatus> {
        self.inner.health(a).await
    }
    async fn integration_status(&self, a: &str) -> vizier_core::Result<std::collections::HashMap<String, IntegrationStatus>> {
        self.inner.integration_status(a).await
    }
    async fn refresh_integrations(&self, a: &str) -> vizier_core::Result<()> {
        self.inner.refresh_integrations(a).await
    }
    async fn run_check(&self, a: &str, c: MonitorCheck) -> CheckOutcome {
        self.inner.run_check(a, c).await
    }
}

/// Every place an agent's files could be left: no folder named after it under the workspace.
fn no_folder_named(root: &std::path::Path, agent_id: &str) {
    for entry in walk(root) {
        assert!(entry.file_name().and_then(|n| n.to_str()) != Some(agent_id) || !entry.is_dir(), "left behind: {}", entry.display());
    }
}

fn walk(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk(&path));
        }
        out.push(path);
    }
    out
}

#[tokio::test]
async fn an_import_that_fails_at_create_or_activation_leaves_nothing_behind() {
    let (from, _a) = install().await;
    pele(&from).await;
    let file = exported(&from).await;

    for at in [BreakAt::Create, BreakAt::Activate] {
        let (to, dir) = install().await;
        let mut deps = to.deps().clone();
        deps.agents = std::sync::Arc::new(Breaks { inner: deps.agents.clone(), storage: deps.storage.clone(), at });
        let s = vizier_core::service::Services::new(deps);
        let who = importer();
        let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
        match agent_file::import(&s, &who, file.path(), choices(&plan)).await {
            Err(ServiceError::Invalid { code, .. }) => assert_eq!(code.as_deref(), Some("import_failed")),
            other => panic!("expected import_failed, got {other:?}"),
        }
        assert_nothing_of(&to, "pele").await;
        assert!(to.deps().agents.health("pele").await.is_err(), "no agent is running");
        no_folder_named(dir.path(), "pele");
    }
}

#[tokio::test]
async fn a_role_that_cant_give_everything_imports_what_it_can() {
    use vizier_core::{schema::trigger::Trigger, storage::trigger::TriggerStorage};
    let (from, _a) = install().await;
    pele(&from).await;
    from.deps()
        .storage
        .create_trigger(&Trigger {
            id: "trg-1".into(),
            agent_id: "pele".into(),
            slug: "new-booking".into(),
            kind: "webhook".into(),
            title: "New booking".into(),
            instruction: "File it".into(),
            settings: serde_json::json!({ "token": "t", "signing_secret": "s" }),
            requester: Requester::User(OWNER.into()),
            delivers_to: Some(OWNER.into()),
            is_active: true,
            awaiting_approval: false,
            needs_attention: None,
            secret_held: true,
            overlap: Default::default(),
            hourly_limit: None,
            cooldown_secs: 0,
            triage: None,
            summary_hours: None,
            last_summary_at: None,
            created_at: vizier_core::time::now(),
            last_fired_at: None,
        })
        .await
        .unwrap();
    let choice = ExportChoice { parts: vec![Part::Memories], schedules: true.into(), triggers: true.into(), ..Default::default() };
    let file = agent_file::export(&from.services(), &person(OWNER, &[]), "pele", &choice).await.unwrap().file;

    let (to, _b) = install().await;
    let s = to.services();
    // A Chat preset role: it may create agents, nothing more.
    let who = person("chatter", &[vizier_core::access::perm::CREATE]);
    let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
    let left: Vec<(&str, &str)> = plan.left_out.iter().map(|l| (l.what.as_str(), l.name.as_str())).collect();
    assert!(left.contains(&("function", "weather")), "{left:?}");
    assert!(left.contains(&("trigger", "new-booking")), "{left:?}");
    assert!(plan.secrets.is_empty(), "a secret only the function reads isn't asked for");
    assert!(plan.triggers.is_empty());

    // A hand-made request that keeps the trigger is refused, naming it.
    let mut kept = choices(&plan);
    kept.secrets.clear();
    kept.triggers.insert("new-booking".into(), true);
    match agent_file::import(&s, &who, file.path(), kept).await {
        Err(ServiceError::Unprocessable { code, data, .. }) => {
            assert_eq!(code, "not_allowed");
            assert_eq!(data["field"], "triggers.new-booking");
        }
        other => panic!("expected not_allowed, got {other:?}"),
    }

    // What it may give comes along; the rest doesn't.
    let mut given = choices(&plan);
    given.secrets.clear();
    agent_file::import(&s, &who, file.path(), given).await.unwrap();
    let storage = &to.deps().storage;
    assert!(storage.list_custom_tools("pele", true).await.unwrap().is_empty(), "no function");
    assert!(storage.list_agent_secrets("pele").await.unwrap().is_empty(), "no secret");
    assert!(storage.list_triggers(Some("pele")).await.unwrap().is_empty(), "no trigger");
}

#[tokio::test]
async fn conversations_come_along_as_the_importers_chats() {
    use vizier_core::schema::{SessionHistoryContent, VizierChannelId, VizierRequestContent, VizierResponseContent, VizierSessionDetail};
    use vizier_core::storage::{history::HistoryStorage, session::SessionStorage};
    let (from, _a) = install().await;
    pele(&from).await;
    let storage = &from.deps().storage;
    let channel = VizierChannelId::HTTP("ana".into(), "vizier-webui".into());
    let topic = Some("k3x9".to_string());
    storage
        .save_session_detail(VizierSessionDetail { agent_id: "pele".into(), channel: channel.clone(), topic: topic.clone(), title: "Lisbon trip".into(), is_thinking: false })
        .await
        .unwrap();
    let at = chrono::DateTime::parse_from_rfc3339("2026-12-01T10:00:00+00:00").unwrap().with_timezone(&chrono::Local);
    storage
        .import_session_history(
            VizierSession("pele".into(), channel, topic),
            vec![
                (at, SessionHistoryContent::Request(VizierRequest { user: "Ana".into(), content: VizierRequestContent::Chat("Where should I eat?".into()), ..Default::default() })),
                (at + chrono::Duration::seconds(5), SessionHistoryContent::AssistantMessage("Try Alfama.".into())),
            ],
        )
        .await
        .unwrap();

    let owner = person(OWNER, &[vizier_core::access::perm::SHARE_CONVERSATIONS]);
    let choice = ExportChoice { parts: vec![Part::History], ..Default::default() };
    let file = agent_file::export(&from.services(), &owner, "pele", &choice).await.unwrap().file;

    let (to, _b) = install().await;
    let s = to.services();
    let who = importer();
    let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
    assert_eq!(plan.parts.get(&Part::History).map(|p| p.count), Some(1), "{:?}", plan.parts);
    // With chat history left out, no conversation comes along.
    let mut without = choices(&plan);
    without.agent.agent_id = "pele-quiet".into();
    without.parts = vec![];
    agent_file::import(&s, &who, file.path(), without).await.unwrap();
    assert!(to.deps().storage.get_session_list("pele-quiet".into(), None).await.unwrap().is_empty());

    let mut chosen = choices(&plan);
    chosen.parts = vec![Part::History];
    agent_file::import(&s, &who, file.path(), chosen).await.unwrap();

    let sessions = to.deps().storage.get_session_list("pele".into(), None).await.unwrap();
    let chat = sessions.iter().find(|d| d.title == "Lisbon trip").expect("the conversation came along");
    assert_eq!(chat.channel.web_user(), Some(who.username.as_str()), "the importer's own chat");
    let entries = to
        .deps()
        .storage
        .list_session_history(VizierSession("pele".into(), chat.channel.clone(), chat.topic.clone()), None, None, None)
        .await
        .unwrap();
    assert_eq!(entries.len(), 2);
    match &entries[0].content {
        SessionHistoryContent::Request(r) => {
            assert_eq!(r.user, "Ana", "the author's name, as it was");
            assert_eq!(entries[0].timestamp, at, "the time it was written");
        }
        other => panic!("expected the question first, got {other:?}"),
    }
    assert!(matches!(&entries[1].content, SessionHistoryContent::Response(r) if matches!(&r.content, VizierResponseContent::Message { content, .. } if content == "Try Alfama.")));
}

#[tokio::test]
async fn the_files_of_a_conversation_come_along_with_it() {
    use vizier_core::schema::{
        SessionHistoryContent, VizierAttachment, VizierAttachmentContent, VizierChannelId, VizierRequestContent, VizierSessionDetail,
    };
    use vizier_core::storage::{history::HistoryStorage, session::SessionStorage, session_file::SessionFileStorage};
    let (from, _a) = install().await;
    pele(&from).await;
    let deps = from.deps();
    let channel = VizierChannelId::HTTP("ana".into(), "vizier-webui".into());
    let session = VizierSession("pele".into(), channel.clone(), Some("k3x9".into()));
    deps.storage
        .save_session_detail(VizierSessionDetail { agent_id: "pele".into(), channel, topic: Some("k3x9".into()), title: "Lisbon trip".into(), is_thinking: false })
        .await
        .unwrap();
    let ticket = deps.file_manager.upload("ticket.pdf", b"PDF".to_vec()).await.unwrap();
    // Packs well enough to look like a zip bomb if it were compressed.
    let blank = vec![0u8; 3 << 20];
    let map = deps.file_manager.upload("map.bmp", blank.clone()).await.unwrap();
    let voice = deps.file_manager.upload("voice.ogg", b"OGG".to_vec()).await.unwrap();
    let local = |name: &str, id: &str| VizierAttachment { filename: name.into(), content: VizierAttachmentContent::Local(format!("/api/v1/files/{id}")) };
    let at = chrono::DateTime::parse_from_rfc3339("2026-12-01T10:00:00+00:00").unwrap().with_timezone(&chrono::Local);
    let uids = deps
        .storage
        .import_session_history(
            session.clone(),
            vec![
                (at, SessionHistoryContent::Request(VizierRequest {
                    user: "Ana".into(),
                    content: VizierRequestContent::Chat("Here is my ticket".into()),
                    // The second one's bytes are gone, as after a cleanup.
                    attachments: vec![local("ticket.pdf", &ticket.id), local("old.pdf", "0000-gone")],
                    ..Default::default()
                })),
                (at + chrono::Duration::seconds(5), SessionHistoryContent::Request(VizierRequest {
                    user: "Ana".into(),
                    content: VizierRequestContent::AudioChat(local("voice.ogg", &voice.id), Some("Draw a map".into())),
                    ..Default::default()
                })),
            ],
        )
        .await
        .unwrap();
    deps.storage.add_session_file(&session, "ticket.pdf", "application/pdf", 3, &ticket.id).await.unwrap();
    deps.storage.label_session_file(&session, "ticket.pdf", Some("Ana"), Some(&uids[0])).await.unwrap();
    deps.storage.add_session_file(&session, "map.bmp", "image/bmp", blank.len() as u64, &map.id).await.unwrap();

    let owner = person(OWNER, &[vizier_core::access::perm::SHARE_CONVERSATIONS]);
    let summary = agent_file::summary(&from.services(), &owner, "pele").await.unwrap();
    assert_eq!(summary.parts[&Part::History].bytes, blank.len() as u64 + 3, "the page says how big they are");
    let choice = ExportChoice { parts: vec![Part::History], ..Default::default() };
    let file = agent_file::export(&from.services(), &owner, "pele", &choice).await.unwrap().file;

    let who = importer();
    let (to, dir) = install().await;
    let s = to.services();
    let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
    assert_eq!(plan.parts[&Part::History].count, 1, "files aren't conversations");
    agent_file::import(&s, &who, file.path(), choices(&plan)).await.unwrap();

    let storage = &to.deps().storage;
    let chat = storage.get_session_list("pele".into(), None).await.unwrap().into_iter().find(|d| d.title == "Lisbon trip").unwrap();
    let imported = VizierSession("pele".into(), chat.channel, chat.topic);
    let entries = storage.list_session_history(imported.clone(), None, None, None).await.unwrap();
    let request = |i: usize| match &entries[i].content {
        SessionHistoryContent::Request(r) => r.clone(),
        other => panic!("expected a request, got {other:?}"),
    };
    let sent = request(0).attachments;
    assert_eq!(sent.len(), 1, "the one whose bytes are gone stays behind");
    assert_eq!(to.deps().file_manager.resolve(&sent[0]).await.unwrap(), ("ticket.pdf".to_string(), b"PDF".to_vec()));
    let spoken = request(1);
    assert!(matches!(&spoken.content, VizierRequestContent::Chat(text) if text == "Draw a map"));
    assert_eq!(to.deps().file_manager.resolve(&spoken.attachments[0]).await.unwrap().1, b"OGG");

    let ticket = storage.get_session_file(&imported, "ticket.pdf").await.unwrap().unwrap();
    assert_eq!(ticket.sender.as_deref(), Some("Ana"));
    assert_eq!(ticket.history_uid.as_deref(), Some(entries[0].uid.as_str()), "tied to the message it came with");
    assert!(matches!(&sent[0].content, VizierAttachmentContent::Local(url) if url.ends_with(&ticket.file_id)), "one upload for both");
    let map = storage.get_session_file(&imported, "map.bmp").await.unwrap().unwrap();
    assert_eq!((map.sender.as_deref(), map.history_uid.as_deref()), (Some("pele"), None));
    assert_eq!(to.deps().file_manager.get(&map.file_id).await.unwrap().1, blank);
    drop(dir);

    // An import that fails takes the files away again.
    let (to, dir) = install().await;
    let mut deps = to.deps().clone();
    deps.agents = std::sync::Arc::new(Breaks { inner: deps.agents.clone(), storage: deps.storage.clone(), at: BreakAt::Create });
    let s = vizier_core::service::Services::new(deps);
    agent_file::import(&s, &who, file.path(), choices(&plan)).await.unwrap_err();
    let left: Vec<_> = walk(dir.path()).into_iter().filter(|p| p.is_file() && (p.ends_with("ticket.pdf") || p.ends_with("map.bmp") || p.ends_with("voice.ogg"))).collect();
    assert!(left.is_empty(), "left behind: {left:?}");
}

#[tokio::test]
async fn the_command_line_imports_after_a_dry_run() {
    use vizier_core::agent_file::{ImportOptions, ImportPreview};
    use vizier_core::schema::{AgentImportAnswer, AgentImportCommand, CommandResponse};
    use vizier_core::storage::user::UserStorage;
    let (from, _a) = install().await;
    pele(&from).await;
    let file = exported(&from).await;

    let (to, _b) = install().await;
    let s = to.services();
    let storage = &to.deps().storage;
    let role = storage
        .create_role("maker", [perm_create(), "agents:functions", "agents:secrets", "agents:integrations"].map(String::from).to_vec(), false)
        .await
        .unwrap();
    let ops = storage.create_user("ops", "", &role.role_id).await.unwrap();
    let command = |dry_run: bool, options: ImportOptions| AgentImportCommand {
        path: file.path().to_path_buf(),
        options,
        dry_run,
        as_user: Some("ops".into()),
    };

    // A dry run names what is missing and creates nothing.
    let CommandResponse::Ok(json) = agent_file::answer_import_command(&s, command(true, ImportOptions { schedules: true, triggers: true, ..Default::default() })).await else {
        panic!("the dry run was refused")
    };
    let preview: ImportPreview = serde_json::from_str(&json).unwrap();
    assert_eq!(preview.missing, vec!["OPENWEATHER_KEY".to_string()]);
    assert_eq!(preview.plan["agent"]["agent_id"], "pele");
    assert!(storage.get_agent("pele").await.unwrap().is_none());

    // For real, with the secret given and the schedule brought in off.
    let mut options = ImportOptions { schedules: true, triggers: true, id: Some("pele-cli".into()), ..Default::default() };
    options.secrets.insert("OPENWEATHER_KEY".into(), "k-1".into());
    options.off.push("weekly-digest".into());
    let CommandResponse::Ok(json) = agent_file::answer_import_command(&s, command(false, options)).await else { panic!("the import was refused") };
    let answer: AgentImportAnswer = serde_json::from_str(&json).unwrap();
    assert_eq!((answer.agent_id.as_str(), answer.name.as_str()), ("pele-cli", "Pele"));
    let tasks = storage.get_task_list(Some("pele-cli".into()), None).await.unwrap();
    assert!(tasks.iter().any(|t| t.slug == "weekly-digest" && !t.is_active), "brought in off");
    let owner = storage.get_agent("pele-cli").await.unwrap().unwrap().owner_id.unwrap();
    assert_eq!(owner, ops.user_id, "owned by the user it ran as");
}

fn perm_create() -> &'static str {
    vizier_core::access::perm::CREATE
}

#[tokio::test]
async fn an_integration_comes_with_the_key_the_importer_gives() {
    use vizier_core::agent_file::IntegrationChoice;
    use vizier_core::schema::Integration;
    use vizier_core::storage::integration::IntegrationStorage;
    let (from, _a) = install().await;
    pele(&from).await;
    let now = vizier_core::time::now();
    from.deps()
        .storage
        .save_integration(
            &Integration {
                id: "int-brave".into(),
                kind: "brave_search".into(),
                family: vizier_core::schema::IntegrationFamily::Addon,
                name: "brave".into(),
                settings: serde_json::json!({ "api_key": "BSA-old-key", "safesearch": false }),
                enabled: true,
                creator: Some(Requester::User(OWNER.into())),
                agents: vec![],
                created_at: now,
                updated_at: now,
                global: false,
                secret_values: Default::default(),
            },
            Some("pele"),
            &[],
        )
        .await
        .unwrap();
    let file = exported(&from).await;

    let (to, _b) = install().await;
    let s = to.services();
    let who = importer();
    let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
    let brave = plan.integrations.iter().find(|r| r.requirement.name == "brave").expect("the integration is a requirement");
    assert!(matches!(&brave.state, vizier_core::agent_file::RequirementState::NeedsKey { needs } if needs == &vec!["api_key".to_string()]), "{:?}", brave.state);

    // Without the key the import is refused, pointing at it, and nothing is created.
    let mut chosen = choices(&plan);
    chosen.integrations.insert("brave".into(), IntegrationChoice::Keep { keys: Default::default(), settings: None });
    match agent_file::import(&s, &who, file.path(), chosen.clone()).await {
        Err(ServiceError::Unprocessable { code, data, .. }) => {
            assert_eq!(code, "requirement_unmet");
            assert_eq!(data["field"], "requirements.brave.api_key");
        }
        other => panic!("expected requirement_unmet, got {other:?}"),
    }
    assert_nothing_of(&to, "pele").await;

    // With it, the integration is there with the file's settings and the new key.
    chosen.integrations.insert(
        "brave".into(),
        IntegrationChoice::Keep { keys: BTreeMap::from([("api_key".to_string(), "BSA-new-key".to_string())]), settings: None },
    );
    agent_file::import(&s, &who, file.path(), chosen).await.unwrap();
    let made = to.deps().storage.list_agent_integrations("pele").await.unwrap();
    let brave = made.iter().find(|i| i.name == "brave").expect("the integration was created");
    assert_eq!(brave.kind, "brave_search");
    assert_eq!(brave.settings["safesearch"], false, "the file's settings");
    assert_eq!(brave.settings["api_key"], "BSA-new-key", "the importer's key, never the old one");
    assert_eq!(to.deps().storage.get_agent_secret("pele", "OPENWEATHER_KEY").await.unwrap().as_deref(), Some("k-987654321"));
}

fn connection(kind: &str, name: &str, settings: serde_json::Value) -> vizier_core::schema::Integration {
    let now = vizier_core::time::now();
    vizier_core::schema::Integration {
        id: format!("int-{name}"),
        kind: kind.into(),
        family: match kind {
            "mcp" => vizier_core::schema::IntegrationFamily::Mcp,
            _ => vizier_core::schema::IntegrationFamily::Addon,
        },
        name: name.into(),
        settings,
        enabled: true,
        creator: None,
        agents: vec![],
        created_at: now,
        updated_at: now,
        global: false,
        secret_values: Default::default(),
    }
}

fn keep(keys: &[(&str, &str)], settings: Option<serde_json::Value>) -> vizier_core::agent_file::IntegrationChoice {
    vizier_core::agent_file::IntegrationChoice::Keep { keys: keys.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), settings }
}

fn refused_on(result: Result<impl std::fmt::Debug, ServiceError>) -> (String, String) {
    match result {
        Err(ServiceError::Unprocessable { code, data, .. }) => (code, data["field"].as_str().unwrap_or_default().to_string()),
        other => panic!("expected a refusal on a field, got {other:?}"),
    }
}

#[tokio::test]
async fn a_connection_named_only_is_set_up_by_the_importer() {
    use vizier_core::storage::integration::IntegrationStorage;
    let (from, _a) = install().await;
    pele(&from).await;
    let github = connection("mcp", "github", serde_json::json!({ "transport": "local", "command": "npx", "env": { "TOKEN": "k" } }));
    from.deps().storage.save_integration(&github, Some("pele"), &[]).await.unwrap();
    let file = agent_file::export(&from.services(), &person(OWNER, &[]), "pele", &ExportChoice::default()).await.unwrap().file;

    let (to, _b) = install().await;
    let s = to.services();
    let who = importer();
    let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
    let planned = &plan.integrations[0];
    assert_eq!(planned.requirement.settings, serde_json::json!({}));
    assert_eq!(planned.requirement.needs, vec!["command".to_string()]);

    let with = |choice| {
        let mut chosen = choices(&plan);
        chosen.integrations.insert("github".into(), choice);
        chosen
    };
    let unmet = |path: &str| ("requirement_unmet".to_string(), format!("requirements.github.{path}"));
    let import = |choice| agent_file::import(&s, &who, file.path(), with(choice));
    assert_eq!(refused_on(import(keep(&[], None)).await), unmet("command"));
    // What is asked for follows what has been chosen: an HTTP server has an address, no command.
    let http = serde_json::json!({ "transport": "http" });
    assert_eq!(refused_on(import(keep(&[], Some(http))).await), unmet("uri"));
    // A value the kind won't take is refused on its connection, before anything is written.
    let odd = serde_json::json!({ "transport": "pigeon", "command": "npx" });
    assert_eq!(refused_on(import(keep(&[], Some(odd))).await), ("invalid".to_string(), "requirements.github".to_string()));
    assert_nothing_of(&to, "pele").await;

    let remote = serde_json::json!({ "transport": "http", "uri": "https://mcp.example.com/" });
    import(keep(&[("headers.X-Key", "new")], Some(remote))).await.unwrap();
    let made = to.deps().storage.list_agent_integrations("pele").await.unwrap();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].settings["uri"], "https://mcp.example.com/");
    assert_eq!(made[0].settings["headers"]["X-Key"], "new");
}

#[tokio::test]
async fn an_unfinished_connection_is_asked_for_what_it_lacks() {
    use vizier_core::agent_file::RequirementState;
    use vizier_core::storage::integration::IntegrationStorage;
    let (from, _a) = install().await;
    pele(&from).await;
    let unfinished = connection("mcp", "unfinished", serde_json::json!({ "transport": "local" }));
    from.deps().storage.save_integration(&unfinished, Some("pele"), &[]).await.unwrap();
    let file = exported(&from).await;

    let (to, _b) = install().await;
    let plan = agent_file::inspect(&to.services(), &importer(), file.path()).await.unwrap();
    let state = &plan.integrations[0].state;
    assert!(matches!(state, RequirementState::NeedsKey { needs } if needs == &["command".to_string()]), "{state:?}");
}

/// `before-picks.*` were written by the last version whose Vizierfile carried settings.
#[tokio::test]
async fn files_from_before_picks_still_import() {
    use vizier_core::agent_file::RequirementState;
    use vizier_core::storage::integration::IntegrationStorage;
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/agent_file");
    for name in ["before-picks.Vizierfile", "before-picks.vz"] {
        let (to, _b) = install().await;
        let s = to.services();
        let who = importer();
        let plan = agent_file::inspect(&s, &who, &fixtures.join(name)).await.unwrap();
        let mut chosen = choices(&plan);
        for planned in &plan.integrations {
            let needs = match &planned.state {
                RequirementState::NeedsKey { needs } => needs.clone(),
                _ => vec![],
            };
            assert_eq!(needs, planned.requirement.needs, "{name}: only its keys are asked for");
            let keys: Vec<(&str, &str)> = needs.iter().map(|path| (path.as_str(), "123456:new-key")).collect();
            chosen.integrations.insert(planned.requirement.name.clone(), keep(&keys, None));
        }
        agent_file::import(&s, &who, &fixtures.join(name), chosen).await.unwrap();
        let made = to.deps().storage.list_agent_integrations("pele").await.unwrap();
        // Telegram is one of them, and only comes along where this build has it.
        assert_eq!(made.len(), if cfg!(feature = "channel-telegram") { 4 } else { 3 }, "{name}");
        let github = made.iter().find(|i| i.name == "github").unwrap();
        assert_eq!(github.settings["command"], "npx", "{name}: the settings in the file are used");
        assert_eq!(github.settings["env"]["GITHUB_TOKEN"], "123456:new-key");
    }
}

#[tokio::test]
async fn the_command_line_sets_any_field_of_a_connection() {
    use vizier_core::agent_file::{ImportOptions, ImportPreview};
    use vizier_core::schema::{AgentImportCommand, CommandResponse};
    use vizier_core::storage::{integration::IntegrationStorage, user::UserStorage};
    let (from, _a) = install().await;
    pele(&from).await;
    for made in [
        connection("mcp", "github", serde_json::json!({ "command": "npx" })),
        connection("brave_search", "brave", serde_json::json!({ "api_key": "k", "safesearch": true })),
    ] {
        from.deps().storage.save_integration(&made, Some("pele"), &[]).await.unwrap();
    }
    let file = agent_file::export(&from.services(), &person(OWNER, &[]), "pele", &ExportChoice::default()).await.unwrap().file;

    let (to, _b) = install().await;
    let s = to.services();
    let storage = &to.deps().storage;
    let role = storage
        .create_role("maker", [perm_create(), "agents:functions", "agents:secrets", "agents:integrations"].map(String::from).to_vec(), false)
        .await
        .unwrap();
    storage.create_user("ops", "", &role.role_id).await.unwrap();
    let run = |dry_run: bool, given: &[(&str, &str, &str)]| {
        let mut options = ImportOptions::default();
        options.secrets.insert("OPENWEATHER_KEY".into(), "k-1".into());
        for (name, path, value) in given {
            options.keys.entry(name.to_string()).or_default().insert(path.to_string(), value.to_string());
        }
        let command = AgentImportCommand { path: file.path().to_path_buf(), options, dry_run, as_user: Some("ops".into()) };
        agent_file::answer_import_command(&s, command)
    };

    let CommandResponse::Ok(json) = run(true, &[]).await else { panic!("the dry run was refused") };
    let mut missing = serde_json::from_str::<ImportPreview>(&json).unwrap().missing;
    missing.sort();
    assert_eq!(missing, ["brave.api_key", "github.command"]);

    for (name, path, value, why) in [
        ("github", "comand", "npx", "no setting 'comand'"),
        ("github", "args", "-y", "it is a list"),
        ("github", "env", "x", "name the one to set"),
        ("github", "command.x", "x", "no names in it"),
        ("github", "transport", "pigeon", "it is one of"),
        ("brave", "safesearch", "maybe", "true or false"),
    ] {
        match run(true, &[(name, path, value)]).await {
            CommandResponse::Error(e) => {
                assert!(e.contains(&format!("{name}.{path}")) && e.contains(why), "{e}");
            }
            _ => panic!("{name}.{path}={value} was taken"),
        }
    }

    let given = [
        ("github", "command", "npx"),
        ("github", "args", r#"["-y","server-github"]"#),
        ("github", "env.GITHUB_TOKEN", "t"),
        ("brave", "api_key", "123"),
        ("brave", "safesearch", "false"),
    ];
    assert!(matches!(run(false, &given).await, CommandResponse::Ok(_)));
    let made = storage.list_agent_integrations("pele").await.unwrap();
    let of = |name: &str| &made.iter().find(|i| i.name == name).unwrap().settings;
    assert_eq!(of("github")["args"], serde_json::json!(["-y", "server-github"]));
    assert_eq!(of("github")["env"]["GITHUB_TOKEN"], "t");
    assert_eq!(of("brave")["api_key"], "123", "text stays text");
    assert_eq!(of("brave")["safesearch"], false);
}

/// A file from before learning had a setting of its own names a dream model. It arrives as the
/// learning model, with a note when its provider isn't connected here, and doesn't stop the import.
#[tokio::test]
async fn an_old_dream_model_arrives_as_the_learning_model() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(
        file.path(),
        "format: 1\nvizier_version: 0.18.3\nagent:\n  agent_id: pele\n  name: Pele\n  provider: dummyplug\n  model: dummyplug\n  \
         dream_provider: not-connected\n  dream_model: small\nrequires:\n  model:\n    provider: dummyplug\n    model: dummyplug\n",
    )
    .unwrap();
    let (to, _dir) = install().await;
    let s = to.services();
    let plan = agent_file::inspect(&s, &importer(), file.path()).await.unwrap();
    let notes = serde_json::to_value(&plan.notes).unwrap();
    assert_eq!(
        notes,
        serde_json::json!([{ "kind": "activity_not_connected", "activity": "learning", "provider": "not-connected", "model": "small" }])
    );
    agent_file::import(&s, &importer(), file.path(), choices(&plan)).await.unwrap();
    let config = to.deps().storage.get_agent("pele").await.unwrap().unwrap();
    assert_eq!(config.activities.learning.model.as_deref(), Some("small"));

    // Exported again, it goes under the new name only.
    let owner = person("importer-q1", &[]);
    let again = agent_file::export(&s, &owner, "pele", &ExportChoice::default()).await.unwrap().file;
    let plan = agent_file::inspect(&s, &importer(), again.path()).await.unwrap();
    let agent = serde_json::to_value(&plan.agent).unwrap();
    assert_eq!(agent["activities"]["learning"]["model"], "small", "{agent}");
    assert!(agent["dream_model"].is_null(), "{agent}");
}

#[tokio::test]
async fn secret_refs_travel_and_their_secret_is_asked_for() {
    use vizier_core::agent_file::{IntegrationChoice, RequirementState};
    use vizier_core::storage::integration::IntegrationStorage;
    let (from, _a) = install().await;
    pele(&from).await;
    let settings = serde_json::json!({
        "transport": "http",
        "uri": "https://mcp.example.com/",
        "headers": { "Authorization": "Bearer ${secret:LINEAR_TOKEN}", "X-Mixed": "typed-by-hand ${secret:LINEAR_TOKEN}" }
    });
    let linear = connection("mcp", "linear", settings);
    from.deps().storage.save_integration(&linear, Some("pele"), &[]).await.unwrap();
    from.deps().storage.set_agent_secret("pele", "LINEAR_TOKEN", "lin-0123456789", &Requester::User(OWNER.into())).await.unwrap();
    let file = exported(&from).await;

    let (to, _b) = install().await;
    let s = to.services();
    let needs = |plan: &vizier_core::agent_file::ImportPlan| match &plan.integrations[0].state {
        RequirementState::NeedsKey { needs } => needs.clone(),
        _ => vec![],
    };

    // Someone who may manage secrets keeps the reference, and gives the secret's value.
    let who = importer();
    let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
    assert_eq!(plan.integrations[0].requirement.settings["headers"]["Authorization"], "Bearer ${secret:LINEAR_TOKEN}");
    assert_eq!(needs(&plan), ["headers.X-Mixed"], "what is typed beside a reference stays behind");
    let secret = plan.secrets.iter().find(|r| r.requirement.name == "LINEAR_TOKEN").expect("the secret is asked for");
    assert_eq!(secret.requirement.used_by, ["linear"]);

    let mut chosen = choices(&plan);
    chosen.integrations.insert("linear".into(), keep(&[("headers.X-Mixed", "new")], None));
    chosen.secrets.remove("LINEAR_TOKEN");
    let unmet = agent_file::import(&s, &who, file.path(), chosen.clone()).await;
    assert_eq!(refused_on(unmet), ("requirement_unmet".to_string(), "requirements.LINEAR_TOKEN".to_string()));
    // Only this connection reads it, so without the connection nobody is asked.
    let mut without = chosen.clone();
    without.agent.agent_id = "without".into();
    without.integrations.insert("linear".into(), IntegrationChoice::Removed);
    agent_file::import(&s, &who, file.path(), without).await.unwrap();

    chosen.secrets.insert("LINEAR_TOKEN".into(), SecretChoice::Set { value: "lin-new-456789".into() });
    agent_file::import(&s, &who, file.path(), chosen).await.unwrap();
    let made = to.deps().storage.list_agent_integrations("pele").await.unwrap();
    assert_eq!(made[0].settings["headers"]["Authorization"], "Bearer ${secret:LINEAR_TOKEN}");
    assert_eq!(to.deps().storage.get_agent_secret("pele", "LINEAR_TOKEN").await.unwrap().as_deref(), Some("lin-new-456789"));

    // Someone who may not is asked for the header instead, and can't put the reference back.
    use vizier_core::access::perm;
    let who = person("no-secrets", &[perm::CREATE, perm::FUNCTIONS, perm::INTEGRATIONS]);
    let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
    assert_eq!(needs(&plan), ["headers.X-Mixed", "headers.Authorization"]);
    assert!(plan.secrets.is_empty());
    let with = |id: &str, authorization: &str| {
        let mut chosen = choices(&plan);
        chosen.agent.agent_id = id.into();
        chosen.secrets.clear();
        chosen.integrations.insert("linear".into(), keep(&[("headers.X-Mixed", "x"), ("headers.Authorization", authorization)], None));
        chosen
    };
    let refused = agent_file::import(&s, &who, file.path(), with("typed", "${secret:LINEAR_TOKEN}")).await;
    assert_eq!(refused_on(refused), ("invalid".to_string(), "requirements.linear".to_string()));
    assert_nothing_of(&to, "typed").await;
    agent_file::import(&s, &who, file.path(), with("typed", "Bearer mine")).await.unwrap();
    let made = to.deps().storage.list_agent_integrations("typed").await.unwrap();
    assert_eq!(made[0].settings["headers"]["Authorization"], "Bearer mine");
}

#[tokio::test]
async fn what_an_administrator_decided_stays_out_of_an_import() {
    use vizier_core::{
        agent_file::IntegrationChoice,
        integrations::{install as whole, service::Actor},
        schema::policy::{Availability, ConnectionPolicy, HeldSetting, Hold, PolicySubject},
        storage::integration::IntegrationStorage,
    };
    let (from, _a) = install().await;
    pele(&from).await;
    let brave = connection("brave_search", "brave", serde_json::json!({ "api_key": "BSA-old-key", "safesearch": false }));
    for own in [connection("http", "web", serde_json::json!({})), brave] {
        from.deps().storage.save_integration(&own, Some("pele"), &[]).await.unwrap();
    }
    let file = exported(&from).await;

    let (to, _b) = install().await;
    let root = vizier_core::access::Caller { user_id: "root", is_system: true, permissions: &[] };
    let root = Actor::Person(root);
    let mut required = ConnectionPolicy::new(PolicySubject::addon("http"));
    required.all.availability = Availability::Required;
    whole::set_policy(to.deps(), &root, required).await.unwrap();
    let mut locked = ConnectionPolicy::new(PolicySubject::addon("brave_search"));
    locked.all.settings.insert("safesearch".into(), HeldSetting { hold: Hold::Locked, value: true.into() });
    whole::set_policy(to.deps(), &root, locked).await.unwrap();

    let (s, who) = (to.services(), importer());
    let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
    let kept_aside = plan.left_out.iter().find(|left| left.name == "web").expect("the required one is kept aside");
    assert_eq!(kept_aside.reason, "set_by_administrator");
    let mut chosen = choices(&plan);
    chosen.integrations.insert("brave".into(), keep(&[("api_key", "BSA-new-key")], None));
    assert!(!matches!(chosen.integrations.get("web"), Some(IntegrationChoice::Keep { .. })));
    agent_file::import(&s, &who, file.path(), chosen).await.unwrap();
    let made = to.deps().storage.list_agent_integrations("pele").await.unwrap();
    assert_eq!(made.len(), 1, "{made:?}");
    assert!(made[0].settings.get("safesearch").is_none_or(|v| v.is_null()), "the locked one is the administrator's: {made:?}");
}

fn creator(user: &str) -> Principal {
    person(user, &[vizier_core::access::perm::CREATE, "settings:providers"])
}

fn collection(name: &str, model_name: &str, model_id: &str, steps: Vec<(&str, &str)>) -> Collection {
    let now = vizier_core::time::now();
    Collection {
        id: vizier_core::config::provider::ProviderId::new_static("collection.deadbeef"),
        name: name.into(),
        models: vec![CollectionModel {
            id: model_id.into(),
            name: model_name.into(),
            kind: CollectionKind::Chat,
            steps: steps
                .into_iter()
                .map(|(p, m)| RealModel::new(ProviderId::new(p).unwrap(), m))
                .collect(),
            rules: vec![],
            reader: None,
        }],
        created_at: now,
        updated_at: now,
    }
}

/// A file from another install whose agent uses a collection named Team models.
async fn collection_file() -> tempfile::NamedTempFile {
    let (from, _dir) = install().await;
    let storage = &from.deps().storage;
    let made = collection(
        "Team models",
        "Everyday",
        "m-11111111",
        vec![("dummyplug", "dummyplug"), ("openai", "gpt-4o")],
    );
    storage.upsert_collection(&made).await.unwrap();
    let mut config = agent_config();
    config.provider = made.id.clone();
    config.model = "m-11111111".into();
    storage.create_agent("pele", &config).await.unwrap();
    let choice = ExportChoice::default();
    agent_file::export(&from.services(), &person(OWNER, &[]), "pele", &choice)
        .await
        .unwrap()
        .file
}

async fn import_plan_file(target: &VizierRuntime, who: &Principal, file: &std::path::Path) -> vizier_core::agent_file::ImportPlan {
    agent_file::inspect(&target.services(), who, file).await.unwrap()
}

#[tokio::test]
async fn a_collection_used_by_the_agent_is_made_once_and_kept_whole() {
    let file = collection_file().await;
    let (to, _dir) = install().await;
    let who = creator("maker");
    let plan = import_plan_file(&to, &who, file.path()).await;
    assert_eq!(plan.collections.len(), 1);
    assert!(matches!(plan.collections[0].state, vizier_core::agent_file::PlannedCollectionState::WillCreate));
    assert_eq!(plan.model, vizier_core::agent_file::RequirementState::Met);
    let saved = agent_file::import(&to.services(), &who, file.path(), choices(&plan)).await.unwrap();
    let storage = &to.deps().storage;
    let config = storage.get_agent(&saved.summary.agent_id).await.unwrap().unwrap();
    assert!(config.provider.is_collection());
    assert_ne!(config.provider.as_str(), "collection.1");
    let made = storage.get_collection(&config.provider).await.unwrap().unwrap();
    assert_eq!(made.name, "Team models");
    assert_eq!(made.models[0].steps.len(), 2, "models that are not connected are kept");
    assert_eq!(made.models[0].steps[1].provider.as_str(), "openai");
    assert_ne!(config.model, "m-1");
    assert_eq!(made.models[0].id, config.model);

    // A second agent finds the collection of the first and makes nothing new.
    let file2 = collection_file().await;
    let before = storage.list_collections().await.unwrap().len();
    let plan2 = import_plan_file(&to, &who, file2.path()).await;
    assert!(matches!(plan2.collections[0].state, vizier_core::agent_file::PlannedCollectionState::Here { .. }));
    agent_file::import(&to.services(), &who, file2.path(), choices(&plan2)).await.unwrap();
    assert_eq!(storage.list_collections().await.unwrap().len(), before);
}

#[tokio::test]
async fn an_existing_collection_is_reused_by_name_ignoring_case_and_left_unchanged() {
    let file = collection_file().await;
    let (to, _dir) = install().await;
    let storage = &to.deps().storage;
    let existing = collection("TEAM MODELS", "everyday", "host-model-1", vec![("dummyplug", "dummyplug")]);
    let existing_id = existing.id.clone();
    storage.upsert_collection(&existing).await.unwrap();
    let who = creator("maker");
    let plan = import_plan_file(&to, &who, file.path()).await;
    assert!(matches!(&plan.collections[0].state, vizier_core::agent_file::PlannedCollectionState::Here { id } if *id == existing_id));
    agent_file::import(&to.services(), &who, file.path(), choices(&plan)).await.unwrap();
    let after = storage.get_collection(&existing_id).await.unwrap().unwrap();
    assert_eq!(after, existing, "an import never changes an existing collection");
    assert_eq!(storage.list_collections().await.unwrap().len(), 1);
}

#[tokio::test]
async fn missing_or_refused_collections_make_nothing() {
    let file = collection_file().await;
    let (to, _dir) = install().await;
    let storage = &to.deps().storage;

    // Existing collection without a model of the needed name.
    storage
        .upsert_collection(&collection("Team models", "Something else", "host-model-1", vec![("dummyplug", "dummyplug")]))
        .await
        .unwrap();
    let who = creator("maker");
    let plan = import_plan_file(&to, &who, file.path()).await;
    assert!(matches!(
        &plan.collections[0].state,
        vizier_core::agent_file::PlannedCollectionState::Unavailable { reason } if reason == "model_missing"
    ));
    match agent_file::import(&to.services(), &who, file.path(), choices(&plan)).await {
        Err(ServiceError::Unprocessable { code, .. }) => assert_eq!(code, "requirement_unmet"),
        other => panic!("expected model_missing refusal, got {other:?}"),
    }

    let (to2, _dir2) = install().await;
    // Role may not manage providers.
    let plain = importer();
    let plan = import_plan_file(&to2, &plain, file.path()).await;
    assert!(matches!(
        &plan.collections[0].state,
        vizier_core::agent_file::PlannedCollectionState::Unavailable { reason } if reason == "role_providers"
    ));
    match agent_file::import(&to2.services(), &plain, file.path(), choices(&plan)).await {
        Err(ServiceError::Unprocessable { code, .. }) => assert_eq!(code, "requirement_unmet"),
        other => panic!("expected role_providers refusal, got {other:?}"),
    }

    // Role has a model limit, even though it may manage providers.
    let role = to2.deps().storage.create_role("limited", vec![vizier_core::access::perm::CREATE.to_string(), "settings:providers".into()], false).await.unwrap();
    to2.deps().storage.update_role_models(&role.role_id, Some(vec![])).await.unwrap();
    let user = to2.deps().storage.create_user("limited-user", "unused", &role.role_id).await.unwrap();
    let limited = Principal {
        user_id: user.user_id.clone(),
        username: user.username.clone(),
        role,
        permissions: vec![vizier_core::access::perm::CREATE.to_string(), "settings:providers".into()],
        method: AuthMethod::Jwt,
    };
    let plan = import_plan_file(&to2, &limited, file.path()).await;
    assert!(matches!(
        &plan.collections[0].state,
        vizier_core::agent_file::PlannedCollectionState::Unavailable { reason } if reason == "role_models"
    ));

    // A failed import removes a collection made for it.
    let (to3, _dir3) = install().await;
    let who3 = creator("maker");
    to3.deps().storage.create_agent("pele", &agent_config()).await.unwrap();
    let plan = import_plan_file(&to3, &who3, file.path()).await;
    assert!(matches!(plan.collections[0].state, vizier_core::agent_file::PlannedCollectionState::WillCreate));
    let mut collide = choices(&plan);
    collide.agent.agent_id = "pele".into();
    assert!(agent_file::import(&to3.services(), &who3, file.path(), collide).await.is_err());
    assert!(to3.deps().storage.list_collections().await.unwrap().is_empty(), "no collection is left behind");
}

#[tokio::test]
async fn a_broken_or_unknown_collection_reference_is_refused() {
    let file = collection_file().await;
    let text = std::fs::read_to_string(file.path()).unwrap();
    let mut value: serde_yaml::Value = serde_yaml::from_str(&text).unwrap();
    value["agent"]["provider"] = serde_yaml::Value::String("collection.9".into());
    let broken = serde_yaml::to_string(&value).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.vz");
    std::fs::write(&path, broken).unwrap();
    let (to, _dir) = install().await;
    match agent_file::inspect(&to.services(), &creator("maker"), &path).await {
        Err(ServiceError::Invalid { .. }) | Err(ServiceError::Unprocessable { .. }) => {}
        other => panic!("expected refused reference, got {other:?}"),
    }
}
