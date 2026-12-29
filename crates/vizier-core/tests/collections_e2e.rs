//! Model collections end to end through the runtime and a fake OpenAI-shaped provider.

use std::time::Duration;

use vizier_core::{
    auth::{Principal, Role},
    config::{VizierConfig, provider::ProviderId},
    llm::failure::Cause,
    runtime::{RuntimeOptions, VizierRuntime},
    image_generation::{ReferenceImage, VizierImageGen},
    schema::{
        AgentCommand, AgentCommandResult, AgentConfig, AgentToolsConfig, CollectionKind,
        CollectionModel, CustomModel, CustomProtocol, CustomProvider, RealModel, RequestSender,
        RouteReason, Rule, RuleWhen, SessionHistoryContent, VizierChannelId, VizierRequest,
        VizierRequestContent, VizierResponseContent, VizierResponseStats, VizierSession,
        VizierSessionDetail,
        agent::{CompletionRetryConfig, ImageGenCollection, ImageGenToolSettings, ToolConfig},
        provider::{ProviderCredentials, ProviderEntry},
        usage::UsageKind,
    },
    service::collections::{CollectionBody, self as collections_service},
    storage::{
        history::HistoryStorage,
        provider::{CustomProviderStorage, ProviderStorage},
        session::SessionStorage,
        session_file::SessionFileStorage,
        usage::UsageStorage,
        user::UserStorage,
    },
    transport::VizierTransport,
};

#[path = "fixtures/fake_provider.rs"]
mod fake_provider;

use fake_provider::{FakeProvider, Reply};

const TURN_TIMEOUT: Duration = Duration::from_secs(30);

fn admin() -> Principal {
    let permissions = vec!["settings:providers".to_string()];
    Principal {
        user_id: "owner".into(),
        username: "owner".into(),
        role: Role {
            role_id: "system".into(),
            name: "superadmin".into(),
            permissions: permissions.clone(),
            is_system: true,
            created_at: vizier_core::time::now(),
            models: None,
        },
        permissions,
        method: vizier_core::auth::AuthMethod::Jwt,
    }
}

fn agent_config(provider: ProviderId, model: &str) -> AgentConfig {
    AgentConfig {
        name: "Nancy".into(),
        owner_id: None,
        shared_to: vec![],
        system_prompt: None,
        description: None,
        provider,
        model: model.into(),
        thinking_depth: 1,
        checkpoint_threshold: 0.8,
        tools: AgentToolsConfig {
            timeout: Duration::from_secs(60).into(),
            ..Default::default()
        },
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

async fn custom_provider(runtime: &VizierRuntime, id: &str, base_url: String, model: &str) {
    runtime
        .deps()
        .storage
        .upsert_custom_provider(&CustomProvider {
            id: ProviderId::new(id).unwrap(),
            name: id.into(),
            protocol: CustomProtocol::OpenaiCompatible,
            base_url,
            api_key: Some("test-key".into()),
            headers: Default::default(),
            models: vec![CustomModel {
                id: model.into(),
                ..Default::default()
            }],
            models_fetched_at: None,
        })
        .await
        .unwrap();
}

async fn reply(transport: &VizierTransport, session: &VizierSession, text: &str) -> Result<String, String> {
    let (content, _) = reply_with_stats(transport, session, text).await?;
    Ok(content)
}

async fn reply_with_stats(
    transport: &VizierTransport,
    session: &VizierSession,
    text: &str,
) -> Result<(String, Option<VizierResponseStats>), String> {
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::Chat(text.into()),
        sender: Some(RequestSender {
            user_id: "owner".into(),
            limited: false,
        }),
        ..Default::default()
    };
    let (tx, rx) = transport.reply_channel().await.expect("open a reply stream");
    transport
        .send_request(session.clone(), request, Some(tx))
        .await
        .expect("send the request");
    tokio::time::timeout(TURN_TIMEOUT, async {
        while let Ok(response) = rx.recv_async().await {
            match response.content {
                VizierResponseContent::Message { content, stats } => return Ok((content, stats)),
                VizierResponseContent::Error { message, .. } => return Err(message),
                _ => {}
            }
        }
        Err("the turn ended without a message".to_string())
    })
    .await
    .unwrap_or_else(|_| Err("the turn timed out".into()))
}

fn fast_agent_config(provider: ProviderId, model: &str) -> AgentConfig {
    let mut config = agent_config(provider, model);
    config.completion_retry = CompletionRetryConfig {
        max_attempts: 1,
        base_delay: Duration::from_millis(1).into(),
        max_delay: Duration::from_millis(5).into(),
        attempt_timeout: Duration::from_millis(400).into(),
    };
    config
}

async fn create_agent(runtime: &VizierRuntime, id: &str, config: AgentConfig) {
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: id.into(),
            config,
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("agent create failed: {e}"),
    }
}

