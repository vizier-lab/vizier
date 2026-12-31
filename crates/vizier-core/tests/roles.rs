//! Fleet role plumbing (vizier-lab/vizier#161): `VizierRuntime` spawns only the subsystems the
//! selected roles own, and the scheduler and the channel readers ask the [`Gate`] before they
//! do anything.
//!
//! `--role all` is today's server, so the first test pins it: the same four subsystems, in the
//! same order. The others pin the plumbing the roles hang off.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use vizier_core::{
    config::VizierConfig,
    runtime::{Gate, HealthReport, RuntimeOptions, SubsystemState, VizierRuntime},
    server_role::{ServerRole, ServerRoleSet},
};

#[path = "fixtures/fake_provider.rs"]
mod fake_provider;

/// A gate that counts how often it is asked, and answers as told.
struct CountingGate {
    asks: Arc<AtomicUsize>,
    answer: bool,
}

impl Gate for CountingGate {
    fn may_run(&self) -> bool {
        self.asks.fetch_add(1, Ordering::SeqCst);
        self.answer
    }
}

/// A runtime on a fresh workspace, closed on drop of the returned directory's owner.
async fn start(
    dir: &tempfile::TempDir,
    roles: ServerRoleSet,
    gate: Option<Arc<dyn Gate>>,
) -> VizierRuntime {
    VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        roles,
        gate,
        ..Default::default()
    })
    .await
    .unwrap()
}

fn running(health: &HealthReport) -> Vec<&'static str> {
    health
        .subsystems
        .iter()
        .filter(|(_, state)| matches!(state, SubsystemState::Running))
        .map(|(name, _)| *name)
        .collect()
}

