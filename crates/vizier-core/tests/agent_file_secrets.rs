//! An exported agent carries no key, token, secret value, owner or sharing, whatever kind of
//! integration it has; and only the agent's owner, or someone who manages every agent, may
//! export it.

use std::collections::BTreeSet;
use std::io::Read;
use std::time::Duration;

use serde_json::{Value, json};
use vizier_core::{
    agent_file::{ExportChoice, Part},
    auth::{AuthMethod, Principal},
    config::{VizierConfig, provider::ProviderId},
    integrations::kind::FieldType,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, AgentToolsConfig, Integration, Preset, Requester, Share, trigger::Trigger},
    service::{ServiceError, agent_file},
    storage::{agent::AgentStorage, integration::IntegrationStorage, secret::SecretStorage, trigger::TriggerStorage, user::Role},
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

/// Every setting of `fields` that can hold text, holding a marker: `MARKER` in the secret ones,
/// `ORDINARY` in the rest and in the names of a map.
fn marked_settings(kind: &str, fields: &[vizier_core::integrations::kind::KindField]) -> Value {
    let mut settings = serde_json::Map::new();
    for field in fields {
        match field.field_type {
            FieldType::Secret => {
                settings.insert(field.key.to_string(), json!(format!("MARKER-{kind}-{}", field.key)));
            }
            FieldType::SecretMap => {
                settings.insert(field.key.to_string(), json!({ "ORDINARY-NAME": format!("MARKER-{kind}-{}", field.key) }));
            }
            FieldType::String | FieldType::Code => {
                settings.insert(field.key.to_string(), json!(format!("ORDINARY-{kind}-{}", field.key)));
            }
            FieldType::StringList => {
                settings.insert(field.key.to_string(), json!([format!("ORDINARY-{kind}-{}", field.key)]));
            }
            _ => {}
        }
    }
    Value::Object(settings)
}

/// Every file of the archive, unpacked.
fn unpacked(path: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            (entry.name().unwrap().to_string(), bytes)
        })
        .collect()
}

