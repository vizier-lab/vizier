//! An agent exported from one install and imported into another arrives whole, and an import
//! that fails part way leaves nothing behind.

use std::collections::BTreeMap;
use std::time::Duration;

use vizier_core::{
    agent_file::{ExportChoice, ImportChoices, Part, SecretChoice},
    auth::{AuthMethod, Principal},
    config::{VizierConfig, provider::ProviderId},
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{
        AgentConfig, AgentToolsConfig, Requester, Task, TaskSchedule,
        provider::{ProviderCredentials, ProviderEntry},
        revision::{RevisionActor, RevisionOrigin, RevisionTrigger},
    },
    service::{ServiceError, agent_file},
    storage::{
        agent::AgentStorage,
        artifact::ArtifactStorage,
        custom_tool::{CustomToolActor, CustomToolDefinition, CustomToolStorage, NewVersion, VersionTrigger},
        memory::MemoryStorage,
        provider::ProviderStorage,
        secret::SecretStorage,
        task::TaskStorage,
        user::Role,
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
        dream_provider: None,
        dream_model: None,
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
        role: Role { role_id: "r".into(), name: "r".into(), permissions: permissions.clone(), is_system: false, created_at: vizier_core::time::now() },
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
    let choice = ExportChoice { parts: vec![Part::Memories, Part::Journal, Part::Artifacts], schedules: true, triggers: false };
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
    let choice = ExportChoice { parts: vec![Part::Memories, Part::Journal, Part::Artifacts], schedules: true, triggers: false };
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


