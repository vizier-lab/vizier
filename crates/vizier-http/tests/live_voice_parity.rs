//! A sentence said in a call reaches the agent as the same message typed would, and is refused for
//! the same reasons.
//!
//! The test is the agent: it reads what arrives in the agent's inbox, and hears the same words
//! whatever is said.

use std::time::Duration;

use serde_json::{Value, json};
use vizier_core::{
    auth::{AuthMethod, Principal},
    config::{VizierConfig, provider::ProviderId},
    live_voice::{CHUNK_BYTES, FORMAT, SAMPLE_RATE},
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{
        AgentConfig, ProviderCredentials, ProviderEntry, VizierRequest, VizierRequestContent, WEBUI_CHANNEL_ID,
    },
    service::Services,
    storage::{agent::AgentStorage, provider::ProviderStorage, user::UserStorage},
    transport::Inbox,
};
use vizier_http::topic::TopicConnection;

const HEARD: &str = "dummyplug transcript";

struct Call {
    topic: TopicConnection,
    frames: flume::Receiver<Value>,
    inbox: Inbox,
    runtime: VizierRuntime,
    said: usize,
    _dir: tempfile::TempDir,
}

/// Who opens the call.
enum Caller {
    Admin,
    /// May talk to the agent, and not choose its model.
    Member,
    /// A key limited to live voice.
    Key,
}

async fn call(caller: Caller) -> Call {
    call_on(caller, true).await
}