async fn titled_session(runtime: &VizierRuntime, agent_id: &str) -> VizierSession {
    let session = VizierSession(
        agent_id.into(),
        VizierChannelId::HTTP("e2e".into(), "collections".into()),
        Some("one".into()),
    );
    runtime
        .deps()
        .storage
        .save_session_detail(VizierSessionDetail {
            agent_id: agent_id.into(),
            channel: session.1.clone(),
            topic: session.2.clone(),
            title: "Titled".into(),
            is_thinking: false,
        })
        .await
        .unwrap();
    session
}

async fn collection_with_steps(
    runtime: &VizierRuntime,
    steps: Vec<(&str, &str)>,
) -> vizier_core::service::collections::CollectionDetailResponse {
    collections_service::create(
        runtime.deps(),
        &admin(),
        CollectionBody {
            name: "Team models".into(),
            models: Some(vec![CollectionModel {
                id: String::new(),
                name: "Everyday".into(),
                kind: CollectionKind::Chat,
                steps: steps
                    .into_iter()
                    .map(|(provider, model)| {
                        RealModel::new(ProviderId::new(provider).unwrap(), model)
                    })
                    .collect(),
                rules: vec![],
                reader: None,
            }]),
        },
    )
    .await
    .unwrap()
}

async fn restart(runtime: &VizierRuntime, agent_id: &str) {
    let (resp, result) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Restart {
            agent_id: agent_id.into(),
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, result).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("restart failed: {e}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_answers_through_a_collection_and_sees_changes_and_deletion() {
    let first = FakeProvider::always_text("old answer").await;
    let second = FakeProvider::always_text("new answer").await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    custom_provider(&runtime, "first", first.base_url(), "one").await;
    custom_provider(&runtime, "second", second.base_url(), "two").await;

    let owner = admin();
    let created = collections_service::create(
        runtime.deps(),
        &owner,
        CollectionBody {
            name: "Team models".into(),
            models: Some(vec![CollectionModel {
                id: String::new(),
                name: "Everyday".into(),
                kind: CollectionKind::Chat,
                steps: vec![RealModel::new(ProviderId::new("first").unwrap(), "one")],
                rules: vec![],
                reader: None,
            }]),
        },
    )
    .await
    .unwrap();
    let model_id = created.models[0].id.clone();

    let (resp, created_agent) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: "nancy".into(),
            config: agent_config(created.id.clone(), &model_id),
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, created_agent).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("agent create failed: {e}"),
    }
    let transport = runtime.transport();
    let session = VizierSession(
        "nancy".into(),
        VizierChannelId::HTTP("e2e".into(), "collections".into()),
        Some("one".into()),
    );

    // 1. The reply comes from the real model behind the collection.
    assert_eq!(reply(transport, &session, "hello").await.unwrap(), "old answer");
    assert!(first.requests_for("one") > 0);

    // 2. Changing the real model applies to the next message while a running reply finishes on
    //    the old one.
    first.set_delay(Duration::from_millis(600));
    let before = first.requests_for("one");
    let running_transport = transport.clone();
    let running_session = session.clone();
    let running = tokio::spawn(async move {
        reply(&running_transport, &running_session, "slow hello").await
    });
    for _ in 0..100 {
        if first.requests_for("one") > before {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    collections_service::update(
        runtime.deps(),
        &owner,
        created.id.as_str(),
        CollectionBody {
            name: "Team models".into(),
            models: Some(vec![CollectionModel {
                id: model_id.clone(),
                name: "Everyday".into(),
                kind: CollectionKind::Chat,
                steps: vec![RealModel::new(ProviderId::new("second").unwrap(), "two")],
                rules: vec![],
                reader: None,
            }]),
        },
        true,
    )
    .await
    .unwrap();
    assert_eq!(running.await.unwrap().unwrap(), "old answer");
    let second_before = second.requests_for("two");
    assert_eq!(reply(transport, &session, "after change").await.unwrap(), "new answer");
    assert!(second.requests_for("two") > second_before);

    // 3. Renaming the collection and the model changes nothing for the agent.
    collections_service::update(
        runtime.deps(),
        &owner,
        created.id.as_str(),
        CollectionBody {
            name: "Our models".into(),
            models: Some(vec![CollectionModel {
                id: model_id.clone(),
                name: "Daily".into(),
                kind: CollectionKind::Chat,
                steps: vec![RealModel::new(ProviderId::new("second").unwrap(), "two")],
                rules: vec![],
                reader: None,
            }]),
        },
        true,
    )
    .await
    .unwrap();
    let second_before = second.requests_for("two");
    assert_eq!(reply(transport, &session, "after rename").await.unwrap(), "new answer");
    assert!(second.requests_for("two") > second_before);

    // 4. A deleted collection names that it no longer exists, and the agent still starts.
    collections_service::remove(runtime.deps(), &owner, created.id.as_str(), true)
        .await
        .unwrap();
    restart(&runtime, "nancy").await;
    let error = reply(transport, &session, "after delete").await.unwrap_err();
    assert!(error.contains("no longer exists"), "{error}");

    runtime.shutdown().await.unwrap();
}

fn status_reply(status: u16, body: &str) -> Reply {
    Reply::Status {
        status,
        body: body.into(),
    }
}

async fn fallback_runtime(
    fail_replies: Option<Vec<Reply>>,
) -> (
    VizierRuntime,
    tempfile::TempDir,
    Option<FakeProvider>,
    FakeProvider,
) {
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    let fail_provider = match fail_replies {
        Some(replies) => Some(FakeProvider::start(replies).await),
        None => None,
    };
    let fail_url = fail_provider
        .as_ref()
        .map(|p| p.base_url())
        .unwrap_or_else(|| "http://127.0.0.1:9/v1".into());
    custom_provider(&runtime, "fail", fail_url, "bad").await;
    let ok = FakeProvider::always_text("fallback answer").await;
    custom_provider(&runtime, "ok", ok.base_url(), "good").await;
    (runtime, dir, fail_provider, ok)
}

async fn collection_agent(runtime: &VizierRuntime) -> (ProviderId, String, VizierSession) {
    let created = collection_with_steps(runtime, vec![("fail", "bad"), ("ok", "good")]).await;
    let model_id = created.models[0].id.clone();
    create_agent(
        runtime,
        "nancy",
        fast_agent_config(created.id.clone(), &model_id),
    )
    .await;
    let session = titled_session(runtime, "nancy").await;
    (created.id, model_id, session)
}

#[tokio::test(flavor = "multi_thread")]
async fn each_cause_that_moves_on_falls_back_and_a_refusal_does_not() {
    let cases: Vec<(&str, Option<Reply>, Cause)> = vec![
        (
            "429",
            Some(status_reply(429, r#"{"error":{"message":"slow down"}}"#)),
            Cause::RateLimited,
        ),
        (
            "503",
            Some(status_reply(503, r#"{"error":{"message":"overloaded"}}"#)),
            Cause::Unavailable,
        ),
        ("closed port", None, Cause::Unavailable),
        ("never answers", Some(Reply::Never), Cause::Unavailable),
        (
            "401",
            Some(status_reply(401, r#"{"error":{"message":"Incorrect API key provided"}}"#)),
            Cause::KeyRejected,
        ),
        (
            "402",
            Some(status_reply(402, r#"{"error":{"message":"Insufficient credits"}}"#)),
            Cause::NoCredit,
        ),
        (
            "404",
            Some(status_reply(404, r#"{"error":{"message":"model not found"}}"#)),
            Cause::Missing,
        ),
        (
            "context length",
            Some(status_reply(
                400,
                r#"{"error":{"message":"This model's maximum context length is 128000 tokens"}}"#,
            )),
            Cause::TooLong,
        ),
    ];

    for (label, reply, expected) in cases {
        let replies = reply.map(|r| vec![r.clone(), r.clone(), r.clone()]);
        let (runtime, _dir, fail_provider, ok) = fallback_runtime(replies).await;
        let (_collection, _model, session) = collection_agent(&runtime).await;
        let (content, stats) = reply_with_stats(runtime.transport(), &session, "hello")
            .await
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        assert_eq!(content, "fallback answer", "{label}");
        let route = stats.expect("stats").route.expect("a route through the collection");
        assert_eq!(
            route.chosen,
            RealModel::new(ProviderId::new("fail").unwrap(), "bad"),
            "{label}"
        );
        match route.reason {
            Some(RouteReason::Fallback { from, cause }) => {
                assert_eq!(from, route.chosen, "{label}");
                assert_eq!(cause, expected, "{label}");
            }
            other => panic!("{label}: expected a fallback reason, got {other:?}"),
        }
        if let Some(provider) = &fail_provider {
            assert!(provider.requests_for("bad") > 0, "{label}: the failing model was tried");
        }
        assert!(ok.requests_for("good") > 0, "{label}: the fallback answered");
        runtime.shutdown().await.unwrap();
    }

    for (label, failure_reply) in [
        (
            "moderation",
            status_reply(
                403,
                r#"{"error":{"message":"blocked by our moderation system","code":"content_policy_violation"}}"#,
            ),
        ),
        ("other 400", status_reply(400, r#"{"error":{"message":"bad parameter"}}"#)),
    ] {
        let (runtime, _dir, _fail_provider, ok) = fallback_runtime(Some(vec![failure_reply])).await;
        let (_collection, _model, session) = collection_agent(&runtime).await;
        let err = reply(runtime.transport(), &session, "hello").await.unwrap_err();
        assert!(!err.is_empty(), "{label}");
        assert_eq!(ok.requests_for("good"), 0, "{label}: a refusal tries no other model");
        runtime.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn when_every_model_fails_the_error_lists_each_model_and_cause() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    let first = FakeProvider::start(vec![status_reply(503, "overloaded")]).await;
    let second = FakeProvider::start(vec![status_reply(401, "bad key")]).await;
    custom_provider(&runtime, "fail1", first.base_url(), "bad1").await;
    custom_provider(&runtime, "fail2", second.base_url(), "bad2").await;
    let created = collection_with_steps(&runtime, vec![("fail1", "bad1"), ("fail2", "bad2")]).await;
    create_agent(
        &runtime,
        "nancy",
        fast_agent_config(created.id.clone(), &created.models[0].id),
    )
    .await;
    let session = titled_session(&runtime, "nancy").await;
    let err = reply(runtime.transport(), &session, "hello").await.unwrap_err();
    assert!(err.contains("fail1/bad1"), "{err}");
    assert!(err.contains("unavailable"), "{err}");
    assert!(err.contains("fail2/bad2"), "{err}");
    assert!(err.contains("key_rejected"), "{err}");
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_model_is_passed_over_and_a_restart_clears_the_pause() {
    let (runtime, _dir, fail, ok) = fallback_runtime(Some(vec![
        status_reply(503, "overloaded"),
        Reply::Text("after restart".into()),
    ]))
    .await;
    let (_collection, _model, session) = collection_agent(&runtime).await;

    assert_eq!(reply(runtime.transport(), &session, "one").await.unwrap(), "fallback answer");
    let fail_before = fail.as_ref().unwrap().requests_for("bad");
    assert!(fail_before > 0);
    let ok_before = ok.requests_for("good");

    assert_eq!(reply(runtime.transport(), &session, "two").await.unwrap(), "fallback answer");
    assert_eq!(
        fail.as_ref().unwrap().requests_for("bad"),
        fail_before,
        "a paused model gets no request while another is left"
    );
    assert!(ok.requests_for("good") > ok_before);

    restart(&runtime, "nancy").await;
    assert_eq!(
        reply(runtime.transport(), &session, "three").await.unwrap(),
        "after restart",
        "a restart clears pauses"
    );
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn all_paused_models_are_tried_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    let first = FakeProvider::start(vec![
        status_reply(503, "overloaded"),
        Reply::Text("first ok".into()),
    ])
    .await;
    let second = FakeProvider::start(vec![
        status_reply(503, "overloaded"),
        Reply::Text("second ok".into()),
    ])
    .await;
    custom_provider(&runtime, "first", first.base_url(), "a").await;
    custom_provider(&runtime, "second", second.base_url(), "b").await;
    let created = collection_with_steps(&runtime, vec![("first", "a"), ("second", "b")]).await;
    create_agent(
        &runtime,
        "nancy",
        fast_agent_config(created.id.clone(), &created.models[0].id),
    )
    .await;
    let session = titled_session(&runtime, "nancy").await;

    let err = reply(runtime.transport(), &session, "one").await.unwrap_err();
    assert!(err.contains("first/a") && err.contains("second/b"), "{err}");
    let second_before = second.requests_for("b");
    assert_eq!(reply(runtime.transport(), &session, "two").await.unwrap(), "first ok");
    assert_eq!(
        second.requests_for("b"),
        second_before,
        "the first paused model answered, so the second was not tried"
    );
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_direct_choice_of_a_paused_model_reaches_it() {
    let (runtime, _dir, fail, _ok) = fallback_runtime(Some(vec![
        status_reply(503, "overloaded"),
        Reply::Text("direct ok".into()),
    ]))
    .await;
    let (_collection, _model, session) = collection_agent(&runtime).await;
    assert_eq!(reply(runtime.transport(), &session, "one").await.unwrap(), "fallback answer");
    assert!(fail.as_ref().unwrap().requests_for("bad") > 0, "the model is paused now");

    create_agent(
        &runtime,
        "direct",
        fast_agent_config(ProviderId::new("fail").unwrap(), "bad"),
    )
    .await;
    let direct_session = titled_session(&runtime, "direct").await;
    assert_eq!(
        reply(runtime.transport(), &direct_session, "hello").await.unwrap(),
        "direct ok",
        "a pause does not affect a person's direct choice"
    );
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failure_after_a_tool_call_moves_on_without_the_first_models_reasoning() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    let raw = serde_json::json!({
        "id": "chatcmpl-1",
        "object": "chat.completion",
        "created": 0,
        "model": "one",
        "choices": [{
            "index": 0,
            "finish_reason": "tool_calls",
            "message": {
                "role": "assistant",
                "content": "",
                "reasoning_content": "secret thought of first",
                "reasoning_details": [{"type": "reasoning.text", "text": "secret thought of first"}],
                "tool_calls": [{
                    "id": "call_think",
                    "type": "function",
                    "function": {"name": "think", "arguments": "{\"thought\":\"plan\"}"}
                }]
            }
        }],
        "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}
    });
    let first = FakeProvider::start(vec![
        Reply::Raw(raw),
        status_reply(503, "overloaded"),
    ])
    .await;
    let second = FakeProvider::always_text("second wrote answer").await;
    custom_provider(&runtime, "first", first.base_url(), "one").await;
    custom_provider(&runtime, "second", second.base_url(), "two").await;
    let created = collection_with_steps(&runtime, vec![("first", "one"), ("second", "two")]).await;
    create_agent(
        &runtime,
        "nancy",
        fast_agent_config(created.id.clone(), &created.models[0].id),
    )
    .await;
    let session = titled_session(&runtime, "nancy").await;

    let (content, stats) = reply_with_stats(runtime.transport(), &session, "hello")
        .await
        .unwrap();
    assert_eq!(content, "second wrote answer");
    let stats = stats.expect("stats");
    assert_eq!(stats.provider, Some(ProviderId::new("second").unwrap()));
    assert_eq!(stats.model.as_deref(), Some("two"));
    assert!(matches!(
        stats.route.and_then(|r| r.reason),
        Some(RouteReason::Fallback { cause: Cause::Unavailable, .. })
    ));

    // The second model's request has the finished tool step and no reasoning or provider data of
    // the first.
    let bodies: Vec<String> = second
        .requests()
        .into_iter()
        .filter(|r| r.model() == Some("two"))
        .map(|r| r.body.to_string())
        .collect();
    assert!(!bodies.is_empty());
    for body in &bodies {
        assert!(!body.contains("secret thought of first"), "{body}");
        assert!(!body.contains("reasoning_details"), "{body}");
    }
    assert!(bodies.iter().any(|b| b.contains("call_think")), "the finished step is kept");

    // The tool ran once and the history names the writer of each step.
    let history = runtime
        .deps()
        .storage
        .list_session_history(session.clone(), None, None, None)
        .await
        .unwrap();
    let calls = history
        .iter()
        .filter(|h| matches!(&h.content, SessionHistoryContent::ToolCall { name, .. } if name == "think"))
        .count();
    let results = history
        .iter()
        .filter(|h| matches!(&h.content, SessionHistoryContent::ToolResult { call_id, .. } if call_id == "call_think"))
        .count();
    assert_eq!(calls, 1, "the tool call is recorded once");
    assert_eq!(results, 1, "the tool result is recorded once");
    assert!(
        history.iter().any(|h| matches!(
            &h.content,
            SessionHistoryContent::Reasoning { provider, model, text }
                if provider == "first" && model == "one" && text.contains("secret thought of first")
        )),
        "the first model's step is saved under its own writer"
    );
    runtime.shutdown().await.unwrap();
}

async fn routing_setup(
    reader_replies: Vec<Reply>,
    code_replies: Option<Vec<Reply>>,
) -> (VizierRuntime, FakeProvider, FakeProvider, FakeProvider, VizierSession) {
    let usual = FakeProvider::always_text("usual answer").await;
    let code = match code_replies {
        Some(replies) => FakeProvider::start(replies).await,
        None => FakeProvider::always_text("code answer").await,
    };
    let reader = FakeProvider::start(reader_replies).await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    custom_provider(&runtime, "usual", usual.base_url(), "u").await;
    custom_provider(&runtime, "code", code.base_url(), "c").await;
    custom_provider(&runtime, "reader", reader.base_url(), "r").await;
    let created = collections_service::create(
        runtime.deps(),
        &admin(),
        CollectionBody {
            name: "Team models".into(),
            models: Some(vec![CollectionModel {
                id: String::new(),
                name: "Everyday".into(),
                kind: CollectionKind::Chat,
                steps: vec![RealModel::new(ProviderId::new("usual").unwrap(), "u")],
                rules: vec![Rule {
                    when: RuleWhen::Topic,
                    topic: Some("writing or reviewing code".into()),
                    r#use: RealModel::new(ProviderId::new("code").unwrap(), "c"),
                }],
                reader: Some(RealModel::new(ProviderId::new("reader").unwrap(), "r")),
            }]),
        },
    )
    .await
    .unwrap();
    create_agent(
        &runtime,
        "nancy",
        fast_agent_config(created.id.clone(), &created.models[0].id),
    )
    .await;
    let session = titled_session(&runtime, "nancy").await;
    (runtime, usual, code, reader, session)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_topic_rule_picks_a_model_and_a_follow_up_keeps_it() {
    let (runtime, _usual, code, reader, session) =
        routing_setup(vec![
            Reply::Token("1".into()),
            Reply::Token("F".into()),
        ], None)
        .await;

    let (content, stats) = reply_with_stats(runtime.transport(), &session, "please review my code")
        .await
        .unwrap();
    assert_eq!(content, "code answer");
    let stats = stats.expect("stats");
    assert_eq!(stats.provider, Some(ProviderId::new("code").unwrap()));
    let route = stats.route.expect("route");
    assert_eq!(route.chosen, RealModel::new(ProviderId::new("code").unwrap(), "c"));
    assert_eq!(
        route.reason,
        Some(RouteReason::Rule {
            when: RuleWhen::Topic,
            topic: Some("writing or reviewing code".into())
        })
    );
    assert!(reader.requests_for("r") >= 1);
    assert!(code.requests_for("c") >= 1);

    let reader_before = reader.requests_for("r");
    let (content, stats) = reply_with_stats(runtime.transport(), &session, "ok, go on")
        .await
        .unwrap();
    assert_eq!(content, "code answer", "F keeps the earlier choice");
    let route = stats.expect("stats").route.expect("route");
    assert_eq!(route.chosen, RealModel::new(ProviderId::new("code").unwrap(), "c"));
    assert_eq!(
        reader.requests_for("r"),
        reader_before + 1,
        "the reader is asked once for the second message"
    );
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_topic_rule_falls_back_to_the_usual_model_when_the_reader_is_unsure_or_fails() {
    for (label, reply) in [
        ("0", Reply::Token("0".into())),
        ("nonsense", Reply::Token("maybe".into())),
        ("error", status_reply(500, "reader is down")),
        ("no answer", Reply::Never),
    ] {
        let (runtime, usual, code, reader, session) = routing_setup(vec![reply], None).await;
        let (content, stats) = reply_with_stats(runtime.transport(), &session, "please review my code")
            .await
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        assert_eq!(content, "usual answer", "{label}: the usual model answers");
        let route = stats.expect("stats").route.expect("route");
        assert_eq!(
            route.chosen,
            RealModel::new(ProviderId::new("usual").unwrap(), "u"),
            "{label}"
        );
        assert!(route.reason.is_none(), "{label}: nothing extra");
        assert!(reader.requests_for("r") >= 1, "{label}: the reader was asked");
        assert_eq!(code.requests_for("c"), 0, "{label}: the rule's model was not called");
        assert!(usual.requests_for("u") >= 1);
        runtime.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_keeps_the_rules_chosen_model_even_after_a_fallback_answered() {
    let (runtime, usual, code, reader, session) = routing_setup(
        vec![Reply::Token("1".into()), Reply::Token("F".into())],
        Some(vec![status_reply(503, "overloaded")]),
    )
    .await;
    let (content, stats) = reply_with_stats(runtime.transport(), &session, "please review my code")
        .await
        .unwrap();
    assert_eq!(content, "usual answer", "the fallback wrote the reply");
    let route = stats.expect("stats").route.expect("route");
    assert_eq!(
        route.chosen,
        RealModel::new(ProviderId::new("code").unwrap(), "c"),
        "chosen is what the rule picked, before the fallback"
    );
    assert!(matches!(
        route.reason,
        Some(RouteReason::Fallback { cause: Cause::Unavailable, .. })
    ));

    let code_before = code.requests_for("c");
    let (content, stats) = reply_with_stats(runtime.transport(), &session, "ok, go on")
        .await
        .unwrap();
    assert_eq!(content, "usual answer");
    let route = stats.expect("stats").route.expect("route");
    assert_eq!(
        route.chosen,
        RealModel::new(ProviderId::new("code").unwrap(), "c"),
        "F keeps route.chosen, not the model a fallback answered with"
    );
    assert_eq!(
        code.requests_for("c"),
        code_before,
        "the failed model is paused and not tried again"
    );
    assert!(usual.requests_for("u") >= 2);
    assert!(reader.requests_for("r") >= 2);
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chosen_model_stays_the_same_through_a_multi_step_reply() {
    let (runtime, usual, code, reader, session) = routing_setup(
        vec![Reply::Token("1".into())],
        Some(vec![
            Reply::Tool {
                name: "think".into(),
                arguments: serde_json::json!({"thought": "plan"}),
            },
            Reply::Text("code done".into()),
        ]),
    )
    .await;
    let (content, stats) = reply_with_stats(runtime.transport(), &session, "write me some code")
        .await
        .unwrap();
    assert_eq!(content, "code done");
    let stats = stats.expect("stats");
    assert_eq!(stats.provider, Some(ProviderId::new("code").unwrap()));
    assert_eq!(stats.model.as_deref(), Some("c"));
    assert_eq!(reader.requests_for("r"), 1, "the reader is asked once per message");
    assert_eq!(code.requests_for("c"), 2, "both steps went to the chosen model");
    assert_eq!(usual.requests_for("u"), 0, "the usual model was never asked");
    runtime.shutdown().await.unwrap();
}

async fn image_provider(runtime: &VizierRuntime, id: &str, base_url: String) {
    runtime
        .deps()
        .storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::new(id).unwrap(),
            credentials: ProviderCredentials {
                api_key: Some("test-key".into()),
                base_url: Some(base_url),
                ..Default::default()
            },
        })
        .await
        .unwrap();
}

async fn image_collection(
    runtime: &VizierRuntime,
    name: &str,
    steps: Vec<(&str, &str)>,
    rules: Vec<Rule>,
) -> (ProviderId, String) {
    let created = collections_service::create(
        runtime.deps(),
        &admin(),
        CollectionBody {
            name: name.into(),
            models: Some(vec![CollectionModel {
                id: String::new(),
                name: "Pictures".into(),
                kind: CollectionKind::Image,
                steps: steps
                    .into_iter()
                    .map(|(provider, model)| RealModel::new(ProviderId::new(provider).unwrap(), model))
                    .collect(),
                rules,
                reader: None,
            }]),
        },
    )
    .await
    .unwrap();
    (created.id, created.models[0].id.clone())
}

fn image_settings(id: ProviderId, model: String) -> ImageGenToolSettings {
    ImageGenToolSettings {
        collection: Some(ImageGenCollection { id, model }),
        ..Default::default()
    }
}

const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

#[tokio::test(flavor = "multi_thread")]
async fn an_image_fallback_saves_one_file_and_bills_the_model_that_drew() {
    let first = FakeProvider::start(vec![status_reply(503, r#"{"error":{"message":"overloaded"}}"#)]).await;
    let second = FakeProvider::start(vec![Reply::Image(PNG.to_vec())]).await;
    let chat = FakeProvider::start(vec![
        Reply::Tool {
            name: "execute_python".into(),
            arguments: serde_json::json!({
                "code": "image_generate(prompt=\"a fox\", filename=\"fox.png\")",
                "intent": "draw a fox"
            }),
        },
        Reply::Text("drawn".into()),
    ])
    .await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    image_provider(&runtime, "openai", first.base_url()).await;
    image_provider(&runtime, "openrouter", second.base_url()).await;
    custom_provider(&runtime, "chat", chat.base_url(), "one").await;
    let (collection_id, model_id) = image_collection(
        &runtime,
        "Pictures",
        vec![("openai", "gpt-image-1"), ("openrouter", "img-two")],
        vec![],
    )
    .await;
    let mut config = fast_agent_config(ProviderId::new("chat").unwrap(), "one");
    config.tools.image_gen = ToolConfig {
        enabled: true,
        settings: image_settings(collection_id, model_id),
    };
    create_agent(&runtime, "nancy", config).await;
    let session = titled_session(&runtime, "nancy").await;
    let since = vizier_core::time::now() - chrono::Duration::minutes(1);
    assert_eq!(reply(runtime.transport(), &session, "draw a fox").await.unwrap(), "drawn");

    let files = runtime.deps().storage.list_session_files(&session).await.unwrap();
    assert_eq!(files.len(), 1, "only one image is saved");
    assert_eq!(files[0].filename, "fox.png");
    assert_eq!(first.request_count(), 1);
    assert_eq!(second.request_count(), 1);

    // Usage is recorded under the model that drew, once.
    let mut image_rows = Vec::new();
    for _ in 0..60 {
        image_rows = runtime
            .deps()
            .storage
            .usage_groups_since(&["nancy".into()], since)
            .await
            .unwrap()
            .into_iter()
            .filter(|g| g.kind == UsageKind::Image)
            .collect();
        if !image_rows.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(image_rows.len(), 1, "{image_rows:?}");
    assert_eq!(image_rows[0].provider, "openrouter");
    assert_eq!(image_rows[0].model, "img-two");
    assert_eq!(image_rows[0].units.images, 1);
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_image_refusal_tries_nothing_more_and_size_is_dropped_only_when_unknown() {
    let refused = FakeProvider::start(vec![status_reply(400, r#"{"error":{"message":"content policy"}}"#)]).await;
    let spare = FakeProvider::start(vec![Reply::Image(PNG.to_vec()); 4]).await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    image_provider(&runtime, "openai", refused.base_url()).await;
    image_provider(&runtime, "openrouter", spare.base_url()).await;

    // Refusal: nothing after the first model is called.
    let (id, model) = image_collection(&runtime, "Refusal", vec![("openai", "gpt-image-1"), ("openrouter", "img-two")], vec![]).await;
    let image_gen_handle = VizierImageGen::new(&image_settings(id, model), runtime.deps(), "drawer").await.unwrap();
    let scope = vizier_core::agents::agent::model::usage::UsageScope::media(None);
    let error = image_gen_handle.generate_detailed("forbidden", None, &[], &scope).await.err().expect("refused");
    assert!(error.to_string().contains("content policy"), "{error}");
    assert_eq!(spare.request_count(), 0);

    // A size tier OpenRouter understands is sent as given.
    let (id, model) = image_collection(&runtime, "OpenRouter size", vec![("openrouter", "img-two")], vec![]).await;
    let image_gen_handle = VizierImageGen::new(&image_settings(id, model), runtime.deps(), "drawer").await.unwrap();
    image_gen_handle.generate_detailed("a fox", Some("landscape"), &[], &scope).await.unwrap();
    let body = spare.requests().last().unwrap().body.clone();
    assert_eq!(body.get("size").and_then(|v| v.as_str()), Some("landscape"), "{body}");

    // OpenAI doesn't understand a size tier, so the requested one is dropped.
    let openai = FakeProvider::start(vec![Reply::Image(PNG.to_vec())]).await;
    image_provider(&runtime, "openai", openai.base_url()).await;
    let (id, model) = image_collection(&runtime, "OpenAI size", vec![("openai", "gpt-image-1")], vec![]).await;
    let image_gen_handle = VizierImageGen::new(&image_settings(id, model), runtime.deps(), "drawer").await.unwrap();
    image_gen_handle.generate_detailed("a fox", Some("landscape"), &[], &scope).await.unwrap();
    let body = openai.requests().last().unwrap().body.clone();
    assert_eq!(body.get("size").and_then(|v| v.as_str()), Some("256x256"), "{body}");
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn image_reference_rules_and_models_that_take_none_are_skipped() {
    let rule_first = FakeProvider::always_text("never").await;
    let rule_second = FakeProvider::start(vec![Reply::Image(PNG.to_vec())]).await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    image_provider(&runtime, "openai", rule_first.base_url()).await;
    image_provider(&runtime, "openrouter", rule_second.base_url()).await;
    let refs = vec![ReferenceImage { mime: "image/png".into(), data: PNG.to_vec() }];
    let scope = vizier_core::agents::agent::model::usage::UsageScope::media(None);

    // A references rule picks the OpenRouter model.
    let rules = vec![Rule {
        when: RuleWhen::References,
        topic: None,
        r#use: RealModel::new(ProviderId::new("openrouter").unwrap(), "img-two"),
    }];
    let (id, model) = image_collection(
        &runtime,
        "Rule",
        vec![("openai", "gpt-image-1"), ("openrouter", "img-two")],
        rules,
    )
    .await;
    let image_gen_handle = VizierImageGen::new(&image_settings(id, model), runtime.deps(), "drawer").await.unwrap();
    let out = image_gen_handle.generate_detailed("restyle", None, &refs, &scope).await.unwrap();
    assert_eq!(out.drawn_by.unwrap().provider.as_str(), "openrouter");
    assert!(out.because.is_some());
    assert_eq!(rule_first.request_count(), 0, "the rule chose first");

    // A model that takes no reference images is skipped, never called without them.
    let take_none = FakeProvider::start(vec![Reply::Image(PNG.to_vec())]).await;
    image_provider(&runtime, "openai", take_none.base_url()).await;
    let other = FakeProvider::start(vec![Reply::Image(PNG.to_vec())]).await;
    image_provider(&runtime, "openrouter", other.base_url()).await;
    let (id, model) = image_collection(&runtime, "Skip none", vec![("openai", "dall-e-3"), ("openrouter", "img-two")], vec![]).await;
    let image_gen_handle = VizierImageGen::new(&image_settings(id, model), runtime.deps(), "drawer").await.unwrap();
    image_gen_handle.generate_detailed("restyle", None, &refs, &scope).await.unwrap();
    assert_eq!(take_none.request_count(), 0);
    assert_eq!(other.request_count(), 1);

    // When every model takes fewer references than given, the call is an error.
    let none_first = FakeProvider::start(vec![Reply::Image(PNG.to_vec())]).await;
    let none_second = FakeProvider::start(vec![Reply::Image(PNG.to_vec())]).await;
    image_provider(&runtime, "openai", none_first.base_url()).await;
    image_provider(&runtime, "openrouter", none_second.base_url()).await;
    // xAI takes one reference, so two references make even that model unable; both are known.
    let (id, model) = image_collection(&runtime, "None able", vec![("openai", "dall-e-3"), ("openai", "dall-e-2")], vec![]).await;
    let image_gen_handle = VizierImageGen::new(&image_settings(id, model), runtime.deps(), "drawer").await.unwrap();
    let error = image_gen_handle.generate_detailed("restyle", None, &refs, &scope).await.err().expect("no model able");
    assert!(error.to_string().contains("no image model"), "{error}");
    assert_eq!(none_first.request_count(), 0);
    assert_eq!(none_second.request_count(), 0);
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_limit_stops_chat_and_lifting_it_restores_it_without_a_restart() {
    let ok = FakeProvider::always_text("allowed answer").await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    custom_provider(&runtime, "ok", ok.base_url(), "good").await;
    let created = collection_with_steps(&runtime, vec![("ok", "good")]).await;
    let storage = &runtime.deps().storage;
    let role = storage.create_role("limited", vec![], false).await.unwrap();
    storage.update_role_models(&role.role_id, Some(vec![])).await.unwrap();
    let user = storage.create_user("limited-user", "unused", &role.role_id).await.unwrap();
    let mut config = fast_agent_config(created.id.clone(), &created.models[0].id);
    config.owner_id = Some(user.user_id.clone());
    create_agent(&runtime, "limited", config).await;
    let session = titled_session(&runtime, "limited").await;

    // The collection is not allowed: chat refuses with model_not_allowed.
    let refused = reply(runtime.transport(), &session, "hello").await.unwrap_err();
    assert!(refused.contains("is not allowed for this role"), "{refused}");

    // Lifting the limit lets chat run on the same agent without a restart.
    storage
        .update_role_models(&role.role_id, Some(vec![created.id.clone()]))
        .await
        .unwrap();
    assert_eq!(reply(runtime.transport(), &session, "hello").await.unwrap(), "allowed answer");

    // A reply in progress finishes after the limit is saved; the next message stops.
    ok.set_delay(Duration::from_millis(250));
    let before = ok.requests_for("good");
    let running = tokio::spawn({
        let runtime_transport = runtime.transport().clone();
        let running_session = session.clone();
        async move { reply(&runtime_transport, &running_session, "slow hello").await }
    });
    for _ in 0..100 {
        if ok.requests_for("good") > before {
            break;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    storage.update_role_models(&role.role_id, Some(vec![])).await.unwrap();
    assert_eq!(running.await.unwrap().unwrap(), "allowed answer");
    let refused_again = reply(runtime.transport(), &session, "after the change").await.unwrap_err();
    assert!(refused_again.contains("is not allowed for this role"), "{refused_again}");
    runtime.shutdown().await.unwrap();
}
