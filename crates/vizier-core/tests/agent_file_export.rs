//! An export takes the connections, schedules and triggers picked for it and no others.

use std::time::Duration;

use serde_json::json;
use vizier_core::{
    agent_file::{ExportChoice, Part, Pick, archive::AgentFile, vizierfile::Vizierfile},
    auth::{AuthMethod, Principal},
    config::{VizierConfig, provider::ProviderId},
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, AgentToolsConfig, Integration, IntegrationFamily, Preset, Requester, Share, Task, TaskSchedule, trigger::Trigger},
    service::{ServiceError, agent_file},
    storage::{agent::AgentStorage, integration::IntegrationStorage, memory::MemoryStorage, task::TaskStorage, trigger::TriggerStorage, user::Role},
};

const OWNER: &str = "owner-7f3k";
const AGENT: &str = "pele";

fn agent_config() -> AgentConfig {
    AgentConfig {
        name: "Pele".into(),
        owner_id: Some(OWNER.into()),
        shared_to: vec![Share::new("sharee-q2", Preset::Full)],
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
        avatar_url: Some("/api/v1/agents/pele/avatar".into()),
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
        role: Role {
            role_id: "r".into(),
            name: "r".into(),
            permissions: permissions.clone(),
            is_system: false,
            created_at: vizier_core::time::now(),
            models: None,
        },
        permissions,
        method: AuthMethod::Jwt,
    }
}

async fn runtime() -> (VizierRuntime, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    runtime.deps().storage.create_agent(AGENT, &agent_config()).await.unwrap();
    (runtime, dir)
}

/// Two connections with the same name, a third one off, three schedules and two triggers.
async fn furnish(runtime: &VizierRuntime) {
    let storage = &runtime.deps().storage;
    let now = vizier_core::time::now();
    for (id, kind, family, name, enabled) in [
        ("int-1", "telegram", IntegrationFamily::Channel, "Support", true),
        ("int-2", "discord", IntegrationFamily::Channel, "Support", true),
        ("int-3", "mcp", IntegrationFamily::Mcp, "github", false),
    ] {
        let integration = Integration {
            id: id.into(),
            kind: kind.into(),
            family,
            name: name.into(),
            settings: json!({ "command": "npx" }),
            enabled,
            creator: None,
            agents: vec![],
            created_at: now,
            updated_at: now,
            global: false,
            secret_values: Default::default(),
        };
        storage.save_integration(&integration, Some(AGENT), &[]).await.unwrap();
    }
    for (slug, title, on) in [("weekly", "Weekly digest", true), ("daily", "daily brief", false), ("yearly", "Yearly", true)] {
        let task = Task {
            slug: slug.into(),
            requester: Requester::User(OWNER.into()),
            agent_id: AGENT.into(),
            title: title.into(),
            instruction: "Sum it up".into(),
            is_active: on,
            schedule: TaskSchedule::CronTask("0 9 * * 1".into()),
            last_executed_at: None,
            timestamp: now,
        };
        storage.save_task(task).await.unwrap();
    }
    for (slug, on) in [("booking", true), ("refund", false)] {
        let trigger = Trigger {
            id: format!("trg-{slug}"),
            agent_id: AGENT.into(),
            slug: slug.into(),
            kind: "webhook".into(),
            title: slug.into(),
            instruction: "File it".into(),
            settings: json!({}),
            requester: Requester::User(OWNER.into()),
            delivers_to: None,
            is_active: on,
            awaiting_approval: false,
            needs_attention: None,
            secret_held: true,
            overlap: Default::default(),
            hourly_limit: None,
            cooldown_secs: 0,
            triage: None,
            summary_hours: None,
            last_summary_at: None,
            created_at: now,
            last_fired_at: None,
        };
        storage.create_trigger(&trigger).await.unwrap();
    }
}

async fn remember(runtime: &VizierRuntime) {
    use vizier_core::schema::revision::{RevisionActor, RevisionOrigin, RevisionTrigger};
    let origin = RevisionOrigin { actor: RevisionActor::System, trigger: RevisionTrigger::Api, dream_cycle: None, reflection: None };
    let text = "---\nslug: lisbon\ntitle: Lisbon\ncreated_at: 2026-12-01T10:00:00+00:00\nupdated_at: 2026-12-01T10:00:00+00:00\nagent_id: pele\nbundle: notes\n---\nTrams and tiles.\n";
    let documents = vec![("notes".into(), "lisbon".into(), text.as_bytes().to_vec())];
    runtime.deps().storage.import_agent_documents(AGENT, documents, &origin).await.unwrap();
}