/// The gate is asked from inside a spawned task, so give the runtime a moment to poll it.
async fn asks(asks: &Arc<AtomicUsize>) -> usize {
    for _ in 0..100 {
        if asks.load(Ordering::SeqCst) > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    asks.load(Ordering::SeqCst)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_default_is_one_node_doing_everything() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = start(&dir, ServerRoleSet::default(), None).await;

    assert!(runtime.roles().is_all());
    let health = runtime.health().await;
    assert!(health.roles.is_all());
    assert_eq!(
        running(&health),
        ["plugins", "agent manager", "scheduler", "channel readers", "command handler"],
        "the default runtime is every subsystem, in order"
    );
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_only_runtime_runs_the_agent_manager_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = start(&dir, ServerRoleSet::only(ServerRole::Worker), None).await;

    let health = runtime.health().await;
    assert_eq!(health.roles, ServerRoleSet::only(ServerRole::Worker));
    assert_eq!(running(&health), ["plugins", "agent manager", "command handler"]);
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_control_only_runtime_runs_the_scheduler_and_asks_the_gate() {
    let asks_count = Arc::new(AtomicUsize::new(0));
    let gate = CountingGate {
        asks: asks_count.clone(),
        answer: false,
    };
    let dir = tempfile::tempdir().unwrap();
    let runtime = start(
        &dir,
        ServerRoleSet::only(ServerRole::Control),
        Some(Arc::new(gate)),
    )
    .await;

    assert_eq!(running(&runtime.health().await), ["plugins", "scheduler", "command handler"]);
    assert!(
        asks(&asks_count).await > 0,
        "the scheduler asks the gate before doing control work"
    );
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_channels_only_runtime_runs_the_readers_and_asks_the_gate() {
    let asks_count = Arc::new(AtomicUsize::new(0));
    let gate = CountingGate {
        asks: asks_count.clone(),
        answer: false,
    };
    let dir = tempfile::tempdir().unwrap();
    let runtime = start(
        &dir,
        ServerRoleSet::only(ServerRole::Channels),
        Some(Arc::new(gate)),
    )
    .await;

    assert_eq!(
        running(&runtime.health().await),
        ["plugins", "channel readers", "command handler"]
    );
    assert!(
        asks(&asks_count).await > 0,
        "the readers ask the gate before running any reader"
    );
    runtime.shutdown().await.unwrap();
}


/// Role model limits for image generation.
mod image_model_limits_tests {
    use std::time::Duration;

    use vizier_core::{
        auth::{AuthMethod, Principal},
        config::{VizierConfig, provider::ProviderId},
        runtime::{RuntimeOptions, VizierRuntime},
        schema::{
            AgentConfig, AgentToolsConfig, Collection, CollectionKind, CollectionModel,
            CustomModel, CustomProtocol, CustomProvider, ProviderEntry, ProviderCredentials,
            RealModel, RequestSender, VizierChannelId, VizierRequest, VizierRequestContent,
            VizierResponseContent, VizierSession,
            agent::{ImageGenCollection, ImageGenToolSettings, ToolConfig},
        },
        service::{ServiceError, agents as agents_service},
        storage::{
            collection::CollectionStorage,
            provider::{CustomProviderStorage, ProviderStorage},
            user::UserStorage,
        },
        image_generation::{VizierImageGen},
        agents::agent::model::usage::UsageScope,
    };

    use crate::fake_provider::{FakeProvider, Reply};

    fn config() -> AgentConfig {
        AgentConfig {
            name: "Nancy".into(),
            owner_id: None,
            shared_to: vec![],
            system_prompt: None,
            description: None,
            provider: ProviderId::new_static("chat"),
            model: "one".into(),
            thinking_depth: 1,
            checkpoint_threshold: 0.8,
            tools: AgentToolsConfig { timeout: Duration::from_secs(60).into(), ..Default::default() },
            silent_read_initiative_chance: 0.0,
            max_tokens: None,
            context_window: None,
            include_documents: None,
            prompt_timeout: Duration::from_secs(60).into(),
            documents: vec![],
            heartbeat_interval: Duration::from_secs(60).into(),
            core: None,
            reflection_enabled: Some(false),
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

    #[tokio::test(flavor = "multi_thread")]
    async fn an_image_collection_not_allowed_is_refused_when_saved_and_called_while_chat_runs() {
        let chat = FakeProvider::always_text("chat still works").await;
        let images = FakeProvider::start(vec![Reply::Image(vec![1, 2, 3])]).await;
        let dir = tempfile::tempdir().unwrap();
        let runtime = VizierRuntime::start(RuntimeOptions {
            config: VizierConfig::with_workspace(dir.path().to_path_buf()),
            ..Default::default()
        })
        .await
        .unwrap();
        let storage = &runtime.deps().storage;
        storage
            .upsert_custom_provider(&CustomProvider {
                id: ProviderId::new("chat").unwrap(),
                name: "chat".into(),
                protocol: CustomProtocol::OpenaiCompatible,
                base_url: chat.base_url(),
                api_key: Some("key".into()),
                headers: Default::default(),
                models: vec![CustomModel { id: "one".into(), ..Default::default() }],
                models_fetched_at: None,
            })
            .await
            .unwrap();
        storage
            .upsert_provider(&ProviderEntry {
                id: ProviderId::OPENAI,
                credentials: ProviderCredentials {
                    api_key: Some("key".into()),
                    base_url: Some(images.base_url()),
                    ..Default::default()
                },
            })
            .await
            .unwrap();
        let now = vizier_core::time::now();
        let picture_collection = Collection {
            id: ProviderId::new_static("collection.feedface"),
            name: "Pictures".into(),
            models: vec![CollectionModel {
                id: "m-pictures".into(),
                name: "Draw".into(),
                kind: CollectionKind::Image,
                steps: vec![RealModel::new(ProviderId::OPENAI, "gpt-image-1")],
                rules: vec![],
                reader: None,
            }],
            created_at: now,
            updated_at: now,
        };
        storage.upsert_collection(&picture_collection).await.unwrap();

        // A role that allows chat's provider but not the image collection.
        let role = storage
            .create_role("limited", vec![vizier_core::access::perm::CREATE.to_string()], false)
            .await
            .unwrap();
        storage
            .update_role_models(&role.role_id, Some(vec![ProviderId::new("chat").unwrap()]))
            .await
            .unwrap();
        let user = storage.create_user("limited-user", "unused", &role.role_id).await.unwrap();
        let who = Principal {
            user_id: user.user_id.clone(),
            username: user.username.clone(),
            role: role.clone(),
            permissions: vec![vizier_core::access::perm::CREATE.to_string()],
            method: AuthMethod::Jwt,
        };

        // Saving an agent with that image collection is refused.
        let body: vizier_core::service::agents::CreateAgentRequest = serde_json::from_value(serde_json::json!({
            "agent_id": "drawer",
            "name": "Drawer",
            "provider": "chat",
            "model": "one",
            "tools": {
                "image_gen": true,
                "image_gen_settings": {
                    "collection": { "id": picture_collection.id.as_str(), "model": "m-pictures" }
                }
            }
        }))
        .unwrap();
        match agents_service::create(&runtime.services(), &who, body).await {
            Err(ServiceError::Invalid { code, .. }) => assert_eq!(code.as_deref(), Some("model_not_allowed")),
            other => panic!("expected model_not_allowed, got {other:?}"),
        }

        // The stored agent (created while the limit was open) can chat, but cannot draw.
        let mut stored = config();
        stored.owner_id = Some(user.user_id.clone());
        stored.tools.image_gen = ToolConfig {
            enabled: true,
            settings: ImageGenToolSettings {
                collection: Some(ImageGenCollection {
                    id: picture_collection.id.clone(),
                    model: "m-pictures".into(),
                }),
                ..Default::default()
            },
        };
        let (resp, result) = tokio::sync::oneshot::channel();
        runtime
            .transport()
            .send_agent_command(vizier_core::schema::AgentCommand::Create {
                agent_id: "drawer".into(),
                config: stored.clone(),
                resp,
            })
            .await
            .unwrap();
        match tokio::time::timeout(Duration::from_secs(10), result).await.unwrap().unwrap() {
            vizier_core::schema::AgentCommandResult::Ok(_) => {}
            vizier_core::schema::AgentCommandResult::Error(e) => panic!("create failed: {e}"),
        }
        let image_gen = VizierImageGen::new(&stored.tools.image_gen.settings, runtime.deps(), "drawer")
            .await
            .unwrap();
        let error = image_gen
            .generate_detailed("a fox", None, &[], &UsageScope::media(None))
            .await
            .err()
            .expect("the image model is not allowed");
        assert!(error.to_string().contains("is not allowed for this role"), "{error}");
        assert_eq!(images.request_count(), 0, "the image provider is never called");

        let session = VizierSession("drawer".into(), VizierChannelId::HTTP("e2e".into(), "roles".into()), Some("one".into()));
        let request = VizierRequest {
            timestamp: vizier_core::time::now(),
            user: "e2e".into(),
            content: VizierRequestContent::Chat("hello".into()),
            sender: Some(RequestSender { user_id: user.user_id.clone(), limited: false }),
            ..Default::default()
        };
        let (tx, rx) = runtime.transport().reply_channel().await.unwrap();
        runtime.transport().send_request(session, request, Some(tx)).await.unwrap();
        let text = tokio::time::timeout(Duration::from_secs(10), async {
            while let Ok(response) = rx.recv_async().await {
                if let VizierResponseContent::Message { content, .. } = response.content {
                    return content;
                }
                if let VizierResponseContent::Error { message, .. } = response.content {
                    return format!("error: {message}");
                }
            }
            "no reply".into()
        })
        .await
        .unwrap();
        assert_eq!(text, "chat still works");
        runtime.shutdown().await.unwrap();
    }
}

mod model_limit_sites_tests {
    use std::time::Duration;

    use vizier_core::{
        auth::{AuthMethod, Principal},
        config::{VizierConfig, provider::ProviderId},
        runtime::{RuntimeOptions, VizierRuntime},
        schema::{
            AgentConfig, AgentToolsConfig,
            agent::{ImageGenToolSettings, ReadImageToolSettings},
        },
        service::{ServiceError, model_limits},
        storage::user::UserStorage,
    };

    fn config() -> AgentConfig {
        AgentConfig {
            name: "Nancy".into(),
            owner_id: None,
            shared_to: vec![],
            system_prompt: None,
            description: None,
            provider: ProviderId::new_static("chat"),
            model: "one".into(),
            thinking_depth: 1,
            checkpoint_threshold: 0.8,
            tools: AgentToolsConfig { timeout: Duration::from_secs(60).into(), ..Default::default() },
            silent_read_initiative_chance: 0.0,
            max_tokens: None,
            context_window: None,
            include_documents: None,
            prompt_timeout: Duration::from_secs(60).into(),
            documents: vec![],
            heartbeat_interval: Duration::from_secs(60).into(),
            core: None,
            reflection_enabled: Some(false),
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

    fn refused(result: Result<(), ServiceError>) -> bool {
        matches!(result, Err(ServiceError::Invalid { code: Some(code), .. }) if code == "model_not_allowed")
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn every_model_site_is_refused_when_changed_but_an_unchanged_value_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = VizierRuntime::start(RuntimeOptions {
            config: VizierConfig::with_workspace(dir.path().to_path_buf()),
            ..Default::default()
        })
        .await
        .unwrap();
        let storage = &runtime.deps().storage;
        let role = storage
            .create_role("limited", vec![vizier_core::access::perm::CREATE.to_string()], false)
            .await
            .unwrap();
        let chat = ProviderId::new("chat").unwrap();
        storage.update_role_models(&role.role_id, Some(vec![chat.clone()])).await.unwrap();
        let user = storage.create_user("limited-user", "unused", &role.role_id).await.unwrap();
        let who = Principal {
            user_id: user.user_id.clone(),
            username: user.username.clone(),
            role: role.clone(),
            permissions: vec![vizier_core::access::perm::CREATE.to_string()],
            method: AuthMethod::Jwt,
        };
        let mut base = config();
        base.owner_id = Some(user.user_id.clone());
        let deps = runtime.deps();

        // Allowed chat model: accepted.
        assert!(model_limits::check_agent_changes(deps, None, &who, &base).await.is_ok());

        // Chat model.
        let mut changed = base.clone();
        changed.provider = ProviderId::OPENAI;
        changed.model = "gpt".into();
        assert!(refused(model_limits::check_agent_changes(deps, None, &who, &changed).await));

        // Learning model.
        let mut changed = base.clone();
        changed.activities.learning.provider = Some(ProviderId::OPENAI);
        changed.activities.learning.model = Some("gpt".into());
        assert!(refused(model_limits::check_agent_changes(deps, None, &who, &changed).await));

        // Vision / read-image model.
        let mut changed = base.clone();
        changed.tools.read_image = vizier_core::schema::agent::ToolConfig {
            enabled: true,
            settings: ReadImageToolSettings { provider: Some(ProviderId::OPENAI), model: Some("gpt".into()) },
        };
        assert!(refused(model_limits::check_agent_changes(deps, None, &who, &changed).await));

        // Image generation model.
        let mut changed = base.clone();
        changed.tools.image_gen = vizier_core::schema::agent::ToolConfig {
            enabled: true,
            settings: ImageGenToolSettings {
                provider: vizier_core::schema::ImageGenProvider::Openai,
                model: Some("dall-e".into()),
                ..Default::default()
            },
        };
        assert!(refused(model_limits::check_agent_changes(deps, None, &who, &changed).await));

        // Trigger triage model follows the owner's role.
        assert!(refused(model_limits::check_trigger_model(deps, &base, "openai", "gpt").await));

        // An unchanged value stays allowed after the role is limited.
        storage.update_role_models(&role.role_id, Some(vec![])).await.unwrap();
        assert!(model_limits::check_agent_changes(deps, Some(&base), &who, &base).await.is_ok());
        runtime.shutdown().await.unwrap();
    }
}