/// A call whose agent's worker recognises what is said, or never answers.
async fn call_on(caller: Caller, answers: bool) -> Call {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let deps = runtime.deps().clone();
    deps.storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::ANTHROPIC,
            credentials: ProviderCredentials { api_key: Some("unused".into()), ..Default::default() },
        })
        .await
        .unwrap();
    let agent: AgentConfig = serde_json::from_value(json!({
        "name": "listener", "owner_id": null, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": { "timeout": "30s", "stt": { "enabled": true, "settings": { "provider": "dummyplug" } } },
        "silent_read_initiative_chance": 0.0, "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap();
    deps.storage.create_agent("listener", &agent).await.unwrap();
    let inbox = deps.transport.register_agent("listener".into()).await;
    // The agent's worker, which hears the same words in every recording.
    let mut worker = deps.transport.serve_agent_commands_for("listener").await.unwrap();
    tokio::spawn(async move {
        while let Some(command) = worker.recv().await {
            match command {
                vizier_core::schema::AgentCommand::Transcribe { resp, .. } if answers => {
                    let _ = resp.send(Ok(HEARD.into()));
                }
                unanswered => {
                    tokio::spawn(async move {
                        std::future::pending::<()>().await;
                        drop(unanswered);
                    });
                }
            }
        }
    });

    let role = match caller {
        Caller::Admin => deps.storage.create_role("system", vec![], true).await,
        _ => {
            let may = vec!["agents:view_all".into(), "settings:api_keys".into()];
            deps.storage.create_role("member", may, false).await
        }
    }
    .unwrap();
    let user = deps.storage.create_user("olive", "", &role.role_id).await.unwrap();
    let services = Services::new(deps.clone());
    let mut who: Principal = services.resolve(&user.user_id, AuthMethod::Desktop).await.unwrap();
    if matches!(caller, Caller::Key) {
        let (key, _) = vizier_core::service::api_keys::create_scoped(&services, &who, "phone", None, None).await.unwrap();
        who = services
            .resolve(&user.user_id, AuthMethod::ApiKey { scoped: true, key_id: Some(key.id), expires_at: None })
            .await
            .unwrap();
    }

    let (out, frames) = flume::unbounded();
    let limits = vizier_http::api::v1::agents::channel::ClientLimits::standard();
    let mut topic = TopicConnection::open_on(&deps, limits, &who, "listener", WEBUI_CHANNEL_ID, "t-1", out).await.unwrap();
    tokio::spawn(topic.outbound().unwrap().run());
    Call { topic, frames, inbox, runtime, said: 0, _dir: dir }
}

impl Call {
    /// The upload is the caller's, as if they had sent it.
    async fn owned(&self, file_id: &str) {
        use vizier_core::storage::upload::UploadStorage;
        let storage = &self.runtime.deps().storage;
        let olive = storage.get_user("olive").await.unwrap().unwrap();
        storage.set_upload_owner(file_id, &olive.user_id).await.unwrap();
    }

    async fn start(&mut self, client: Value) {
        self.topic.handle_inbound(json!({ "live_voice_start": client })).await;
        assert_eq!(self.frame("state").await["state"], "listening");
    }

    /// The next live voice frame of this type, whatever comes before it.
    async fn frame(&self, kind: &str) -> Value {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let frame = self.frames.recv_async().await.unwrap();
                if frame["live_voice"]["type"] == kind {
                    return frame["live_voice"].clone();
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("no {kind} frame"))
    }

    /// Say one sentence, long enough to be one, whose end frame carries `extras`.
    async fn say(&mut self, extras: Value) -> Value {
        self.finish_a_sentence(extras).await;
        self.frame("transcript").await
    }

    async fn finish_a_sentence(&mut self, extras: Value) {
        use base64::Engine as _;
        self.said += 1;
        let id = format!("u-{}", self.said);
        self.topic.handle_inbound(json!({ "live_voice_speech_start": { "utterance_id": id } })).await;
        let chunk = base64::engine::general_purpose::STANDARD.encode(vec![0u8; CHUNK_BYTES]);
        for seq in 0..5 {
            let audio = json!({ "utterance_id": id, "seq": seq, "sample_rate": SAMPLE_RATE, "format": FORMAT, "base64": chunk });
            self.topic.handle_inbound(json!({ "live_voice_audio": audio })).await;
        }
        let mut end = extras;
        end["utterance_id"] = id.into();
        self.topic.handle_inbound(json!({ "live_voice_utterance_end": end })).await;
    }

    async fn type_out(&self, extras: &Value) {
        let mut frame = json!({ "timestamp": "2026-12-26T10:00:00Z", "user": "x", "metadata": null, "content": { "chat": HEARD } });
        for (key, value) in extras.as_object().unwrap() {
            frame[key] = value.clone();
        }
        self.topic.handle_inbound(frame).await;
    }

    async fn received(&self) -> VizierRequest {
        tokio::time::timeout(Duration::from_secs(5), self.inbox.recv_request())
            .await
            .expect("the message reaches the agent")
            .expect("the inbox is open")
            .request
    }

    async fn nothing_received(&self) {
        let quiet = tokio::time::timeout(Duration::from_millis(200), self.inbox.recv_request()).await;
        assert!(quiet.is_err(), "nothing was sent to the agent");
    }

    async fn model(&self) -> String {
        let models = vizier_core::service::catalogue::list_models(self.runtime.deps(), "anthropic", false, None).await.unwrap();
        models[0].id.clone()
    }

    async fn upload(&self) -> Value {
        let file = self.runtime.deps().file_manager.upload("plan.txt", b"the plan".to_vec()).await.unwrap();
        self.owned(&file.id).await;
        json!({ "filename": "plan.txt", "content": { "local": file.url } })
    }
}

fn tool(name: &str) -> Value {
    json!({ "name": name, "description": "Open a page", "input_schema": { "type": "object" } })
}

fn tool_names(request: &VizierRequest) -> Vec<String> {
    request.client.iter().flat_map(|c| c.tools.iter().map(|t| t.name.clone())).collect()
}

/// `VizierRequest` is taken apart field by field, without `..`: a new field does not compile here
/// until someone decides whether a spoken message carries it.
#[tokio::test(flavor = "multi_thread")]
async fn a_spoken_message_is_the_typed_one() {
    let mut call = call(Caller::Admin).await;
    let extras = json!({
        "client_tools": [tool("browser_open")],
        "client_context": ["This client draws diagrams."],
        "model_override": { "provider": "anthropic", "model": call.model().await },
        "effort_override": "high",
        "attachments": [call.upload().await],
        "metadata": { "replying_to": [{ "quote": "the second line" }] },
    });
    call.type_out(&extras).await;
    let typed = call.received().await;

    call.start(json!({})).await;
    let heard = call.say(extras).await;
    assert_eq!((&heard["submitted"], &heard["carried"], &heard["text"]), (&json!(true), &json!(true), &json!(HEARD)));
    let spoken = call.received().await;

    assert_eq!(tool_names(&typed), ["browser_open"], "the comparison below compares something");
    assert!(typed.model_override.is_some() && typed.effort_override.is_some());
    assert!(!typed.attachments.is_empty() && !typed.client_context.is_empty() && typed.borrower.is_some());

    let VizierRequest {
        // When it was said, and by which clock.
        timestamp: _,
        client_timestamp: _,
        content,
        // How it came and how it is answered.
        spoken: by_voice,
        expect_audio_reply: _,
        queue: _,
        // This process's own.
        trace: _,
        user,
        model_override,
        effort_override,
        platform_message_id,
        metadata,
        attachments,
        scheduled_task,
        trigger,
        background_depth,
        subagent_depth,
        consultation_chain,
        mid_turn,
        verified,
        client_context,
        app_origin,
        sender,
        transient,
        parent_detached_id,
        client_tools,
        client_categories,
        client,
        borrower,
    } = spoken;
    match content {
        VizierRequestContent::AudioChat(_, Some(words)) => assert_eq!(words, HEARD),
        other => panic!("a voice message with its words, got {other}"),
    }
    assert!(!by_voice, "this agent has no voice to answer with");
    assert_eq!(user, typed.user);
    assert_eq!(json!(model_override), json!(typed.model_override));
    assert_eq!(json!(effort_override), json!(typed.effort_override));
    assert_eq!(json!(platform_message_id), json!(typed.platform_message_id));
    assert_eq!(metadata, typed.metadata);
    assert_eq!(json!(attachments), json!(typed.attachments));
    assert_eq!(scheduled_task, typed.scheduled_task);
    assert_eq!(trigger, typed.trigger);
    assert_eq!((background_depth, subagent_depth), (typed.background_depth, typed.subagent_depth));
    assert_eq!(consultation_chain, typed.consultation_chain);
    assert_eq!((mid_turn, verified, transient), (typed.mid_turn, typed.verified, typed.transient));
    assert_eq!(client_context, typed.client_context);
    assert_eq!(json!(app_origin), json!(typed.app_origin));
    assert_eq!(sender, typed.sender);
    assert_eq!(parent_detached_id, typed.parent_detached_id);
    // Checked and moved into `client`, on both.
    assert!(client_tools.is_empty() && client_categories.is_empty());
    let bound = |c: Option<vizier_core::agents::client::ClientBinding>| {
        c.map(|c| (c.connection_id.clone(), json!(c.tools), json!(c.categories)))
    };
    assert_eq!(bound(client), bound(typed.client));
    assert_eq!(borrower, typed.borrower);
}

/// Each refusal has the words a typed message gets, sends nothing, and leaves the call running.
#[tokio::test(flavor = "multi_thread")]
async fn a_sentence_is_refused_as_a_typed_message_is() {
    let notes: Vec<String> = (0..20).map(|n| format!("note {n}")).collect();
    let artifact = json!({ "filename": "a.txt", "content": { "artifact": { "agent_id": "listener", "artifact_id": "a" } } });
    let cases = [
        (Caller::Member, json!({ "effort_override": "high" }), "model_override_forbidden"),
        (Caller::Admin, json!({ "model_override": { "provider": "anthropic", "model": "gone" } }), "model_override_unavailable"),
        (Caller::Admin, json!({ "client_context": notes }), "invalid_client_context"),
        (Caller::Admin, json!({ "client_tools": [tool("not a name!")] }), "invalid_client_tools"),
        (Caller::Admin, json!({ "attachments": [artifact] }), "invalid_attachment"),
    ];
    for (caller, extras, code) in cases {
        let mut call = call(caller).await;
        call.type_out(&extras).await;
        let refused = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let frame = call.frames.recv_async().await.unwrap();
                if frame.get("client_error").is_some() {
                    return frame["client_error"].clone();
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{code}: the typed message is refused"));
        assert_eq!(refused["code"], code, "{refused}");

        call.start(json!({})).await;
        let heard = call.say(extras).await;
        assert_eq!((&heard["submitted"], &heard["carried"]), (&json!(false), &json!(false)), "{code}");
        let error = call.frame("error").await;
        assert_eq!((&error["kind"], &error["message"]), (&json!("refused"), &refused["message"]));
        call.nothing_received().await;

        assert_eq!(call.say(json!({})).await["submitted"], true, "{code}: the call goes on");
        assert!(call.received().await.model_override.is_none(), "and nothing of the refused one is left");
    }
}

/// Tools and notes stand for the call; a model, files and references are one sentence's own.
#[tokio::test(flavor = "multi_thread")]
async fn only_tools_and_notes_outlive_their_sentence() {
    let mut call = call(Caller::Admin).await;
    call.start(json!({ "client_tools": [tool("first")], "client_context": ["at the start"] })).await;
    call.say(json!({})).await;
    let request = call.received().await;
    assert_eq!((tool_names(&request), request.client_context), (vec!["first".into()], vec!["at the start".to_string()]));

    let file = call.upload().await;
    call.say(json!({
        "client_tools": [tool("second")], "client_context": ["newer"], "effort_override": "high",
        "attachments": [file], "metadata": { "replying_to": [{ "file": "plan.txt" }] },
    }))
    .await;
    assert_eq!(call.received().await.attachments.len(), 1);

    call.say(json!({})).await;
    let request = call.received().await;
    assert_eq!((tool_names(&request), request.client_context), (vec!["second".into()], vec!["newer".to_string()]));
    assert!(request.effort_override.is_none() && request.attachments.is_empty() && request.metadata.is_null());
}

/// A key limited to live voice says what it renders, and nothing more.
#[tokio::test(flavor = "multi_thread")]
async fn a_limited_key_gains_nothing() {
    let mut call = call(Caller::Key).await;
    call.start(json!({ "client_tools": [tool("first")] })).await;
    let file = call.upload().await;
    let heard = call
        .say(json!({
            "client_tools": [tool("second")], "client_context": ["a phone"], "effort_override": "high",
            "attachments": [file], "metadata": { "replying_to": [{ "file": "plan.txt" }] },
        }))
        .await;
    assert_eq!((&heard["submitted"], &heard["carried"]), (&json!(true), &json!(false)));
    let request = call.received().await;
    assert_eq!(request.client_context, ["a phone"]);
    assert!(request.client.is_none() && request.borrower.is_none());
    assert!(request.effort_override.is_none() && request.attachments.is_empty() && request.metadata.is_null());
}

/// Recognition may take a minute. The socket goes on reading meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_sentence_being_recognised_holds_up_nothing() {
    let mut call = call_on(Caller::Admin, false).await;
    call.start(json!({})).await;
    let quick = tokio::time::timeout(Duration::from_secs(5), async {
        call.finish_a_sentence(json!({})).await;
        assert_eq!(call.frame("heard").await["utterance_id"], "u-1");
        call.type_out(&json!({})).await;
        assert!(matches!(call.received().await.content, VizierRequestContent::Chat(text) if text == HEARD));
        call.topic.handle_inbound(json!({ "live_voice_interrupt": { "reason": "typed" } })).await;
        assert_eq!(call.frame("transcript").await["submitted"], false, "the interruption drops the sentence");
        call.topic.handle_inbound(json!({ "live_voice_stop": {} })).await;
        while call.frame("state").await["state"] != "ended" {}
    });
    quick.await.expect("nothing waits for the recogniser");
}

/// The worker reads the stored recording, so without one there is nothing to recognise.
#[tokio::test(flavor = "multi_thread")]
async fn a_recording_that_cannot_be_stored_is_told() {
    let mut call = call(Caller::Admin).await;
    call.start(json!({})).await;
    // A file where the folder of uploads would be made.
    let folder = call._dir.path().join("uploads");
    assert!(!folder.exists());
    std::fs::write(&folder, b"in the way").unwrap();

    assert_eq!(call.say(json!({})).await["submitted"], false);
    assert_eq!(call.frame("error").await["kind"], "provider_failed");
    call.nothing_received().await;
}