async fn exported(runtime: &VizierRuntime, choice: &ExportChoice) -> (String, Vizierfile) {
    let exported = agent_file::export(&runtime.services(), &person(OWNER, &[]), AGENT, choice).await.unwrap();
    (exported.file_name.clone(), AgentFile::open(exported.file.path()).unwrap().vizierfile)
}

#[tokio::test]
async fn only_what_is_picked_is_in_the_file() {
    let (runtime, _dir) = runtime().await;
    furnish(&runtime).await;

    let choice = ExportChoice {
        settings: Some(true),
        integrations: Pick::only(["int-2", "int-3"]),
        schedules: Pick::only(["daily", "weekly"]),
        triggers: Pick::only(["refund"]),
        ..Default::default()
    };
    let (name, file) = exported(&runtime, &choice).await;
    assert_eq!(name, "pele.vz", "it holds settings, so it is an archive");
    let connections: Vec<_> = file.requires.integrations.iter().map(|i| (i.name.as_str(), i.enabled)).collect();
    assert_eq!(connections.len(), 2);
    assert!(connections.contains(&("Support", true)) && connections.contains(&("github", false)), "{connections:?}");
    assert!(file.requires.integrations.iter().all(|i| i.kind != "telegram"), "the one picked, not its namesake");
    let schedules: Vec<_> = file.schedules.iter().flatten().map(|s| (s.slug.as_str(), s.active)).collect();
    assert_eq!(schedules, [("daily", false), ("weekly", true)], "each keeps its on or off");
    let triggers: Vec<_> = file.triggers.iter().flatten().map(|t| (t.slug.as_str(), t.active)).collect();
    assert_eq!(triggers, [("refund", false)]);

    // Settings asked for with no connection to have them: nothing makes it an archive.
    let none = ExportChoice { settings: Some(true), integrations: Pick::None, ..Default::default() };
    let (name, file) = exported(&runtime, &none).await;
    assert_eq!(name, "Pele.Vizierfile");
    assert!(file.requires.integrations.is_empty());
}

#[tokio::test]
async fn an_item_that_is_gone_is_named_and_no_file_is_made() {
    let (runtime, _dir) = runtime().await;
    furnish(&runtime).await;
    let choice = ExportChoice {
        integrations: Pick::only(["int-1", "int-9"]),
        schedules: Pick::only(["hourly", "weekly"]),
        triggers: Pick::only(["lost"]),
        ..Default::default()
    };
    match agent_file::export(&runtime.services(), &person(OWNER, &[]), AGENT, &choice).await.err() {
        Some(ServiceError::Conflict { code, data, .. }) => {
            assert_eq!(code.as_deref(), Some("export_items_gone"));
            let items = json!([
                { "what": "integration", "id": "int-9" },
                { "what": "schedule", "id": "hourly" },
                { "what": "trigger", "id": "lost" },
            ]);
            assert_eq!(data.unwrap()["items"], items);
        }
        other => panic!("expected export_items_gone, got {other:?}"),
    }
}

#[tokio::test]
async fn the_summary_lists_what_can_be_picked() {
    let (runtime, _dir) = runtime().await;
    furnish(&runtime).await;
    remember(&runtime).await;
    let s = runtime.services();
    let summary = agent_file::summary(&s, &person(OWNER, &[]), AGENT).await.unwrap();
    let ids = |items: &[vizier_core::agent_file::ExportItem]| items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&summary.schedule_items), ["daily", "weekly", "yearly"], "by title, whatever its case");
    assert_eq!(ids(&summary.trigger_items), ["booking", "refund"]);
    let mut connections = ids(&summary.integration_items);
    connections.sort();
    assert_eq!(connections, ["int-1", "int-2", "int-3"]);
    assert!(summary.integration_items.iter().all(|i| i.kind.is_some() && i.family.is_some()));
    assert!(summary.definition_bytes > 0);
    let memories = &summary.parts[&Part::Memories];
    assert!(memories.count == 1 && memories.bytes > 4, "the documents' text, not their list: {memories:?}");

    // Someone the agent is shared with sees none of it.
    let refused = agent_file::summary(&s, &person("sharee-q2", &[]), AGENT).await;
    assert!(matches!(refused, Err(ServiceError::Forbidden(_))));
}