#[tokio::test]
async fn no_secret_owner_or_share_reaches_an_exported_file() {
    let (runtime, _dir) = runtime().await;
    let deps = runtime.deps();
    let now = vizier_core::time::now();

    let mut kinds = BTreeSet::new();
    for kind in deps.integration_kinds.all() {
        let id = kind.id().to_string();
        let settings = marked_settings(&id, &kind.listing().fields);
        let integration = Integration {
            id: format!("int-{id}"),
            kind: id.clone(),
            family: kind.family(),
            name: id.clone(),
            settings,
            enabled: true,
            creator: Some(Requester::User(OWNER.into())),
            agents: vec![],
            created_at: now,
            updated_at: now,
            global: false,
            secret_values: Default::default(),
        };
        deps.storage.save_integration(&integration, Some(AGENT), &[]).await.unwrap();
        kinds.insert(id);
    }
    deps.storage
        .set_agent_secret(AGENT, "OPENWEATHER_KEY", "MARKER-agent-secret", &Requester::User(OWNER.into()))
        .await
        .unwrap();
    deps.storage
        .create_trigger(&Trigger {
            id: "trg-1".into(),
            agent_id: AGENT.into(),
            slug: "new-booking".into(),
            kind: "webhook".into(),
            title: "New booking".into(),
            instruction: "File it".into(),
            settings: json!({ "token": "MARKER-webhook-token", "signing_secret": "MARKER-webhook-signing" }),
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
            created_at: now,
            last_fired_at: None,
        })
        .await
        .unwrap();

    let choice = ExportChoice {
        parts: vec![Part::Memories, Part::Journal, Part::Artifacts],
        schedules: true.into(),
        triggers: true.into(),
        ..Default::default()
    };
    let owner = person(OWNER, &[]);
    let exported = agent_file::export(&runtime.services(), &owner, AGENT, &choice).await.unwrap();
    assert_eq!(exported.file_name, "pele.vz");
    let files = unpacked(exported.file.path());

    let vizierfile = files.iter().find(|(n, _)| n == "Vizierfile").expect("a Vizierfile");
    let text = String::from_utf8(vizierfile.1.clone()).unwrap();
    for kind in &kinds {
        assert!(text.contains(&format!("kind: {kind}")), "{kind} is listed as a requirement:\n{text}");
    }
    assert!(text.contains("OPENWEATHER_KEY"), "the secret is named");
    assert!(text.contains("new-booking"), "the trigger travels");
    for (name, bytes) in &files {
        let body = String::from_utf8_lossy(bytes);
        for needle in ["MARKER", OWNER, "sharee-q2", "/hooks/", "/api/v1/"] {
            assert!(!body.contains(needle), "{name} holds {needle}:\n{body}");
        }
    }
    assert!(text.contains("ORDINARY-mcp-command"), "ordinary settings go with a .vz:\n{text}");

    // Without settings, alone or with parts, nothing of how a connection is set up is said.
    let bare = [
        ExportChoice { schedules: true.into(), triggers: true.into(), ..Default::default() },
        ExportChoice { parts: vec![Part::Memories], settings: Some(false), ..Default::default() },
    ];
    for choice in bare {
        let exported = agent_file::export(&runtime.services(), &owner, AGENT, &choice).await.unwrap();
        let text = if choice.parts.is_empty() {
            assert_eq!(exported.file_name, "Pele.Vizierfile");
            std::fs::read_to_string(exported.file.path()).unwrap()
        } else {
            let files = unpacked(exported.file.path());
            String::from_utf8(files.into_iter().find(|(n, _)| n == "Vizierfile").unwrap().1).unwrap()
        };
        for kind in &kinds {
            assert!(text.contains(&format!("kind: {kind}")), "{kind} is still named:\n{text}");
        }
        for needle in ["MARKER", "ORDINARY"] {
            assert!(!text.contains(needle), "a Vizierfile without settings holds {needle}:\n{text}");
        }
    }
}

#[tokio::test]
async fn only_the_owner_and_managers_may_export() {
    let (runtime, _dir) = runtime().await;
    let s = runtime.services();
    let choice = ExportChoice::default();
    use vizier_core::access::perm;

    for who in [person(OWNER, &[]), person("mo", &[perm::MANAGE_ALL])] {
        let exported = agent_file::export(&s, &who, AGENT, &choice).await.unwrap();
        assert_eq!(exported.file_name, "Pele.Vizierfile");
        assert_eq!(exported.content_type, "application/yaml");
    }
    // A share at Full is still a share, and seeing every agent's settings isn't changing them.
    for who in [person("sharee-q2", &[]), person("viewer", &[perm::VIEW_ALL])] {
        let refused = agent_file::export(&s, &who, AGENT, &choice).await.err();
        assert!(matches!(refused, Some(ServiceError::Forbidden(_))), "{}: {refused:?}", who.user_id);
        assert!(agent_file::summary(&s, &who, AGENT).await.is_err());
    }
}

#[tokio::test]
async fn chat_history_needs_the_permission_to_share_conversations() {
    let (runtime, _dir) = runtime().await;
    let s = runtime.services();
    let owner = person(OWNER, &[]);

    let summary = agent_file::summary(&s, &owner, AGENT).await.unwrap();
    assert!(!summary.history_allowed);
    assert_eq!(summary.history_reason.as_deref(), Some("role_share_conversations"));
    let history = ExportChoice { parts: vec![Part::History], ..Default::default() };
    assert!(matches!(
        agent_file::export(&s, &owner, AGENT, &history).await.err(),
        Some(ServiceError::Forbidden(_))
    ));

    // Lacking every other feature limit takes nothing else away.
    let everything_else = ExportChoice {
        parts: vec![Part::Memories, Part::Journal, Part::Artifacts],
        schedules: true.into(),
        triggers: true.into(),
        ..Default::default()
    };
    agent_file::export(&s, &owner, AGENT, &everything_else).await.unwrap();
}
