//! The in-process dummyplug harness (`specs/037-core-extraction/` T008/T015, research R11): one
//! agent on the `dummyplug` provider in a temp workspace, driven through the transport the way
//! a channel drives it, through `VizierRuntime` only, checked against `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`.
//!
//! `dummyplug` is the Node server in the `dummyplug` submodule, reached over HTTP like any
//! OpenAI-compatible provider. The harness starts it on a free port and points the provider's
//! stored `base_url` at it. Without Node or the submodule the test is skipped locally and fails
//! under `CI`.

use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};

use vizier_core::{
    auth::Principal,
    schema::{Preset, Requester, Share, VizierSessionDetail},
    service::{ServiceError, search::{SearchKind, SearchQuery, SearchResponse}},
    storage::session::SessionStorage as _,
    config::{VizierConfig, provider::ProviderId},
    runtime::{RuntimeEvent, RuntimeExit, RuntimeOptions, SubsystemState, VizierRuntime},
    schema::{
        AgentCommand, AgentConfig, AgentToolsConfig, AgentCommandResult, RequestSender, SessionHistoryContent, VizierChannelId, VizierRequest,
        DreamStatus, VizierRequestContent, VizierResponseContent, VizierSession,
        provider::{ProviderCredentials, ProviderEntry},
    },
    storage::{
        dream::DreamStorage, dream_journal::DreamJournalStorage, history::HistoryStorage,
        provider::ProviderStorage,
        state::StateStorage as _,
        user::UserStorage,
    },
    service::Services,
    transport::VizierTransport,
};

const TURN_TIMEOUT: Duration = Duration::from_secs(60);

/// The Node dummyplug server, killed on drop.
struct Dummyplug {
    child: Child,
    port: u16,
}

impl Dummyplug {
    /// `None` when Node or the submodule is missing and this isn't CI.
    fn start() -> Option<Self> {
        let server = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../dummyplug/src/server.mjs");
        let missing = if !server.exists() {
            Some(format!("{} not found (git submodule update --init dummyplug)", server.display()))
        } else if Command::new("node").arg("--version").output().is_err() {
            Some("node not found".to_string())
        } else {
            None
        };
        if let Some(why) = missing {
            assert!(std::env::var_os("CI").is_none(), "dummyplug harness can't run: {why}");
            eprintln!("skipping the dummyplug harness: {why}");
            return None;
        }
        let mut child = Command::new("node")
            .arg(&server)
            .env("DUMMYPLUG_HOST", "127.0.0.1")
            .env("DUMMYPLUG_PORT", "0")
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start the dummyplug server");
        let port = listening_port(&mut child);
        Some(Self { child, port })
    }

    fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    async fn ready(&self) {
        let url = format!("http://127.0.0.1:{}/healthz", self.port);
        for _ in 0..100 {
            if reqwest::get(&url).await.is_ok_and(|r| r.status().is_success()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("dummyplug did not become healthy at {url}");
    }
}

impl Drop for Dummyplug {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The port dummyplug reports once it listens; a server that exits first (its port taken) fails
/// here rather than leaving the test talking to another test's server.
fn listening_port(child: &mut Child) -> u16 {
    let stdout = child.stdout.take().expect("dummyplug stdout is piped");
    let mut line = String::new();
    let mut reader = BufReader::new(stdout);
    reader.read_line(&mut line).expect("read dummyplug's first line");
    // Keep draining its log: a closed pipe kills the server on its next write (EPIPE on Windows).
    std::thread::spawn(move || {
        let mut sink = String::new();
        while reader.read_line(&mut sink).is_ok_and(|n| n > 0) {
            sink.clear();
        }
    });
    line.trim()
        .rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("dummyplug did not start listening: {line:?}"))
}

/// A dummyplug agent with the HTTP API's defaults where they matter: a zero `prompt_timeout`
/// or tool timeout would time every turn out.
fn agent_config(id: &str) -> AgentConfig {
    AgentConfig {
        name: format!("Agent {id}"),
        owner_id: None,
        shared_to: vec![],
        system_prompt: None,
        description: None,
        provider: ProviderId::DUMMYPLUG,
        model: "dummyplug".into(),
        thinking_depth: 1,
        checkpoint_threshold: 0.8,
        tools: AgentToolsConfig {
            timeout: Duration::from_secs(30 * 60).into(),
            ..Default::default()
        },
        silent_read_initiative_chance: 0.0,
        max_tokens: None,
        context_window: None,
        include_documents: None,
        prompt_timeout: Duration::from_secs(60 * 60).into(),
        documents: vec![],
        heartbeat_interval: Duration::from_secs(30 * 60).into(),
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

/// The text of a turn's final message, or the error it ended with.
async fn chat(transport: &VizierTransport, session: &VizierSession, text: &str) -> String {
    chat_as(transport, session, text, None).await
}

/// [`chat`], sent by the person with this user id.
async fn chat_as(transport: &VizierTransport, session: &VizierSession, text: &str, user_id: Option<&str>) -> String {
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::Chat(text.into()),
        metadata: serde_json::json!({}),
        sender: user_id.map(|id| RequestSender { user_id: id.into(), limited: false }),
        ..Default::default()
    };
    send(transport, session, request).await
}

/// Send `request` and wait for the reply it gets.
async fn send(transport: &VizierTransport, session: &VizierSession, request: VizierRequest) -> String {
    let (tx, rx) = transport.reply_channel().await.expect("open a reply stream");
    let text = request.content.to_string();
    transport
        .send_request(session.clone(), request, Some(tx))
        .await
        .expect("send the request");
    let reply = tokio::time::timeout(TURN_TIMEOUT, async {
        while let Ok(response) = rx.recv_async().await {
            match response.content {
                VizierResponseContent::Message { content, .. } => return content,
                VizierResponseContent::Error { kind, message } => {
                    panic!("turn {text:?} failed ({kind:?}): {message}")
                }
                _ => {}
            }
        }
        panic!("turn {text:?} ended without a message");
    })
    .await;
    reply.unwrap_or_else(|_| panic!("turn {text:?} timed out"))
}

/// The first fenced ```json block of a reply.
fn json_block(reply: &str) -> serde_json::Value {
    let start = reply.find("```json").expect("a json block") + "```json".len();
    let end = start + reply[start..].find("```").expect("a closing fence");
    serde_json::from_str(reply[start..end].trim()).expect("valid json")
}

#[tokio::test(flavor = "multi_thread")]
async fn dummyplug_agent_answers_through_the_runtime() {
    let Some(dummyplug) = Dummyplug::start() else {
        return;
    };
    dummyplug.ready().await;

    let dir = tempfile::tempdir().unwrap();
    let config = VizierConfig::with_workspace(dir.path().to_path_buf());
    let mut runtime = VizierRuntime::start(RuntimeOptions {
        config: config.clone(),
        ..Default::default()
    })
    .await
    .unwrap();
    let mut events = runtime.events();
    // Pointing the provider at this server is a person's job (Settings › Providers); the
    // harness writes the row directly.
    runtime
        .deps()
        .storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(dummyplug.base_url()),
                ..Default::default()
            },
        })
        .await
        .unwrap();

    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: "plug".into(),
            config: agent_config("plug"),
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(summary) => assert_eq!(summary.agent_id, "plug"),
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }

    let session = VizierSession(
        "plug".into(),
        VizierChannelId::HTTP("e2e".into(), "harness".into()),
        Some("first".into()),
    );
    let transport = runtime.transport();

    // §1: the sandbox tools, and only those (code mode).
    let tools = chat(transport, &session, "tools").await;
    for name in ["think", "react_to_message", "execute_python", "list_tool_functions", "describe_tool_function"] {
        assert!(tools.contains(&format!("`{name}`")), "`tools` lists {name}: {tools}");
    }

    // §2: a sample request for a tool, accepted by §3 once its code is filled in.
    let sample = chat(transport, &session, "execute_python").await;
    let mut request = json_block(&sample);
    assert_eq!(request["tool"], "execute_python", "{sample}");
    request["arguments"]["code"] = "6 * 7".into();

    // §3 + §4: the tool runs through the real loop and its result is echoed.
    let result = chat(transport, &session, &request.to_string()).await;
    assert!(result.starts_with("**Tool result** (`execute_python`)"), "{result}");
    assert!(result.contains("42"), "{result}");
    let history = runtime
        .deps()
        .storage
        .list_session_history(session.clone(), None, None, None)
        .await
        .unwrap();
    let call_id = history
        .iter()
        .find_map(|h| match &h.content {
            SessionHistoryContent::ToolCall { call_id, name, .. } if name == "execute_python" => {
                Some(call_id.clone())
            }
            _ => None,
        })
        .expect("history holds the tool call");
    assert!(
        history.iter().any(|h| matches!(
            &h.content,
            SessionHistoryContent::ToolResult { call_id: id, content } if *id == call_id && content.contains("42")
        )),
        "history holds the tool result"
    );

    // §6: the per-request context block the agent received.
    let context = chat(transport, &session, "context").await;
    assert!(context.starts_with("# Context"), "{context}");

    // One engine per workspace: a second start is refused while this one runs.
    let second = VizierRuntime::start(RuntimeOptions {
        config,
        ..Default::default()
    }).await;
    let error = second.err().expect("a second runtime on the same workspace is refused");
    assert!(error.to_string().contains("already in use"), "{error}");

    // A subsystem that stops is reported, and the process keeps running.
    assert!(runtime.stop_subsystem_for_test("scheduler"));
    let exit = tokio::time::timeout(TURN_TIMEOUT, runtime.wait()).await.unwrap();
    assert_eq!(
        exit,
        RuntimeExit::SubsystemStopped {
            name: "scheduler",
            outcome: "it returned".into()
        }
    );
    let stopped = loop {
        match events.recv().await.unwrap() {
            RuntimeEvent::SubsystemStopped { name, .. } => break name,
            _ => continue,
        }
    };
    assert_eq!(stopped, "scheduler");
    let health = runtime.health().await;
    // Fleet (#161): the default runtime is every role in one process.
    assert!(health.roles.is_all(), "{:?}", health.roles);
    assert!(health.subsystems.iter().any(|(name, state)| *name == "scheduler"
        && matches!(state, SubsystemState::Stopped { .. })));
    assert!(health.subsystems.iter().any(|(name, state)| *name == "agent manager"
        && *state == SubsystemState::Running));
    assert!(health.agents.iter().any(|a| a.agent_id == "plug"), "{:?}", health.agents);

    runtime.shutdown().await.unwrap();
    // The workspace is free again once the runtime is gone.
    let config = VizierConfig::with_workspace(dir.path().to_path_buf());
    VizierRuntime::start(RuntimeOptions {
        config,
        ..Default::default()
    })
        .await
        .unwrap()
        .shutdown()
        .await
        .unwrap();
}

/// Spec 053 US7: text a model writes beside a tool call is saved as a mid-turn message, ahead of
/// the call, so a chat can draw trail, message, trail, reply (quickstart §12, backend half).
#[tokio::test(flavor = "multi_thread")]
async fn text_beside_a_tool_call_is_saved_as_a_mid_turn_message() {
    let Some(dummyplug) = Dummyplug::start() else {
        return;
    };
    dummyplug.ready().await;

    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    runtime
        .deps()
        .storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(dummyplug.base_url()),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: "plug".into(),
            config: agent_config("plug"),
            resp,
        })
        .await
        .unwrap();
    assert!(matches!(
        tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap(),
        AgentCommandResult::Ok(_)
    ));

    let session = VizierSession(
        "plug".into(),
        VizierChannelId::HTTP("e2e".into(), "harness".into()),
        Some("say".into()),
    );
    let request = serde_json::json!({
        "say": "checking first",
        "tool": "execute_python",
        "arguments": { "intent": "add", "code": "6 * 7" }
    });
    let reply = chat(runtime.transport(), &session, &request.to_string()).await;
    assert!(reply.contains("42"), "{reply}");

    let history = runtime
        .deps()
        .storage
        .list_session_history(session, None, None, None)
        .await
        .unwrap();
    let kinds: Vec<&str> = history
        .iter()
        .map(|h| match &h.content {
            SessionHistoryContent::Request(_) => "request",
            SessionHistoryContent::AssistantMessage(text) if text == "checking first" => "say",
            SessionHistoryContent::ToolCall { .. } => "call",
            SessionHistoryContent::ToolResult { .. } => "result",
            SessionHistoryContent::Response(_) => "response",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["request", "say", "call", "result", "response"], "{history:#?}");

    runtime.shutdown().await.unwrap();
}

/// identity is a memory (`specs/043-unify-core-and-memory`, quickstart steps 1, 3 and 4).
///
/// Everything here is agent-observable: the document exists because the agent was created, the
/// tool that reads it is the ordinary memory tool, and the guard refuses a second document in
/// the reserved bundle without anyone having to know the rule.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_identity_is_a_memory_at_core_soul() {
    use vizier_core::storage::memory::MemoryStorage;

    let Some(dummyplug) = Dummyplug::start() else {
        return;
    };
    dummyplug.ready().await;

    let dir = tempfile::tempdir().unwrap();
    let config = VizierConfig::with_workspace(dir.path().to_path_buf());
    let runtime = VizierRuntime::start(RuntimeOptions {
        config,
        ..Default::default()
    }).await.unwrap();
    runtime
        .deps()
        .storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(dummyplug.base_url()),
                ..Default::default()
            },
        })
        .await
        .unwrap();

    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: "plug".into(),
            config: agent_config("plug"),
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }

    // Step 1: the seed is a detached task at spawn, so give it a moment rather than assuming
    // it has already run. Nobody created this document — that is the point.
    let soul = {
        let mut found = None;
        for _ in 0..100 {
            match runtime
                .deps()
                .storage
                .get_memory_detail(
                    "plug".into(),
                    Some(vizier_core::schema::CORE_BUNDLE.into()),
                    vizier_core::schema::SOUL_PATH.into(),
                )
                .await
                .unwrap()
            {
                Some(memory) => {
                    found = Some(memory);
                    break;
                }
                None => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
        found.expect("the identity document exists without anyone creating it")
    };
    assert!(
        soul.content.contains("## Operating Framework"),
        "a new agent's soul is the embedded template: {}",
        soul.content
    );

    // The reserved bundle is listed with its protection, and the document is inside it.
    let bundles = runtime
        .deps()
        .storage
        .list_bundles("plug".into())
        .await
        .unwrap();
    let core = bundles
        .iter()
        .find(|b| b.name == vizier_core::schema::CORE_BUNDLE)
        .expect("the reserved bundle is listed");
    assert!(core.protected, "a client can disable deleting it");
    assert_eq!(core.concept_count, 1);

    let session = VizierSession(
        "plug".into(),
        VizierChannelId::HTTP("e2e".into(), "identity".into()),
        Some("identity".into()),
    );
    let transport = runtime.transport();

    // Step 3: one vocabulary. The identity-only operations are gone, so an agent holding this
    // agent's configuration is never offered them. (The memory tools themselves need an
    // embedding index, which this harness deliberately does not configure; that they read the
    // document is covered by the storage tests and by `memory_read` being the same accessor.)
    let tools = chat(transport, &session, "tools").await;
    for gone in ["read_core", "write_core"] {
        assert!(!tools.contains(gone), "`{gone}` is no longer a tool: {tools}");
    }
    assert!(!tools.contains("`identity`"), "no identity category: {tools}");

    // What this harness cannot reach: the write path itself, because it needs an indexer and
    // the indexer module is crate-private. The guard (only `soul` in the bundle), the ceiling,
    // the warning and grandfathering are covered by the storage tests against
    // `write_memory_inner`, which is the one function the tool, the HTTP route, rollback and
    // import all call — so a unit test there is a test of every caller.

    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runtime_needs_an_explicit_workspace() {
    let config = VizierConfig::with_workspace("".into());
    let error = VizierRuntime::start(RuntimeOptions {
        config,
        ..Default::default()
    }).await.err();
    assert!(error.expect("refused").to_string().contains("workspace"));
}

// ---- Spec 058: detached scripts (quickstart steps 2 to 5, 9 and 11) ----------------------------

/// The Shell addon, as a person adds it on the agent's Addons page.
async fn add_shell(runtime: &VizierRuntime) {
    vizier_core::integrations::service::seed_with_settings(
        runtime.deps(),
        "plug",
        None,
        vizier_core::integrations::kinds::shell::ID,
        vizier_core::integrations::kinds::shell::DEFAULT_NAME,
        serde_json::json!({}),
    )
    .await
    .unwrap();
    // The agent recomposes its tools for its next turn once it hears of the change.
    tokio::time::sleep(Duration::from_millis(500)).await;
}

async fn update_agent(runtime: &VizierRuntime, agent_id: &str, config: AgentConfig) {
    let (resp, updated) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Update { agent_id: agent_id.into(), config, resp })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, updated).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("update failed: {e}"),
    }
}

/// A running runtime with one dummyplug agent `plug` that has a local shell.
async fn detached_harness() -> Option<(Dummyplug, VizierRuntime, tempfile::TempDir)> {
    detached_harness_with(Default::default()).await
}

async fn detached_harness_with(
    local_speech: vizier_core::config::LocalSpeech,
) -> Option<(Dummyplug, VizierRuntime, tempfile::TempDir)> {
    let dummyplug = Dummyplug::start()?;
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig { local_speech, ..VizierConfig::with_workspace(dir.path().to_path_buf()) },
        ..Default::default()
    })
    .await
    .unwrap();
    runtime
        .deps()
        .storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(dummyplug.base_url()),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: "plug".into(),
            config: agent_config("plug"),
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }
    add_shell(&runtime).await;
    Some((dummyplug, runtime, dir))
}

fn web_session(topic: &str) -> VizierSession {
    VizierSession(
        "plug".into(),
        VizierChannelId::HTTP("e2e".into(), "harness".into()),
        Some(topic.into()),
    )
}

fn run_python(code: &str, detached: bool, timeout_secs: Option<u64>) -> String {
    let mut arguments = serde_json::json!({ "intent": "run a slow command", "code": code });
    if detached {
        arguments["detached"] = true.into();
    }
    if let Some(secs) = timeout_secs {
        arguments["timeout_secs"] = secs.into();
    }
    serde_json::json!({ "tool": "execute_python", "arguments": arguments }).to_string()
}

/// The id in a reply that echoes a detached handle. The script must still be running when the
/// launching round ends: one that has already finished is delivered at that round boundary, and
/// dummyplug then answers the delivery instead of echoing the handle.
fn handle_id(reply: &str) -> String {
    let start = reply
        .find("\"d_")
        .unwrap_or_else(|| panic!("a handle id in the reply: {reply}"))
        + 1;
    reply[start..start + 10].to_string()
}

fn deliveries(history: &[vizier_core::schema::SessionHistory]) -> Vec<String> {
    history
        .iter()
        .filter_map(|h| match &h.content {
            SessionHistoryContent::Request(request) => match &request.content {
                VizierRequestContent::DetachedDelivery(text) => Some(text.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

async fn history_of(
    runtime: &VizierRuntime,
    session: &VizierSession,
) -> Vec<vizier_core::schema::SessionHistory> {
    runtime.deps().storage.list_session_history(session.clone(), None, None, None).await.unwrap()
}

async fn script(runtime: &VizierRuntime, id: &str) -> vizier_core::schema::DetachedScript {
    use vizier_core::storage::detached_script::DetachedScriptStorage;
    runtime.deps().storage.get_detached_script(id).await.unwrap().expect("the script's row")
}

/// Wait until `check` holds, for up to `secs` seconds.
async fn eventually<F, Fut>(secs: u64, mut check: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    while std::time::Instant::now() < deadline {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the condition did not hold within {secs}s");
}

fn is_delivery(h: &vizier_core::schema::SessionHistory) -> bool {
    matches!(&h.content, SessionHistoryContent::Request(r) if matches!(r.content, VizierRequestContent::DetachedDelivery(_)))
}

/// Quickstart steps 2 and 3: the detach returns at once with a handle, and when the script
/// ends while nothing runs it wakes the conversation with one delivery turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_detached_script_returns_at_once_and_wakes_the_idle_conversation() {
    use vizier_core::schema::DetachedScriptState;
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let session = web_session("idle");
    let storage = runtime.deps().storage.clone();
    let role = storage.create_role("chatter", vec![], false).await.unwrap();
    let person = storage.create_user("e2e", "", &role.role_id).await.unwrap().user_id;
    // A page that watches the conversation is shown the delivery as it starts the turn.
    let mut events = runtime.transport().subscribe_session_events();

    let started = std::time::Instant::now();
    let code = "shell_exec(commands='sleep 2')\n'done'";
    let reply = chat(runtime.transport(), &session, &run_python(code, true, None)).await;
    assert!(started.elapsed() < Duration::from_secs(2), "the detach waited for the script");
    assert!(reply.contains("detached"), "{reply}");
    let id = handle_id(&reply);
    let row = script(&runtime, &id).await;
    assert_eq!(row.state, DetachedScriptState::Running, "{:?}", row.outcome);

    eventually(30, || async { script(&runtime, &id).await.delivered_at.is_some() }).await;
    assert_eq!(script(&runtime, &id).await.state, DetachedScriptState::Succeeded);
    eventually(30, || async {
        let history = history_of(&runtime, &session).await;
        deliveries(&history).len() == 1
            && matches!(history.last().map(|h| &h.content), Some(SessionHistoryContent::Response(_)))
    })
    .await;
    let delivery = deliveries(&history_of(&runtime, &session).await).remove(0);
    assert!(delivery.starts_with("[Background work finished]"), "{delivery}");
    assert!(delivery.contains(&id) && delivery.contains("succeeded"), "{delivery}");
    assert!(delivery.contains("result: done"), "{delivery}");
    let mut pushed = false;
    loop {
        let event = match events.try_recv() {
            Ok(event) => event,
            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => continue,
            Err(_) => break,
        };
        if let vizier_core::transport::SessionFrame::HistoryEntry(entry) = &event.frame
            && let SessionHistoryContent::Request(request) = &entry.content
            && matches!(&request.content, vizier_core::schema::VizierRequestContent::DetachedDelivery(t) if !t.is_empty())
        {
            pushed = true;
        }
    }
    assert!(pushed, "the woken delivery was saved but not pushed to the page");

    // The reply to the delivery is a chat notification like the first one, for a client that
    // shows nothing else.
    eventually(10, || async {
        use vizier_core::{
            schema::{NotificationCategory, NotificationKind},
            storage::notification::NotificationStorage,
        };
        let chat = [NotificationKind::Category(NotificationCategory::ChatReply)];
        storage.notification_counts(&person, &["plug".into()], &chat).await.unwrap().all == 2
    })
    .await;

    runtime.shutdown().await.unwrap();
}

/// Quickstart step 4: a script that ends while another turn runs is delivered into that turn's
/// next round, and the conversation gets no extra turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_that_ends_mid_turn_is_delivered_in_the_next_round() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let session = web_session("busy");

    let early = "shell_exec(commands='sleep 1')\n'early'";
    let reply = chat(runtime.transport(), &session, &run_python(early, true, None)).await;
    let id = handle_id(&reply);
    let busy = "shell_exec(commands='sleep 4')\n'done'";
    // Dummyplug answers the delivery that closes the round with its canned text.
    chat(runtime.transport(), &session, &run_python(busy, false, None)).await;

    assert!(script(&runtime, &id).await.delivered_at.is_some(), "delivered at the round boundary");
    // Give a stray wake-up turn the chance to appear before counting.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let history = history_of(&runtime, &session).await;
    assert_eq!(deliveries(&history).len(), 1, "{history:#?}");
    // The delivery sits inside the second turn: after its tool result, before its reply.
    let at = history.iter().position(is_delivery).unwrap();
    // Nothing was injected into the running script: its own result is untouched.
    assert!(
        matches!(&history[at - 1].content, SessionHistoryContent::ToolResult { content, .. } if content.contains("done")),
        "{history:#?}"
    );
    assert!(matches!(history.last().unwrap().content, SessionHistoryContent::Response(_)));
    let responses = history
        .iter()
        .filter(|h| matches!(h.content, SessionHistoryContent::Response(_)))
        .count();
    assert_eq!(responses, 2, "two turns, no extra wake-up turn: {history:#?}");

    runtime.shutdown().await.unwrap();
}

/// Quickstart step 5: scripts ending just as a turn closes are delivered exactly once each.
#[tokio::test(flavor = "multi_thread")]
async fn scripts_ending_as_a_turn_closes_are_delivered_once() {
    use vizier_core::storage::detached_script::DetachedScriptStorage;
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let session = web_session("race");
    let mut ids = vec![];
    for _ in 0..5 {
        let detached = run_python("shell_exec(commands='sleep 1')\n1", true, None);
        ids.push(handle_id(&chat(runtime.transport(), &session, &detached).await));
        let inline = run_python("shell_exec(commands='sleep 1')\n2", false, None);
        chat(runtime.transport(), &session, &inline).await;
    }
    eventually(60, || async {
        let mut all = true;
        for id in &ids {
            all &= script(&runtime, id).await.delivered_at.is_some();
        }
        all
    })
    .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let history = history_of(&runtime, &session).await;
    let delivered: usize = deliveries(&history)
        .iter()
        .map(|text| ids.iter().filter(|id| text.contains(id.as_str())).count())
        .sum();
    assert_eq!(delivered, ids.len(), "each script in exactly one delivery: {:#?}", deliveries(&history));
    assert!(runtime.deps().storage.claim_deliverable_scripts(&session).await.unwrap().is_empty());

    runtime.shutdown().await.unwrap();
}

/// Quickstart step 9: the script's own limit stops it and the delivery says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_detached_script_past_its_limit_times_out() {
    use vizier_core::schema::DetachedScriptState;
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let session = web_session("slow");
    let request = run_python("shell_exec(commands='sleep 30')", true, Some(2));
    let id = handle_id(&chat(runtime.transport(), &session, &request).await);
    eventually(20, || async { script(&runtime, &id).await.state.is_final() }).await;
    assert_eq!(script(&runtime, &id).await.state, DetachedScriptState::TimedOut);
    eventually(20, || async { !deliveries(&history_of(&runtime, &session).await).is_empty() }).await;
    let delivery = deliveries(&history_of(&runtime, &session).await).remove(0);
    assert!(delivery.contains("timed out") && delivery.contains("time limit (2s)"), "{delivery}");

    runtime.shutdown().await.unwrap();
}

/// Quickstart step 11: a secret the script reads is scrubbed from the stored outcome and the
/// delivery.
#[tokio::test(flavor = "multi_thread")]
async fn a_detached_scripts_secret_is_stored_nowhere() {
    const VALUE: &str = "ghp_e2e-detached-secret-31337";
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let session = web_session("secret");
    let set = run_python(&format!("set_secret(name='TOKEN', value='{VALUE}')"), false, None);
    chat(runtime.transport(), &session, &set).await;
    let get = run_python("shell_exec(commands='sleep 1')
get_secret(name='TOKEN')", true, None);
    let id = handle_id(&chat(runtime.transport(), &session, &get).await);
    eventually(30, || async { !deliveries(&history_of(&runtime, &session).await).is_empty() }).await;

    let row = script(&runtime, &id).await;
    assert!(!serde_json::to_string(&row).unwrap().contains(VALUE), "{row:?}");
    let delivery = deliveries(&history_of(&runtime, &session).await).remove(0);
    assert!(!delivery.contains(VALUE) && delivery.contains("[redacted]"), "{delivery}");

    runtime.shutdown().await.unwrap();
}

// The Office addon is behind `addon-documents`.
#[cfg(feature = "addon-documents")]
#[tokio::test(flavor = "multi_thread")]
async fn a_file_a_detached_script_writes_is_a_session_file() {
    use vizier_core::storage::session_file::SessionFileStorage;
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let session = web_session("files");
    // The Office addon, which an agent created through the API is given.
    vizier_core::integrations::service::seed_default(
        runtime.deps(),
        "plug",
        None,
        vizier_core::integrations::kinds::office::ID,
        vizier_core::integrations::kinds::office::DEFAULT_NAME,
    )
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let code = "office_docx_write_from_md(filename='notes.docx', markdown='# Hello')";
    chat(runtime.transport(), &session, &run_python(code, true, None)).await;
    eventually(30, || async { !deliveries(&history_of(&runtime, &session).await).is_empty() }).await;

    let files = runtime.deps().storage.list_session_files(&session).await.unwrap();
    assert!(
        files.iter().any(|f| f.filename == "notes.docx"),
        "{files:?} {:?}",
        deliveries(&history_of(&runtime, &session).await)
    );
    let delivery = deliveries(&history_of(&runtime, &session).await).remove(0);
    assert!(delivery.contains("notes.docx"), "{delivery}");

    runtime.shutdown().await.unwrap();
}

/// The JSON a tool call through dummyplug echoes back as `**Tool result** (...)`.
async fn call_tool(runtime: &VizierRuntime, session: &VizierSession, tool: &str, arguments: serde_json::Value) -> String {
    let request = serde_json::json!({ "tool": "execute_python", "arguments": {
        "intent": format!("call {tool}"),
        "code": format!("{tool}(**{arguments})"),
    }});
    chat(runtime.transport(), session, &request.to_string()).await
}

/// Quickstart step 6 (058), with the spec 059 worker tools: a detached script hires two workers
/// and waits for them; one delivery (the script's) carries both answers, and the workers' own
/// outcomes are not delivered again because the wait returned them.
#[tokio::test(flavor = "multi_thread")]
async fn a_detached_fan_out_is_delivered_once_with_every_answer() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let session = web_session("fanout");
    let code = "r = spawn_subagents(tasks=[{'task': 'tools'}, {'task': 'tools'}])
w = wait_subagents(ids=[x['id'] for x in r['subagents']])
[x['state'] for x in w['subagents']]";
    let id = handle_id(&chat(runtime.transport(), &session, &run_python(code, true, None)).await);
    eventually(60, || async { !deliveries(&history_of(&runtime, &session).await).is_empty() }).await;
    let row = script(&runtime, &id).await;
    assert_eq!(row.state, vizier_core::schema::DetachedScriptState::Succeeded, "{:?}", row.outcome);
    let delivery = deliveries(&history_of(&runtime, &session).await).remove(0);
    assert!(delivery.contains(r#"["answered","answered"]"#), "{delivery}");
    assert_eq!(deliveries(&history_of(&runtime, &session).await).len(), 1);

    runtime.shutdown().await.unwrap();
}

/// Quickstart steps 7 and 8: the agent inspects and cancels its script; nothing is delivered;
/// the refusals answer as the contract says.
#[tokio::test(flavor = "multi_thread")]
async fn the_agent_inspects_and_cancels_its_background_work() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let session = web_session("cancel");
    let id = handle_id(&chat(runtime.transport(), &session, &run_python("shell_exec(commands='sleep 60')", true, None)).await);

    let got = call_tool(&runtime, &session, "get_detached_script", serde_json::json!({ "id": id })).await;
    assert!(got.contains("running") && got.contains("run a slow command"), "{got}");
    let listed = call_tool(&runtime, &session, "list_detached_scripts", serde_json::json!({ "state": "running" })).await;
    assert!(listed.contains(&id), "{listed}");
    // Another conversation cannot see it.
    let other = call_tool(&runtime, &web_session("elsewhere"), "get_detached_script", serde_json::json!({ "id": id })).await;
    assert!(other.contains("not_found"), "{other}");

    let cancelled = call_tool(&runtime, &session, "cancel_detached_script", serde_json::json!({ "id": id })).await;
    assert!(cancelled.contains("\"cancelled\""), "{cancelled}");
    assert_eq!(script(&runtime, &id).await.state, vizier_core::schema::DetachedScriptState::Cancelled);
    let again = call_tool(&runtime, &session, "cancel_detached_script", serde_json::json!({ "id": id })).await;
    assert!(again.contains("already_finished"), "{again}");
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(deliveries(&history_of(&runtime, &session).await).is_empty(), "a cancelled script is never delivered");

    // Inside a detached script the question tools do not exist.
    let id = handle_id(&chat(runtime.transport(), &session, &run_python("shell_exec(commands='sleep 1')
ask_question(questions=[])", true, None)).await);
    eventually(20, || async { script(&runtime, &id).await.state.is_final() }).await;
    let row = script(&runtime, &id).await;
    assert!(serde_json::to_string(&row.outcome).unwrap().contains("NameError"), "{:?}", row.outcome);
    // Its delivery wakes the agent; let that turn finish first, or it can land at the next
    // request's round boundary and dummyplug answers the delivery instead of the refusal.
    eventually(20, || async { !deliveries(&history_of(&runtime, &session).await).is_empty() }).await;
    eventually(20, || async {
        history_of(&runtime, &session)
            .await
            .last()
            .is_some_and(|entry| matches!(entry.content, vizier_core::schema::SessionHistoryContent::Response(..)))
    })
    .await;
    // An out-of-range limit on a detached call.
    let refused = chat(runtime.transport(), &session, &run_python("1", true, Some(0))).await;
    assert!(refused.contains("between 1 and 3600"), "{refused}");

    runtime.shutdown().await.unwrap();
}

/// Quickstart step 10b: updating the agent interrupts its running script and the new instance
/// is told; deleting it leaves no row.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_update_interrupts_its_scripts_and_a_delete_forgets_them() {
    use vizier_core::storage::detached_script::DetachedScriptStorage;
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let session = web_session("lifecycle");
    let id = handle_id(&chat(runtime.transport(), &session, &run_python("shell_exec(commands='sleep 60')", true, None)).await);

    let mut config = agent_config("plug");
    config.description = Some("updated".into());
    let (resp, updated) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Update { agent_id: "plug".into(), config, resp })
        .await
        .unwrap();
    assert!(matches!(tokio::time::timeout(TURN_TIMEOUT, updated).await.unwrap().unwrap(), AgentCommandResult::Ok(_)));
    eventually(30, || async { script(&runtime, &id).await.state.is_final() }).await;
    assert_eq!(script(&runtime, &id).await.state, vizier_core::schema::DetachedScriptState::Interrupted);
    eventually(30, || async { !deliveries(&history_of(&runtime, &session).await).is_empty() }).await;
    assert!(deliveries(&history_of(&runtime, &session).await)[0].contains("interrupted"));

    let id = handle_id(&chat(runtime.transport(), &session, &run_python("shell_exec(commands='sleep 60')", true, None)).await);
    let (resp, deleted) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Delete { agent_id: "plug".into(), delete_workspace: false, resp })
        .await
        .unwrap();
    tokio::time::timeout(TURN_TIMEOUT, deleted).await.unwrap().unwrap();
    eventually(30, || async { runtime.deps().storage.get_detached_script(&id).await.unwrap().is_none() }).await;

    runtime.shutdown().await.unwrap();
}

/// The `- <call_id> <record> <size>` lines of a dummyplug `pruned` reply.
fn pruned_lines(reply: &str) -> Vec<(String, String)> {
    reply
        .lines()
        .filter_map(|line| line.strip_prefix("- "))
        .map(|line| {
            let mut parts = line.splitn(3, ' ');
            let _call = parts.next().unwrap_or_default();
            let record = parts.next().unwrap_or_default().to_string();
            (record, parts.next().unwrap_or_default().to_string())
        })
        .collect()
}

/// Spec 060's quickstart, steps 1–6: old outputs are pruned from what the model is sent, past
/// the mark and down to the low mark, stay pruned, are recallable from their own conversation
/// only, and are stored whole.
#[tokio::test(flavor = "multi_thread")]
async fn old_tool_outputs_are_pruned_from_the_model_and_recalled_by_id() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let session = web_session("prune");
    let big = |c: char| run_python(&format!("'{c}'*76000"), false, None);

    // 1. Three outputs, about 57,000 tokens: under the mark, nothing is pruned.
    for c in ['a', 'b', 'c'] {
        chat(runtime.transport(), &session, &big(c)).await;
    }
    assert_eq!(chat(runtime.transport(), &session, "pruned").await, "(nothing pruned)");

    // 2. A fourth passes it: the three oldest go, down to the low mark, the newest stays.
    chat(runtime.transport(), &session, &big('d')).await;
    let reply = chat(runtime.transport(), &session, "pruned").await;
    assert!(reply.starts_with("3 pruned:"), "{reply}");
    let pruned = pruned_lines(&reply);
    let results: Vec<String> = history_of(&runtime, &session)
        .await
        .into_iter()
        .filter(|h| matches!(h.content, SessionHistoryContent::ToolResult { .. }))
        .map(|h| h.uid)
        .collect();
    assert_eq!(
        pruned.iter().map(|(record, _)| record.clone()).collect::<Vec<_>>(),
        results[..3],
        "the placeholders name the stored uids of a, b and c, in order"
    );
    assert!(pruned.iter().all(|(_, size)| size == "74.3 KB"), "{pruned:?}");

    // One-way, and stable across turns; a small output is never pruned.
    assert_eq!(chat(runtime.transport(), &session, "pruned").await, reply);
    chat(runtime.transport(), &session, &run_python("1", false, None)).await;
    assert_eq!(chat(runtime.transport(), &session, "pruned").await, reply);

    // 4. Recall, several in one script, and a miss that does not fail it.
    let a = &pruned[0].0;
    let found = chat(
        runtime.transport(),
        &session,
        &run_python(&format!("r = recall_history(id='{a}')\n(r['status'], len(r['output']['result']))"), false, None),
    )
    .await;
    assert!(found.contains("\"found\"") && found.contains("76000"), "{found}");
    let several = chat(
        runtime.transport(),
        &session,
        &run_python(&format!("[recall_history(id=i)['status'] for i in ['{a}', '{a}', 'no-such-id']]"), false, None),
    )
    .await;
    assert!(several.contains("\"ok\":true") || several.contains("\"ok\": true"), "{several}");
    assert!(several.contains("\"found\",\"found\",\"not_found\"") || several.contains("\"found\", \"found\", \"not_found\""), "{several}");

    // Another conversation cannot read it.
    let elsewhere = chat(
        runtime.transport(),
        &web_session("prune-elsewhere"),
        &run_python(&format!("recall_history(id='{a}')['status']"), false, None),
    )
    .await;
    assert!(elsewhere.contains("not_found"), "{elsewhere}");

    // 5. Storage keeps every output whole.
    let stored = runtime.deps().storage.get_session_history_entry(&session, a).await.unwrap();
    match stored.map(|h| h.content) {
        Some(SessionHistoryContent::ToolResult { content, .. }) => assert!(content.len() > 76_000),
        other => panic!("expected the stored result, got {other:?}"),
    }

    // 6. The category is listed, with its one tool.
    let listed = chat(
        runtime.transport(),
        &session,
        &serde_json::json!({ "tool": "list_tool_functions", "arguments": { "category": "history" } }).to_string(),
    )
    .await;
    assert!(listed.contains("recall_history"), "{listed}");

    runtime.shutdown().await.unwrap();
}

/// A one-request HTTP server on a free port that answers with `body` as a PDF attachment.
fn serve_once(body: Vec<u8>) -> u16 {
    use std::io::{Read, Write};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 4096];
        let _ = stream.read(&mut buf);
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"report.pdf\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(&body).unwrap();
    });
    port
}

/// `http_client(save_as_session_file=True)` keeps a binary body byte for byte as a session
/// file named from the server's Content-Disposition, and returns no body text.
#[tokio::test(flavor = "multi_thread")]
async fn http_client_saves_a_download_as_a_session_file() {
    use vizier_core::storage::session_file::SessionFileStorage;
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    vizier_core::integrations::service::seed_default(
        runtime.deps(),
        "plug",
        None,
        vizier_core::integrations::kinds::http::ID,
        vizier_core::integrations::kinds::http::DEFAULT_NAME,
    )
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let session = web_session("download");
    // Not valid UTF-8, so a text body would have been mangled.
    let bytes: Vec<u8> = (0..=255u8).cycle().take(4096).collect();
    let port = serve_once(bytes.clone());
    let code = format!(
        "r = http_client(url='http://127.0.0.1:{port}/files/x', method='GET', save_as_session_file=True)\n[r['status'], r['body'], r['session_file']]"
    );
    let reply = chat(runtime.transport(), &session, &run_python(&code, false, None)).await;
    assert!(reply.contains("report.pdf") && reply.contains("4096"), "{reply}");

    let files = runtime.deps().storage.list_session_files(&session).await.unwrap();
    let file = files
        .iter()
        .find(|f| f.filename == "report.pdf")
        .unwrap_or_else(|| panic!("no report.pdf in {files:?}: {reply}"));
    assert_eq!(file.mime_type, "application/pdf");
    let (_, saved) = runtime.deps().file_manager.get(&file.file_id).await.unwrap();
    assert_eq!(saved, bytes);

    runtime.shutdown().await.unwrap();
}

/// One `execute_python` request as dummyplug's §3 JSON.
fn python(code: &str) -> String {
    serde_json::json!({ "tool": "execute_python", "arguments": { "intent": "custom tools", "code": code } })
        .to_string()
}

/// `specs/061-agent-custom-tools` quickstart §0–§2, §4 and §6 through the real agent loop: a
/// script saves a tool, a later turn and another conversation call it, discovery lists it, and
/// versions and categories change as the agent asks.
#[tokio::test(flavor = "multi_thread")]
async fn custom_tools_are_saved_and_called_through_the_agent_loop() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = web_session("custom-a");

    // §0: the authoring category, before any custom tool.
    let listing = chat(
        transport,
        &session,
        r#"{"tool":"list_tool_functions","arguments":{"category":"custom_tools"}}"#,
    )
    .await;
    for name in ["create_custom_tool", "update_custom_tool", "custom_tool_history", "update_custom_tool_category"] {
        assert!(listing.contains(name), "{name} in {listing}");
    }

    // §1: create, with every problem of a bad definition at once.
    let created = chat(
        transport,
        &session,
        &python(
            "create_custom_tool(name='echo_sum', description='Add two numbers', category='maths', \
             category_description='Small arithmetic helpers', \
             input_schema={'type':'object','properties':{'a':{'type':'integer'},'b':{'type':'integer'}},'required':['a','b']}, \
             script=\"input['a'] + input['b']\")",
        ),
    )
    .await;
    assert!(created.contains("\"status\": \"created\"") || created.contains("\"status\":\"created\""), "{created}");
    assert!(created.contains("echo_sum"), "{created}");
    let bad = chat(
        transport,
        &session,
        &python("create_custom_tool(name='bad', description='x', input_schema={'type':'string'}, script='memory_serch(query=1')"),
    )
    .await;
    assert!(bad.contains("schema_not_object") && bad.contains("script_syntax"), "{bad}");
    let typo = chat(
        transport,
        &session,
        &python("create_custom_tool(name='bad', description='x', input_schema={'type':'object'}, script='current_tme()')"),
    )
    .await;
    // This agent has no indexer, so no memory tools: the time tools are always there.
    assert!(typo.contains("unknown_tool") && typo.contains("\"current_time\""), "{typo}");

    // No prefix: a name one of the agent's tools already has is refused.
    let clash = chat(
        transport,
        &session,
        &python("create_custom_tool(name='current_time', description='x', input_schema={'type':'object'}, script='1')['problems'][0]['code']"),
    )
    .await;
    assert!(clash.contains("name_taken"), "{clash}");

    // §2: called from the next turn, with a bad input refused before anything runs.
    let five = chat(transport, &session, &python("echo_sum(a=2, b=3)")).await;
    assert!(five.contains("\"result\": 5") || five.contains("\"result\":5"), "{five}");
    let refused = chat(transport, &session, &python("echo_sum(a='2', b=3)")).await;
    assert!(refused.contains("echo_sum: invalid input: $.a: expected integer, got string"), "{refused}");
    let listed = chat(transport, &session, r#"{"tool":"list_tool_functions","arguments":{"category":"maths"}}"#).await;
    assert!(listed.contains("echo_sum"), "{listed}");
    let described =
        chat(transport, &session, r#"{"tool":"describe_tool_function","arguments":{"name":"echo_sum"}}"#).await;
    assert!(described.contains("\"author\"") && described.contains("you"), "{described}");

    // In another conversation too.
    let other = web_session("custom-b");
    let two = chat(transport, &other, &python("echo_sum(a=1, b=1)")).await;
    assert!(two.contains("\"result\": 2") || two.contains("\"result\":2"), "{two}");

    // §4: versions, and a stale write refused.
    let v2 = chat(
        transport,
        &session,
        &python("update_custom_tool(name='echo_sum', script=\"input['a'] + input['b'] + 0\", reason='tidy')['version']"),
    )
    .await;
    assert!(v2.contains("\"result\": 2") || v2.contains("\"result\":2"), "{v2}");
    let stale = chat(
        transport,
        &session,
        &python("update_custom_tool(name='echo_sum', script='1', expected_version=1)['status']"),
    )
    .await;
    assert!(stale.contains("out_of_date"), "{stale}");

    // §6: a category rename keeps the call name.
    let renamed = chat(
        transport,
        &session,
        &python("update_custom_tool_category(name='maths', new_name='arith')['status']"),
    )
    .await;
    assert!(renamed.contains("updated"), "{renamed}");
    let still = chat(transport, &session, &python("echo_sum(a=3, b=4)")).await;
    assert!(still.contains("\"result\": 7") || still.contains("\"result\":7"), "{still}");
    let arith = chat(transport, &session, r#"{"tool":"list_tool_functions","arguments":{"category":"arith"}}"#).await;
    assert!(arith.contains("echo_sum"), "{arith}");

    runtime.shutdown().await.unwrap();
}

// --- spec 062: steering a busy turn (quickstart E1–E6) -------------------------------------------

/// A run request dummyplug answers with an `execute_python` call after `delay_ms`: the window in
/// which a test sends a second message while the turn is busy.
fn slow_tool(delay_ms: u64) -> String {
    serde_json::json!({
        "tool": "execute_python",
        "arguments": { "intent": "e2e", "code": "1 + 1" },
        "delay_ms": delay_ms,
    })
    .to_string()
}

/// A final answer after `delay_ms` with no tool call: a busy turn with no round boundary.
fn slow_answer(say: &str, delay_ms: u64) -> String {
    serde_json::json!({ "say": say, "delay_ms": delay_ms }).to_string()
}

/// Sends a person's message with its own reply stream, as a channel does.
async fn send_message(
    transport: &VizierTransport,
    session: &VizierSession,
    text: &str,
    queue: bool,
) -> vizier_core::transport::ResponseStream {
    let (tx, rx) = transport
        .reply_channel()
        .await
        .expect("open a reply stream");
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::Chat(text.into()),
        metadata: serde_json::json!({}),
        queue,
        ..Default::default()
    };
    transport
        .send_request(session.clone(), request, Some(tx))
        .await
        .expect("send the request");
    rx
}

/// How one message's own reply stream ended: its reply text, or that a running turn read it.
#[derive(Debug, PartialEq)]
enum Ending {
    Reply(String),
    Steered,
    Closed,
}

async fn ending(rx: vizier_core::transport::ResponseStream) -> Ending {
    tokio::time::timeout(TURN_TIMEOUT, async move {
        while let Ok(response) = rx.recv_async().await {
            match response.content {
                VizierResponseContent::Message { content, .. } => return Ending::Reply(content),
                VizierResponseContent::Steered => return Ending::Steered,
                VizierResponseContent::Error { kind, message } => {
                    panic!("turn failed ({kind:?}): {message}")
                }
                _ => {}
            }
        }
        Ending::Closed
    })
    .await
    .expect("the reply stream ended in time")
}

fn kinds(history: &[vizier_core::schema::SessionHistory]) -> Vec<&'static str> {
    history
        .iter()
        .map(|h| match &h.content {
            SessionHistoryContent::Request(_) => "Request",
            SessionHistoryContent::ToolCall { .. } => "ToolCall",
            SessionHistoryContent::ToolResult { .. } => "ToolResult",
            SessionHistoryContent::Response(_) => "Response",
            SessionHistoryContent::AssistantMessage(_) => "AssistantMessage",
            _ => "other",
        })
        .collect()
}

/// The texts of the requests read mid-turn, in stored order.
fn read_mid_turn(history: &[vizier_core::schema::SessionHistory]) -> Vec<String> {
    history
        .iter()
        .filter_map(|h| match &h.content {
            SessionHistoryContent::Request(r) if r.mid_turn => Some(r.content.to_string()),
            _ => None,
        })
        .collect()
}

fn chat_texts(history: &[vizier_core::schema::SessionHistory]) -> Vec<(String, bool, bool)> {
    history
        .iter()
        .filter_map(|h| match &h.content {
            SessionHistoryContent::Request(r)
                if matches!(r.content, VizierRequestContent::Chat(_)) =>
            {
                Some((r.content.to_string(), r.mid_turn, r.queue))
            }
            _ => None,
        })
        .collect()
}

async fn journal_rows(runtime: &VizierRuntime) -> usize {
    use vizier_core::storage::turn::TurnStorage;
    runtime
        .deps()
        .storage
        .pending_turns("plug")
        .await
        .unwrap()
        .len()
}

/// E1 + E2: messages sent while a round runs reach the next step, in order, in one reply.
#[tokio::test(flavor = "multi_thread")]
async fn messages_sent_while_busy_steer_the_running_turn() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = web_session("steer");

    let first = send_message(transport, &session, &slow_tool(2000), false).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let one = send_message(transport, &session, "keep the old token format", false).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let two = send_message(transport, &session, "and the logs", false).await;

    assert_eq!(
        ending(first).await,
        Ending::Reply("**Read mid-turn**:\nkeep the old token format\nand the logs".into())
    );
    assert_eq!(ending(one).await, Ending::Steered);
    assert_eq!(ending(two).await, Ending::Steered);

    // Give a wrong extra turn the chance to appear before counting.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let history = history_of(&runtime, &session).await;
    assert_eq!(
        kinds(&history),
        [
            "Request",
            "ToolCall",
            "ToolResult",
            "Request",
            "Request",
            "Response"
        ],
        "{history:#?}"
    );
    assert_eq!(
        read_mid_turn(&history),
        ["keep the old token format", "and the logs"]
    );
    assert_eq!(journal_rows(&runtime).await, 0, "every journal row is gone");

    runtime.shutdown().await.unwrap();
}

/// E3: `/queue` and `queue: true` keep the old behaviour; a bare `/queue` is answered and saved
/// nowhere.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_message_runs_as_its_own_turn() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = web_session("queue");
    let mut events = transport.subscribe_session_events();

    let first = send_message(transport, &session, &slow_tool(1500), false).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let by_command = send_message(transport, &session, "/queue lorem please", false).await;
    let by_flag = send_message(transport, &session, "flagged", true).await;

    let Ending::Reply(reply) = ending(first).await else {
        panic!("the first turn replied")
    };
    assert!(
        reply.starts_with("**Tool result**"),
        "nothing was read mid-turn: {reply}"
    );
    assert!(
        matches!(ending(by_command).await, Ending::Reply(_)),
        "its own turn"
    );
    assert!(
        matches!(ending(by_flag).await, Ending::Reply(_)),
        "its own turn"
    );

    // A page draws each one as waiting until it is told the message was stored.
    let mut pushed = vec![];
    loop {
        match events.try_recv() {
            Ok(event) => {
                if let vizier_core::transport::SessionFrame::HistoryEntry(entry) = event.frame {
                    pushed.push(entry);
                }
            }
            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => continue,
            Err(_) => break,
        }
    }
    let pushed = chat_texts(&pushed);
    for text in ["lorem please", "flagged"] {
        assert_eq!(
            pushed.iter().filter(|(t, ..)| t == text).count(),
            1,
            "{text:?} was saved but not pushed to the page once: {pushed:?}"
        );
    }

    let history = history_of(&runtime, &session).await;
    assert!(read_mid_turn(&history).is_empty(), "{history:#?}");
    let texts = chat_texts(&history);
    assert!(
        texts.contains(&("lorem please".into(), false, true)),
        "the command became the flag: {texts:?}"
    );
    assert!(
        texts.contains(&("flagged".into(), false, true)),
        "{texts:?}"
    );

    let before = history.len();
    let bare = send_message(transport, &session, "/queue", false).await;
    let Ending::Reply(usage) = ending(bare).await else {
        panic!("a usage reply")
    };
    assert!(usage.starts_with("Usage: `/queue"), "{usage}");
    assert_eq!(
        history_of(&runtime, &session).await.len(),
        before,
        "a bare /queue saves nothing"
    );
    assert_eq!(journal_rows(&runtime).await, 0);

    runtime.shutdown().await.unwrap();
}

/// A voice that remembers what it said.
#[derive(Default)]
struct ScriptedVoice(std::sync::Mutex<Vec<String>>);

impl ScriptedVoice {
    fn said(&self) -> String {
        self.0.lock().unwrap().join("\n")
    }
}

#[async_trait::async_trait]
impl vizier_core::live_voice::LiveVoiceEngines for ScriptedVoice {
    async fn transcribe(&self, _: &vizier_core::schema::VizierAttachment) -> vizier_core::Result<String> {
        Ok(String::new())
    }

    async fn speak(&self, text: &str) -> vizier_core::Result<Vec<u8>> {
        self.0.lock().unwrap().push(text.into());
        Ok(vec![0u8; 320])
    }
}

/// A call in `conversation`, with nothing but the socket left out.
struct VoiceCall {
    session: std::sync::Arc<vizier_core::live_voice::LiveVoiceSession>,
    voice: std::sync::Arc<ScriptedVoice>,
    _lane: tokio::sync::mpsc::Receiver<serde_json::Value>,
}

impl VoiceCall {
    fn open(transport: &VizierTransport, conversation: &VizierSession) -> Self {
        let (out, lane) = tokio::sync::mpsc::channel(256);
        let session = vizier_core::live_voice::LiveVoiceSession::new(
            conversation.clone(),
            "e2e".into(),
            Default::default(),
            vizier_core::agents::client::ClientConnection::new(out),
            transport.clone(),
        );
        session.set_state(vizier_core::live_voice::SessionState::Listening);
        let voice = std::sync::Arc::<ScriptedVoice>::default();
        session.set_engines(voice.clone());
        Self { session, voice, _lane: lane }
    }

    /// Say it as a voice message, the way the socket sends one.
    async fn say(&self, text: &str) {
        let recording = vizier_core::schema::VizierAttachment {
            filename: "u-1.wav".into(),
            content: vizier_core::schema::VizierAttachmentContent::Local("/files/u-1".into()),
        };
        let sent = self
            .session
            .send_turn(VizierRequest {
                user: "e2e".into(),
                content: VizierRequestContent::AudioChat(recording, Some(text.into())),
                timestamp: vizier_core::time::now(),
                ..Default::default()
            })
            .await
            .expect("the sentence is sent");
        tokio::spawn(vizier_core::live_voice::LiveVoiceSession::follow(sent));
    }

    async fn answered(&self) {
        eventually(60, || async { !self.session.is_busy() }).await;
        // Give a wrong extra turn or reply the chance to appear before counting.
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

fn count_of(history: &[vizier_core::schema::SessionHistory], kind: &str) -> usize {
    kinds(history).iter().filter(|k| **k == kind).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn live_voice_a_second_sentence_steers_the_calls_own_task() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let conversation = web_session("voice-own");
    let call = VoiceCall::open(runtime.transport(), &conversation);

    call.say(&slow_tool(2000)).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    call.say("keep the old token format").await;
    call.answered().await;

    let history = history_of(&runtime, &conversation).await;
    assert_eq!(
        kinds(&history),
        ["Request", "ToolCall", "ToolResult", "Request", "Response"],
        "one task and one answer: {history:#?}"
    );
    assert_eq!(read_mid_turn(&history), ["keep the old token format"]);
    assert_eq!(call.voice.said().matches("keep the old token format").count(), 1, "{}", call.voice.said());
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn live_voice_steers_a_typed_task_and_speaks_its_answer() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let transport = runtime.transport().clone();
    let conversation = web_session("voice-typed");
    let call = VoiceCall::open(&transport, &conversation);

    let typed = send_message(&transport, &conversation, &slow_tool(2000), false).await;
    // The topic socket republishes a typed message's replies on the conversation.
    let (bus, on) = (transport.clone(), conversation.clone());
    tokio::spawn(async move {
        while let Ok(response) = typed.recv_async().await {
            bus.publish_session_event(vizier_core::transport::SessionEvent {
                session: on.clone(),
                frame: vizier_core::transport::SessionFrame::Response(response),
            });
        }
    });
    tokio::time::sleep(Duration::from_millis(600)).await;
    call.say("only the last week").await;
    call.answered().await;

    let history = history_of(&runtime, &conversation).await;
    assert_eq!(read_mid_turn(&history), ["only the last week"]);
    assert_eq!(count_of(&history, "Response"), 1, "{history:#?}");
    assert_eq!(call.voice.said().matches("only the last week").count(), 1, "{}", call.voice.said());
    runtime.shutdown().await.unwrap();
}

/// No round boundary is left to read it at, so it becomes the next turn.
#[tokio::test(flavor = "multi_thread")]
async fn live_voice_a_sentence_said_as_the_task_ends_is_answered_once() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let conversation = web_session("voice-late");
    let call = VoiceCall::open(runtime.transport(), &conversation);

    call.say(&slow_answer("The first is done.", 1500)).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    call.say(&slow_answer("The second is done.", 0)).await;
    call.answered().await;

    let history = history_of(&runtime, &conversation).await;
    assert_eq!(kinds(&history), ["Request", "Response", "Request", "Response"], "{history:#?}");
    let said = call.voice.said();
    assert_eq!(said.matches("The first is done.").count(), 1, "{said}");
    assert_eq!(said.matches("The second is done.").count(), 1, "{said}");
    assert_eq!(journal_rows(&runtime).await, 0);
    runtime.shutdown().await.unwrap();
}

/// A recorded sentence is recognised by the agent's own process while a tool runs, and the
/// running task reads it.
#[tokio::test(flavor = "multi_thread")]
async fn live_voice_a_recorded_sentence_is_heard_while_the_agent_works() {
    use vizier_core::live_voice::{AgentSpeech, Sentence};
    use vizier_core::storage::agent::AgentStorage;
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let mut config = runtime.deps().storage.get_agent("plug").await.unwrap().unwrap();
    config.tools.stt.enabled = true;
    config.tools.stt.settings.provider = SttProvider::Dummyplug;
    config.tools.tts.enabled = true;
    config.tools.tts.settings.provider = TtsProvider::Dummyplug;
    update_agent(&runtime, "plug", config.clone()).await;

    let conversation = web_session("voice-recorded");
    let call = VoiceCall::open(runtime.transport(), &conversation);
    call.session.set_engines(AgentSpeech::of_call(runtime.deps(), &conversation, &config));
    call.say(&slow_tool(4000)).await;
    tokio::time::sleep(Duration::from_millis(600)).await;

    let stored = runtime.deps().file_manager.upload("u-2.wav", b"RIFF".to_vec()).await.unwrap();
    call.session.hear(Sentence {
        id: "u-2".into(),
        request: VizierRequest { user: "e2e".into(), timestamp: vizier_core::time::now(), ..Default::default() },
        recording: vizier_core::schema::VizierAttachment {
            filename: "u-2.wav".into(),
            content: vizier_core::schema::VizierAttachmentContent::Local(stored.url),
        },
        audio_ms: 100,
        carried: false,
    });
    call.answered().await;

    let history = history_of(&runtime, &conversation).await;
    assert_eq!(read_mid_turn(&history), ["dummyplug transcript"], "{history:#?}");
    assert_eq!(count_of(&history, "Response"), 1, "{history:#?}");
    runtime.shutdown().await.unwrap();
}

/// With speech on people's computers, an agent on Vizier's own models starts without them, has no
/// speech tools, and still answers. Hosted speech is untouched.
#[tokio::test(flavor = "multi_thread")]
async fn on_device_speech_keeps_the_models_off_the_server() {
    use vizier_core::schema::{VizierAttachment, VizierAttachmentContent};
    let Some((_dummyplug, runtime, dir)) = detached_harness_with(vizier_core::config::LocalSpeech::Device).await else {
        return;
    };
    let models = |kind: &str| dir.path().join(".runtime").join(kind);
    let speaking = |stt: SttProvider, tts: TtsProvider| {
        let mut config = agent_config("plug");
        config.tools.stt.enabled = true;
        config.tools.stt.settings.provider = stt;
        config.tools.tts.enabled = true;
        config.tools.tts.settings.provider = tts;
        config
    };

    update_agent(&runtime, "plug", speaking(SttProvider::Whisper, TtsProvider::Kokoro)).await;
    let session = web_session("on-device");
    let audio_tools = r#"{"tool":"list_tool_functions","arguments":{"category":"audio"}}"#;
    let tools = chat(runtime.transport(), &session, audio_tools).await;
    assert!(!tools.contains("stt_transcribe") && !tools.contains("tts_generate"), "{tools}");

    // A recording that reaches the agent without its words is told as one, not made up.
    let stored = runtime.deps().file_manager.upload("a.wav", b"RIFF".to_vec()).await.unwrap();
    let recording = VizierAttachment { filename: "a.wav".into(), content: VizierAttachmentContent::Local(stored.url) };
    let answers = runtime
        .transport()
        .send_request(
            session.clone(),
            VizierRequest {
                user: "e2e".into(),
                content: VizierRequestContent::AudioChat(recording, None),
                timestamp: vizier_core::time::now(),
                ..Default::default()
            },
            None,
        )
        .await;
    assert!(answers.is_ok());
    eventually(60, || async { count_of(&history_of(&runtime, &session).await, "Response") == 2 }).await;
    assert!(!models("stt").exists() && !models("tts").exists(), "no speech model was fetched");

    update_agent(&runtime, "plug", speaking(SttProvider::Dummyplug, TtsProvider::Dummyplug)).await;
    let tools = chat(runtime.transport(), &web_session("hosted"), audio_tools).await;
    assert!(tools.contains("stt_transcribe") && tools.contains("tts_generate"), "{tools}");
    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn live_voice_a_sound_nobody_understands_leaves_the_task_running() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let conversation = web_session("voice-noise");
    let call = VoiceCall::open(runtime.transport(), &conversation);

    call.say(&slow_tool(1500)).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    call.session.open_utterance("u-2");
    call.session.push_audio("u-2", &[0u8; 16_000]);
    // Recognition hears nothing in it, so nothing is sent.
    let _ = call.session.close_utterance("u-2");
    call.answered().await;

    let history = history_of(&runtime, &conversation).await;
    assert_eq!(kinds(&history), ["Request", "ToolCall", "ToolResult", "Response"], "{history:#?}");
    assert!(!call.voice.said().is_empty(), "and its answer is spoken");
    runtime.shutdown().await.unwrap();
}

/// A person's message the client named, so it can be sent now.
async fn send_named(
    transport: &VizierTransport,
    session: &VizierSession,
    text: &str,
    name: &str,
    queue: bool,
) -> vizier_core::transport::ResponseStream {
    let (tx, rx) = transport.reply_channel().await.unwrap();
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::Chat(text.into()),
        queue,
        client_timestamp: Some(name.into()),
        ..Default::default()
    };
    transport.send_request(session.clone(), request, Some(tx)).await.unwrap();
    rx
}

async fn press_send_now(transport: &VizierTransport, session: &VizierSession, name: &str) {
    let send_now = VizierRequest {
        timestamp: vizier_core::time::now(),
        content: VizierRequestContent::Command(vizier_core::schema::SEND_NOW.into()),
        client_timestamp: Some(name.into()),
        ..Default::default()
    };
    transport.send_request(session.clone(), send_now, None).await.unwrap();
}

/// Has `plug` talk to a model that asks for these scripts, one round after the other, whatever
/// arrives meanwhile. Dummyplug cannot: it asks for one at a time, and always answers a message
/// read mid-turn.
async fn talk_to_scripted_model(runtime: &VizierRuntime, rounds: Vec<Vec<String>>) {
    use serde_json::json;
    let answer = move |axum::Json(request): axum::Json<serde_json::Value>| {
        let rounds = rounds.clone();
        async move {
            let messages = request["messages"].as_array().unwrap();
            let results: Vec<&serde_json::Value> = messages.iter().filter(|m| m["role"] == "tool").collect();
            // Vizier has the model name a new conversation too, and that is no turn of it.
            let naming = messages.last().is_some_and(|m| m["content"].to_string().contains("summarize (don't execute)"));
            let mut asked = 0;
            let next = rounds.iter().filter(|_| !naming).find(|round| {
                let due = asked == results.len();
                asked += round.len();
                due
            });
            let (message, reason) = match next {
                Some(round) => {
                    let calls: Vec<serde_json::Value> = round
                        .iter()
                        .enumerate()
                        .map(|(at, code)| {
                            let arguments = json!({ "intent": "call", "code": code }).to_string();
                            let function = json!({ "name": "execute_python", "arguments": arguments });
                            json!({ "id": format!("c{}", results.len() + at), "type": "function", "function": function })
                        })
                        .collect();
                    (json!({ "role": "assistant", "content": null, "tool_calls": calls }), "tool_calls")
                }
                None => {
                    let last = results.last().map(|result| result["content"].to_string()).unwrap_or_default();
                    (json!({ "role": "assistant", "content": last }), "stop")
                }
            };
            let usage = json!({ "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 });
            let choice = json!({ "index": 0, "message": message, "finish_reason": reason });
            axum::Json(json!({
                "id": "m", "object": "chat.completion", "created": 0, "model": "dummyplug", "choices": [choice], "usage": usage
            }))
        }
    };
    let app = axum::Router::new().route("/v1/chat/completions", axum::routing::post(answer));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let deps = runtime.deps();
    let credentials = ProviderCredentials { base_url: Some(url), ..Default::default() };
    deps.storage.upsert_provider(&ProviderEntry { id: ProviderId::DUMMYPLUG, credentials }).await.unwrap();
    // Started again, so it talks to the scripted model.
    let mut plug = {
        use vizier_core::storage::agent::AgentStorage as _;
        deps.storage.get_agent("plug").await.unwrap().unwrap()
    };
    plug.thinking_depth = 10;
    deps.agents.update("plug", plug).await.unwrap();
}

/// Where a history holds the one tool result that contains `text`.
fn result_with(history: &[vizier_core::schema::SessionHistory], text: &str) -> usize {
    history
        .iter()
        .position(|h| matches!(&h.content, SessionHistoryContent::ToolResult { content, .. } if content.contains(text)))
        .unwrap_or_else(|| panic!("a result with {text:?}: {history:#?}"))
}

fn result_text(history: &[vizier_core::schema::SessionHistory], at: usize) -> &str {
    match &history[at].content {
        SessionHistoryContent::ToolResult { content, .. } => content,
        other => panic!("not a tool result: {other:?}"),
    }
}

fn first_mid_turn(history: &[vizier_core::schema::SessionHistory]) -> usize {
    history
        .iter()
        .position(|h| matches!(&h.content, SessionHistoryContent::Request(r) if r.mid_turn))
        .unwrap_or_else(|| panic!("the message was read: {history:#?}"))
}

/// A command that marks its start and, `secs` later, its end. The paths are absolute because the
/// shell starts in the home folder.
struct Marked {
    started: PathBuf,
    ended: PathBuf,
    command: String,
}

fn marked(dir: &std::path::Path, name: &str, secs: u32) -> Marked {
    let (started, ended) = (dir.join(format!("{name}-started")), dir.join(format!("{name}-ended")));
    let command = format!(
        "shell_exec(commands='echo run >> {} && sleep {secs} && touch {}')",
        started.display(),
        ended.display()
    );
    Marked { started, ended, command }
}

/// Sends `text` while the turn is busy, and has it read at once.
async fn send_and_press(
    transport: &VizierTransport,
    session: &VizierSession,
    text: &str,
    name: &str,
) -> vizier_core::transport::ResponseStream {
    let waiting = send_named(transport, session, text, name, false).await;
    press_send_now(transport, session, name).await;
    waiting
}

async fn stop(transport: &VizierTransport, session: &VizierSession) {
    let abort = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::Command("abort".into()),
        ..Default::default()
    };
    transport.send_request(session.clone(), abort, None).await.unwrap();
}

/// Sending a waiting message now moves the running script to the background: the turn reads the
/// message at once, and the same run ends later and is delivered once.
#[tokio::test(flavor = "multi_thread")]
async fn send_now_moves_a_running_script_to_the_background() {
    let Some((_dummyplug, runtime, dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = web_session("move-step");
    let slow = marked(dir.path(), "slow", 8);
    let code = format!("{}\nshell_exec(commands='echo after')\n'finished it'", slow.command);

    let first = send_message(transport, &session, &run_python(&code, false, None), false).await;
    eventually(10, || async { slow.started.exists() }).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let pressed = std::time::Instant::now();
    let now = send_and_press(transport, &session, "lorem now", "t1").await;

    assert_eq!(ending(now).await, Ending::Steered);
    assert!(matches!(ending(first).await, Ending::Reply(_)));
    assert!(pressed.elapsed() < Duration::from_secs(5), "{:?}", pressed.elapsed());
    let history = history_of(&runtime, &session).await;
    assert_eq!(read_mid_turn(&history), ["lorem now"]);
    // What the agent reads: the handle and why, then the message.
    let moved = result_with(&history, "moved to the background");
    assert!(moved < first_mid_turn(&history), "{history:#?}");
    let notice: serde_json::Value = serde_json::from_str(result_text(&history, moved)).unwrap();
    assert_eq!(notice["detached"], true);
    assert_eq!(notice["state"], "running");
    // The agent's own tool timeout, which is longer than background work's usual ten minutes.
    assert_eq!(notice["timeout_secs"], 30 * 60);
    let note = notice["note"].as_str().unwrap();
    assert!(note.contains("do not run it again") && note.contains("cancel_detached_script"), "{note}");
    let id = notice["id"].as_str().unwrap();
    let row = script(&runtime, id).await;
    assert_eq!(row.state, vizier_core::schema::DetachedScriptState::Running);
    assert!(row.elapsed_secs(vizier_core::time::now()) >= 1, "counted from when it started");

    eventually(20, || async { !deliveries(&history_of(&runtime, &session).await).is_empty() }).await;
    let row = script(&runtime, id).await;
    assert_eq!(row.state, vizier_core::schema::DetachedScriptState::Succeeded, "{row:?}");
    assert_eq!(row.tool_call_count(), 2, "{row:?}");
    eventually(10, || async { journal_rows(&runtime).await == 0 }).await;
    let delivered = deliveries(&history_of(&runtime, &session).await);
    assert_eq!(delivered.len(), 1, "{delivered:?}");
    assert!(delivered[0].contains(id) && delivered[0].contains("finished it"), "{delivered:?}");
    assert!(slow.ended.exists());
    assert_eq!(std::fs::read_to_string(slow.started).unwrap().lines().count(), 1, "never started over");

    runtime.shutdown().await.unwrap();
}

/// The agent can stop a script it was told was moved, like any background work.
#[tokio::test(flavor = "multi_thread")]
async fn the_agent_cancels_a_script_send_now_moved() {
    let Some((_dummyplug, runtime, dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = web_session("move-cancel");
    let slow = marked(dir.path(), "slow", 6);

    let first = send_message(transport, &session, &run_python(&slow.command, false, None), false).await;
    eventually(10, || async { slow.started.exists() }).await;
    let now = send_and_press(transport, &session, "lorem now", "t1").await;
    assert_eq!(ending(now).await, Ending::Steered);
    assert!(matches!(ending(first).await, Ending::Reply(_)));
    let history = history_of(&runtime, &session).await;
    let id = handle_id(result_text(&history, result_with(&history, "moved to the background")));

    let reply = call_tool(&runtime, &session, "cancel_detached_script", serde_json::json!({ "id": id })).await;
    assert!(reply.contains("cancelled"), "{reply}");
    assert_eq!(script(&runtime, &id).await.state, vizier_core::schema::DetachedScriptState::Cancelled);
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert!(!slow.ended.exists(), "its command was stopped");
    assert!(deliveries(&history_of(&runtime, &session).await).is_empty());

    runtime.shutdown().await.unwrap();
}

/// Of the scripts a round asked for, the running one moves and the ones after it never run.
#[tokio::test(flavor = "multi_thread")]
async fn send_now_leaves_the_rest_of_the_round_unrun() {
    let Some((_dummyplug, runtime, dir)) = detached_harness().await else {
        return;
    };
    let (slow, next) = (marked(dir.path(), "slow", 4), marked(dir.path(), "next", 0));
    talk_to_scripted_model(&runtime, vec![vec![slow.command.clone(), next.command.clone()]]).await;
    let transport = runtime.transport();
    let session = web_session("move-round");

    let first = send_message(transport, &session, "go", false).await;
    eventually(10, || async { slow.started.exists() }).await;
    let now = send_and_press(transport, &session, "lorem now", "t1").await;
    assert_eq!(ending(now).await, Ending::Steered);
    assert!(matches!(ending(first).await, Ending::Reply(_)));

    let history = history_of(&runtime, &session).await;
    let (moved, cut) = (result_with(&history, "moved to the background"), result_with(&history, "Interrupted:"));
    assert!(moved < cut && cut < first_mid_turn(&history), "{history:#?}");
    eventually(15, || async { !deliveries(&history_of(&runtime, &session).await).is_empty() }).await;
    assert!(slow.ended.exists());
    assert!(!next.started.exists(), "the second script never ran");

    runtime.shutdown().await.unwrap();
}

/// A conversation of the WebUI, where a person can be asked for a secret.
fn webui_session(topic: &str) -> VizierSession {
    VizierSession("plug".into(), VizierChannelId::HTTP("e2e".into(), "webui".into()), Some(topic.into()))
}

/// A script waiting on the person needs its turn, so it is cut off and its dialog closed.
#[tokio::test(flavor = "multi_thread")]
async fn send_now_cuts_off_a_script_waiting_on_the_person() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = webui_session("asks");
    let open = || runtime.deps().questions.open_asks(&session);

    let ask = run_python("ask_sensitive_input(purpose='to go on')", false, None);
    let first = send_message(transport, &session, &ask, false).await;
    eventually(10, || async { !open().is_empty() }).await;
    let now = send_and_press(transport, &session, "lorem now", "t1").await;
    assert_eq!(ending(now).await, Ending::Steered);
    assert!(matches!(ending(first).await, Ending::Reply(_)));
    let history = history_of(&runtime, &session).await;
    assert!(result_with(&history, "Interrupted:") < first_mid_turn(&history), "{history:#?}");
    assert!(open().is_empty(), "the dialog closed");

    runtime.shutdown().await.unwrap();
}

/// Stop closes the dialog of the script it ends, and the conversation can ask again at once.
#[tokio::test(flavor = "multi_thread")]
async fn abort_closes_the_dialog_a_script_was_waiting_on() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = webui_session("abort-asks");
    let open = || runtime.deps().questions.open_asks(&session);
    let ask = run_python("ask_sensitive_input(purpose='to go on')", false, None);

    let _first = send_message(transport, &session, &ask, false).await;
    eventually(10, || async { !open().is_empty() }).await;
    let stopped = open();
    stop(transport, &session).await;
    eventually(5, || async { open().is_empty() }).await;

    let _second = send_message(transport, &session, &ask, false).await;
    eventually(10, || async { !open().is_empty() }).await;
    assert_ne!(open(), stopped);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!open().is_empty(), "the stopped turn's end leaves the new dialog alone");

    runtime.shutdown().await.unwrap();
}

/// A script that has asked its questions was about to end the turn with them, so it is cut off,
/// along with the command it is running, and the questions go with it.
#[tokio::test(flavor = "multi_thread")]
async fn send_now_cuts_off_a_script_that_asked_questions() {
    use vizier_core::storage::question::QuestionStorage as _;
    let Some((_dummyplug, runtime, dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = webui_session("asked");
    let slow = marked(dir.path(), "slow", 5);
    let code = format!(
        "ask_question(questions=[{{'id': 'go', 'prompt': 'Go on?', 'type': 'confirm'}}])\n{}",
        slow.command
    );

    let first = send_message(transport, &session, &run_python(&code, false, None), false).await;
    eventually(10, || async { slow.started.exists() }).await;
    let storage = &runtime.deps().storage;
    assert_eq!(storage.open_question_sets(&session).await.unwrap().len(), 1);
    let now = send_and_press(transport, &session, "lorem now", "t1").await;
    assert_eq!(ending(now).await, Ending::Steered);
    assert!(matches!(ending(first).await, Ending::Reply(_)));
    let history = history_of(&runtime, &session).await;
    assert!(result_with(&history, "Interrupted:") < first_mid_turn(&history), "{history:#?}");
    assert!(storage.open_question_sets(&session).await.unwrap().is_empty(), "the questions are withdrawn");
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(!slow.ended.exists(), "its command was stopped");

    runtime.shutdown().await.unwrap();
}

/// A script that moved before it asked is told that it cannot ask any more.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_send_now_moved_cannot_ask_the_person() {
    let Some((_dummyplug, runtime, dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = webui_session("asks-later");
    let slow = marked(dir.path(), "slow", 3);
    let code = format!("{}\nask_sensitive_input(purpose='to go on')", slow.command);

    let first = send_message(transport, &session, &run_python(&code, false, None), false).await;
    eventually(10, || async { slow.started.exists() }).await;
    let now = send_and_press(transport, &session, "lorem now", "t1").await;
    assert_eq!(ending(now).await, Ending::Steered);
    assert!(matches!(ending(first).await, Ending::Reply(_)));
    eventually(15, || async { !deliveries(&history_of(&runtime, &session).await).is_empty() }).await;
    let delivered = deliveries(&history_of(&runtime, &session).await);
    assert!(delivered[0].contains("ask_sensitive_input is not available any more"), "{delivered:?}");
    assert!(runtime.deps().questions.open_asks(&session).is_empty());

    runtime.shutdown().await.unwrap();
}

/// Stop ends the step the turn is on and every script Send now moved out of it, and moves
/// nothing itself.
#[tokio::test(flavor = "multi_thread")]
async fn abort_stops_the_turn_and_the_scripts_send_now_moved() {
    use vizier_core::{schema::DetachedScriptState, storage::detached_script::DetachedScriptStorage as _};
    let Some((_dummyplug, runtime, dir)) = detached_harness().await else {
        return;
    };
    let (moved, current) = (marked(dir.path(), "moved", 8), marked(dir.path(), "current", 8));
    talk_to_scripted_model(&runtime, vec![vec![moved.command.clone()], vec![current.command.clone()]]).await;
    let transport = runtime.transport();
    let session = web_session("abort-moved");

    let _first = send_message(transport, &session, "go", false).await;
    eventually(10, || async { moved.started.exists() }).await;
    let now = send_and_press(transport, &session, "lorem now", "t1").await;
    assert_eq!(ending(now).await, Ending::Steered);
    eventually(10, || async { current.started.exists() }).await;
    stop(transport, &session).await;

    let rows = || async { runtime.deps().storage.list_detached_scripts(&session, 50).await.unwrap() };
    eventually(5, || async { rows().await.iter().all(|row| row.state == DetachedScriptState::Cancelled) }).await;
    let rows = rows().await;
    assert_eq!(rows.len(), 1, "the step it stopped is not moved: {rows:#?}");
    assert_eq!(rows[0].cancelled_by, Some(vizier_core::schema::Canceller::Person("e2e".into())));
    tokio::time::sleep(Duration::from_secs(9)).await;
    assert!(!moved.ended.exists() && !current.ended.exists(), "both commands were stopped");
    assert!(deliveries(&history_of(&runtime, &session).await).is_empty());

    runtime.shutdown().await.unwrap();
}

/// A moved script outlives its turn, so Stop reaches it with no turn running. What the agent put
/// in the background itself keeps running.
#[tokio::test(flavor = "multi_thread")]
async fn abort_with_no_turn_running_stops_only_what_send_now_moved() {
    use vizier_core::schema::DetachedScriptState;
    let Some((_dummyplug, runtime, dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = web_session("abort-idle");
    let (own, moved) = (marked(dir.path(), "own", 8), marked(dir.path(), "moved", 6));

    let own_id = handle_id(&chat(transport, &session, &run_python(&own.command, true, None)).await);
    let first = send_message(transport, &session, &run_python(&moved.command, false, None), false).await;
    eventually(10, || async { moved.started.exists() }).await;
    let now = send_and_press(transport, &session, "lorem now", "t1").await;
    assert_eq!(ending(now).await, Ending::Steered);
    assert!(matches!(ending(first).await, Ending::Reply(_)));
    let history = history_of(&runtime, &session).await;
    let moved_id = handle_id(result_text(&history, result_with(&history, "moved to the background")));
    eventually(10, || async { journal_rows(&runtime).await == 0 }).await;

    stop(transport, &session).await;
    eventually(5, || async { script(&runtime, &moved_id).await.state == DetachedScriptState::Cancelled }).await;
    eventually(15, || async { !deliveries(&history_of(&runtime, &session).await).is_empty() }).await;
    let delivered = deliveries(&history_of(&runtime, &session).await);
    assert!(delivered.len() == 1 && delivered[0].contains(&own_id), "{delivered:?}");
    assert_eq!(script(&runtime, &own_id).await.state, DetachedScriptState::Succeeded);
    assert!(own.ended.exists() && !moved.ended.exists());

    runtime.shutdown().await.unwrap();
}

/// A model call still being waited on is dropped, and asked again with the message.
#[tokio::test(flavor = "multi_thread")]
async fn send_now_cuts_off_a_model_call() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = web_session("cut-model");

    let first = send_message(transport, &session, &slow_answer("late", 9_000), false).await;
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let now = send_named(transport, &session, "lorem now", "t1", false).await;
    let pressed = std::time::Instant::now();
    press_send_now(transport, &session, "t1").await;

    assert_eq!(ending(now).await, Ending::Steered);
    assert!(matches!(ending(first).await, Ending::Reply(_)));
    assert!(pressed.elapsed() < Duration::from_secs(5), "{:?}", pressed.elapsed());
    let history = history_of(&runtime, &session).await;
    assert_eq!(read_mid_turn(&history), ["lorem now"], "{history:#?}");

    runtime.shutdown().await.unwrap();
}

/// A queued message sent now is read by the running turn; the one queued before it still runs
/// after.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_message_sent_now_joins_the_turn() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = web_session("send-now");
    let code = "shell_exec(commands='sleep 30')\n'done'";
    let first = send_message(transport, &session, &run_python(code, false, None), false).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let later = send_named(transport, &session, "lorem later", "t1", true).await;
    let now = send_named(transport, &session, "lorem now", "t2", true).await;
    press_send_now(transport, &session, "t2").await;

    assert!(matches!(ending(first).await, Ending::Reply(_)));
    assert_eq!(ending(now).await, Ending::Steered);
    assert!(matches!(ending(later).await, Ending::Reply(_)), "its own turn");
    let history = history_of(&runtime, &session).await;
    assert_eq!(read_mid_turn(&history), ["lorem now"], "{history:#?}");
    assert!(chat_texts(&history).contains(&("lorem later".into(), false, true)));
    assert!(
        !history.iter().any(|h| matches!(h.content, SessionHistoryContent::Command(_))),
        "the command itself is not part of the conversation"
    );
    // The last turn's row goes just after its reply.
    eventually(10, || async { journal_rows(&runtime).await == 0 }).await;

    runtime.shutdown().await.unwrap();
}

/// E4: a turn that ends with no further round leaves the message for a turn of its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_the_turn_never_reaches_runs_after_it() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = web_session("fallback");

    let first = send_message(transport, &session, &slow_answer("done", 1500), false).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let second = send_message(transport, &session, "second", false).await;

    assert_eq!(ending(first).await, Ending::Reply("done".into()));
    assert!(
        matches!(ending(second).await, Ending::Reply(_)),
        "its own turn"
    );
    let history = history_of(&runtime, &session).await;
    assert!(read_mid_turn(&history).is_empty(), "{history:#?}");
    assert!(chat_texts(&history).contains(&("second".into(), false, false)));

    runtime.shutdown().await.unwrap();
}

/// E5: `/abort` drops a message that was waiting for the turn.
#[tokio::test(flavor = "multi_thread")]
async fn abort_drops_a_waiting_message() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = web_session("abort");

    let _first = send_message(transport, &session, &slow_tool(2000), false).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let _waiting = send_message(transport, &session, "wait", false).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let abort = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::Command("abort".into()),
        metadata: serde_json::json!({}),
        ..Default::default()
    };
    transport
        .send_request(session.clone(), abort, None)
        .await
        .unwrap();

    tokio::time::sleep(Duration::from_secs(4)).await;
    let history = history_of(&runtime, &session).await;
    assert!(
        !chat_texts(&history).iter().any(|(text, ..)| text == "wait"),
        "{history:#?}"
    );
    assert_eq!(journal_rows(&runtime).await, 0);

    runtime.shutdown().await.unwrap();
}

/// E6: vizier stops mid-turn with a message waiting; the next start resumes the turn and reads
/// the message exactly once. An in-process agent update is not used here: a
/// turn cut off before its first step is not resumed by an update today, steering or not.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_mid_turn_reads_the_message_exactly_once() {
    let Some((_dummyplug, runtime, dir)) = detached_harness().await else {
        return;
    };
    let session = web_session("restart");

    let _first = send_message(runtime.transport(), &session, &slow_tool(2500), false).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let _waiting = send_message(runtime.transport(), &session, "after restart", false).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    runtime.shutdown().await.unwrap();

    // The next start takes the agent over and re-sends what the last one left, in order.
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    eventually(45, || async {
        history_of(&runtime, &session)
            .await
            .iter()
            .any(|h| matches!(h.content, SessionHistoryContent::Response(_)))
    })
    .await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let history = history_of(&runtime, &session).await;
    let copies = chat_texts(&history)
        .into_iter()
        .filter(|(text, ..)| text == "after restart")
        .count();
    assert_eq!(copies, 1, "in history exactly once: {history:#?}");
    let replies: Vec<String> = history
        .iter()
        .filter_map(|h| match &h.content {
            SessionHistoryContent::Response(r) => match &r.content {
                VizierResponseContent::Message { content, .. } => Some(content.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(replies.len(), 1, "answered once: {history:#?}");
    assert_eq!(
        replies[0], "**Read mid-turn**:\nafter restart",
        "{history:#?}"
    );
    assert_eq!(read_mid_turn(&history), ["after restart"]);
    assert_eq!(journal_rows(&runtime).await, 0);

    runtime.shutdown().await.unwrap();
}

/// Spec 063 quickstart §0–§2: `ui_render` through the real loop. A new page with no tab open is
/// saved, drawn from a history entry, reported unchecked and ends the turn; an edit makes the next
/// version; a stale base, another conversation and an ambiguous edit are refused and the turn goes
/// on; the guide is read through `describe_tool_function`.
#[tokio::test(flavor = "multi_thread")]
async fn ui_pages_are_drawn_versioned_and_refused_through_the_loop() {
    use vizier_core::storage::ui_page::UiPageStorage;
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let session = web_session("pages");
    let call = |code: &str| run_python(code, false, None);

    // §0: the guide.
    let guide = chat(
        runtime.transport(),
        &session,
        &serde_json::json!({ "tool": "describe_tool_function", "arguments": { "name": "ui_render" } }).to_string(),
    )
    .await;
    assert!(guide.contains("guide") && guide.contains("base_version"), "{guide}");

    // §1: a new page, no tab open.
    chat(runtime.transport(), &session, &call("ui_render(title='Hello', html='<h1>Hi</h1><p>one</p>')")).await;
    let history = history_of(&runtime, &session).await;
    let (page_id, version) = history
        .iter()
        .find_map(|h| match &h.content {
            SessionHistoryContent::UiPage { page_id, version, .. } => Some((page_id.clone(), *version)),
            _ => None,
        })
        .expect("a UiPage entry");
    assert_eq!(version, 1);
    let stored = runtime.deps().storage.get_ui_page_version(&page_id, 1).await.unwrap().unwrap();
    assert_eq!(stored.verification, serde_json::json!({ "state": "unverified", "reason": "no_tab" }));
    assert!(matches!(history.last().map(|h| &h.content), Some(SessionHistoryContent::Response(_))));

    // §2: an edit makes version 2 from version 1.
    let edit = format!("ui_render(page='{page_id}', base_version=1, edits=[{{'find': 'Hi', 'replace': 'Hello there'}}])");
    chat(runtime.transport(), &session, &call(&edit)).await;
    let page = runtime.deps().storage.get_ui_page(&page_id).await.unwrap().unwrap();
    assert_eq!(page.latest_version, 2);
    let html = runtime.deps().ui_pages.html(&page, 2).await.unwrap().unwrap();
    assert_eq!(html, "<h1>Hello there</h1><p>one</p>");

    // The same edit again is stale; the refusal reaches the model and the turn goes on.
    let stale = chat(runtime.transport(), &session, &call(&edit)).await;
    assert!(stale.contains("stale_base") && stale.contains("\\\"latest\\\":2") || stale.contains("\"latest\":2"), "{stale}");
    assert_eq!(runtime.deps().storage.get_ui_page(&page_id).await.unwrap().unwrap().latest_version, 2);

    // An ambiguous find names the edit and the count.
    let ambiguous = format!("ui_render(page='{page_id}', base_version=2, edits=[{{'find': '<', 'replace': '['}}])");
    let refused = chat(runtime.transport(), &session, &call(&ambiguous)).await;
    assert!(refused.contains("edit_ambiguous"), "{refused}");

    // Another conversation cannot change it.
    let other = web_session("elsewhere");
    let foreign = chat(runtime.transport(), &other, &call(&format!("ui_render(page='{page_id}', base_version=2, html='<p>x</p>')"))).await;
    assert!(foreign.contains("other_conversation"), "{foreign}");

    runtime.shutdown().await.unwrap();
}

// --- Consultations ------------------------------------------------------------------

/// Create `id`, owned by `owner` (a user id) or by nobody, on the dummyplug provider.
async fn create_agent(runtime: &VizierRuntime, id: &str, owner: Option<&str>) {
    let mut config = agent_config(id);
    config.owner_id = owner.map(str::to_string);
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create { agent_id: id.into(), config, resp })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create {id} failed: {e}"),
    }
}

/// The harness plus `beta`, owned by the person `e2e` who talks to `plug`, and `gamma`, owned by
/// nobody, so `e2e` may consult `beta` and not `gamma`.
async fn consultation_harness() -> Option<(Dummyplug, VizierRuntime, tempfile::TempDir)> {
    let (dummyplug, runtime, dir) = detached_harness().await?;
    let storage = &runtime.deps().storage;
    let role = storage.create_role("chatter", vec![], false).await.unwrap();
    let person = storage.create_user("e2e", "", &role.role_id).await.unwrap();
    create_agent(&runtime, "beta", Some(&person.user_id)).await;
    create_agent(&runtime, "gamma", None).await;
    Some((dummyplug, runtime, dir))
}

/// A request the consultee's dummyplug answers with `say`, after `delay_ms`.
fn answer_with(say: &str, delay_ms: u64) -> String {
    serde_json::json!({ "say": say, "delay_ms": delay_ms }).to_string()
}

fn consultation_id(reply: &str) -> String {
    let start = reply
        .find("\"c_")
        .unwrap_or_else(|| panic!("a consultation id in the reply: {reply}"))
        + 1;
    reply[start..start + 10].to_string()
}

fn consultation_deliveries(history: &[vizier_core::schema::SessionHistory]) -> Vec<String> {
    deliveries(history)
        .into_iter()
        .filter(|text| text.contains("[Consultation update]"))
        .collect()
}

/// Quickstart §1 and §5: a consultation runs as the consulted agent in its own conversation,
/// and the wait hands its answer back in the same step; an agent the person may not use, and
/// the caller itself, are refused before anything starts.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_consults_another_and_gets_its_answer_back() {
    let Some((_dummyplug, runtime, _dir)) = consultation_harness().await else { return };
    let session = web_session("consult");
    let code = format!(
        "r = consult_agent(consultations=[{{'agent': 'beta', 'request': {request:?}}}])
w = wait_consultations(ids=[x['id'] for x in r['consultations']])
[(x['state'], x['result'], x['consultee']) for x in w['consultations']]",
        request = answer_with("pong", 0)
    );
    let reply = chat(runtime.transport(), &session, &run_python(&code, false, None)).await;
    assert!(reply.contains("answered") && reply.contains("pong") && reply.contains("beta"), "{reply}");

    // The work happened in beta's own consultation conversation, framed as a consultation.
    use vizier_core::storage::subagent::SubagentStorage;
    let rows = runtime.deps().storage.list_subagents(&session, 50).await.unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert!(row.id.starts_with("c_") && row.consultee_id.as_deref() == Some("beta"));
    let consulted = row.worker_session();
    assert_eq!(consulted.0, "beta");
    assert_eq!(consulted.1, VizierChannelId::Consultation("plug".into()));
    let theirs = history_of(&runtime, &consulted).await;
    let first = theirs
        .iter()
        .find_map(|h| match &h.content {
            SessionHistoryContent::Request(r) => Some(r.generate_frontmatter().unwrap()),
            _ => None,
        })
        .expect("beta received the request");
    for line in ["sender: plug", "via: consultation", "consultation: 1 of 1", "on_behalf_of: e2e"] {
        assert!(first.contains(line), "{line} in {first}");
    }
    // Nothing of it reached the person's own conversation with beta.
    assert!(history_of(&runtime, &VizierSession("beta".into(), VizierChannelId::HTTP("e2e".into(), "harness".into()), Some("consult".into()))).await.is_empty());

    let refused = call_tool(&runtime, &session, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "gamma", "request": "hi" }]
    })).await;
    assert!(refused.contains("unknown_agent"), "{refused}");
    let nope = call_tool(&runtime, &session, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "nope", "request": "hi" }]
    })).await;
    assert!(nope.contains("unknown_agent"), "the same answer as for a stranger: {nope}");
    let me = call_tool(&runtime, &session, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "plug", "request": "hi" }]
    })).await;
    assert!(me.contains("\"self\""), "{me}");
    let listed = call_tool(&runtime, &session, "list_consultable_agents", serde_json::json!({})).await;
    assert!(listed.contains("beta") && !listed.contains("gamma"), "{listed}");
    assert_eq!(runtime.deps().storage.list_subagents(&session, 50).await.unwrap().len(), 1, "no refused one started");

    runtime.shutdown().await.unwrap();
}

/// Quickstart §2.1: a consultation nobody waits for is delivered once, after the turn that
/// started it has ended.
#[tokio::test(flavor = "multi_thread")]
async fn an_unwaited_consultation_is_delivered_once() {
    let Some((_dummyplug, runtime, _dir)) = consultation_harness().await else { return };
    let session = web_session("later");
    let started = call_tool(&runtime, &session, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "beta", "request": answer_with("late", 2_000) }]
    })).await;
    let id = consultation_id(&started);
    eventually(30, || async { !consultation_deliveries(&history_of(&runtime, &session).await).is_empty() }).await;
    let delivered = consultation_deliveries(&history_of(&runtime, &session).await);
    assert!(delivered[0].contains(&id) && delivered[0].contains("beta") && delivered[0].contains("late"), "{delivered:?}");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(consultation_deliveries(&history_of(&runtime, &session).await).len(), 1);

    runtime.shutdown().await.unwrap();
}

/// A request that makes the consultee ask the agent consulting it one question.
fn ask_back(question: &str) -> String {
    serde_json::json!({ "tool": "execute_python", "arguments": {
        "intent": "ask the consulting agent",
        "code": format!("ask_consulting_agent(question={question:?})"),
    }})
    .to_string()
}

/// Quickstart §3, §4 and §7.2: the consultee asks back and is answered in the same
/// conversation, a follow-up continues it once it has answered, a stop ends one, and a deleted
/// consultee's open consultation is delivered as stopped.
#[tokio::test(flavor = "multi_thread")]
async fn a_consultation_asks_back_follows_up_stops_and_outlives_its_consultee_once() {
    let Some((_dummyplug, runtime, _dir)) = consultation_harness().await else { return };
    let session = web_session("talk");
    let started = call_tool(&runtime, &session, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "beta", "request": ask_back("eu or us?") }]
    })).await;
    let id = consultation_id(&started);
    let waited = call_tool(&runtime, &session, "wait_consultations", serde_json::json!({ "ids": [id] })).await;
    assert!(waited.contains("asking") && waited.contains("eu or us?"), "{waited}");

    let replied = call_tool(&runtime, &session, "reply_consultation", serde_json::json!({
        "id": id, "text": answer_with("eu it is", 0)
    })).await;
    assert!(replied.contains("running"), "{replied}");
    let waited = call_tool(&runtime, &session, "wait_consultations", serde_json::json!({ "ids": [id] })).await;
    assert!(waited.contains("answered") && waited.contains("eu it is"), "{waited}");

    let followed = call_tool(&runtime, &session, "reply_consultation", serde_json::json!({
        "id": id, "text": answer_with("and again", 0)
    })).await;
    assert!(followed.contains("running") && followed.contains("\"follow_ups\":1"), "{followed}");
    let waited = call_tool(&runtime, &session, "wait_consultations", serde_json::json!({ "ids": [id] })).await;
    assert!(waited.contains("answered") && waited.contains("and again"), "{waited}");
    // One conversation on beta's side holds all of it.
    use vizier_core::storage::subagent::SubagentStorage;
    let row = runtime.deps().storage.get_subagent(&id).await.unwrap().unwrap();
    let theirs = history_of(&runtime, &row.worker_session()).await;
    let vias: Vec<String> = theirs
        .iter()
        .filter_map(|h| match &h.content {
            SessionHistoryContent::Request(r) => r
                .generate_frontmatter()
                .ok()
                .and_then(|f| f.lines().find(|l| l.starts_with("via:")).map(str::to_string)),
            _ => None,
        })
        .collect();
    assert_eq!(vias, ["via: consultation", "via: consultation_reply", "via: consultation_followup"]);

    // A stop ends one consultation; a reply to it is refused.
    let slow = consultation_id(&call_tool(&runtime, &session, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "beta", "request": answer_with("too late", 8_000) }]
    })).await);
    let stopped = call_tool(&runtime, &session, "stop_consultation", serde_json::json!({ "id": slow })).await;
    assert!(stopped.contains("stopped"), "{stopped}");
    let refused = call_tool(&runtime, &session, "reply_consultation", serde_json::json!({ "id": slow, "text": "x" })).await;
    assert!(refused.contains("not_waiting"), "{refused}");
    // The workers' tools do not manage consultations.
    let foreign = call_tool(&runtime, &session, "get_subagent", serde_json::json!({ "id": slow })).await;
    assert!(foreign.contains("unknown_subagent"), "{foreign}");

    // Deleting the consultee stops its open consultation and tells the agent that asked.
    let open = consultation_id(&call_tool(&runtime, &session, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "beta", "request": answer_with("never", 8_000) }]
    })).await);
    let (resp, deleted) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Delete { agent_id: "beta".into(), delete_workspace: false, resp })
        .await
        .unwrap();
    tokio::time::timeout(TURN_TIMEOUT, deleted).await.unwrap().unwrap();
    eventually(30, || async {
        consultation_deliveries(&history_of(&runtime, &session).await)
            .iter()
            .any(|d| d.contains(&open) && d.contains("the consulted agent was deleted"))
    })
    .await;
    let row = runtime.deps().storage.get_subagent(&open).await.unwrap().unwrap();
    assert_eq!(row.stop_reason, Some(vizier_core::schema::SubagentStopReason::ConsulteeDeleted));

    runtime.shutdown().await.unwrap();
}

/// Quickstart §2.2 and §2.3: aborting the asking turn does not stop its
/// consultation, and a consulted agent restarted mid-work resumes it; the answer arrives once.
#[tokio::test(flavor = "multi_thread")]
async fn a_consultation_outlives_an_abort_and_a_consultee_restart() {
    let Some((_dummyplug, runtime, _dir)) = consultation_harness().await else { return };
    let session = web_session("survive");
    let id = consultation_id(&call_tool(&runtime, &session, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "beta", "request": answer_with("survived", 3_000) }]
    })).await);
    // The person aborts the conversation's turn: only the asking agent's turn stops.
    let abort = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::Command("abort".into()),
        metadata: serde_json::json!({}),
        ..Default::default()
    };
    runtime.transport().send_request(session.clone(), abort, None).await.unwrap();
    // And the consulted agent is restarted while it works.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut config = agent_config("beta");
    config.owner_id = runtime.deps().storage.get_user("e2e").await.unwrap().map(|u| u.user_id);
    config.description = Some("restarted".into());
    let (resp, updated) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Update { agent_id: "beta".into(), config, resp })
        .await
        .unwrap();
    assert!(matches!(tokio::time::timeout(TURN_TIMEOUT, updated).await.unwrap().unwrap(), AgentCommandResult::Ok(_)));

    eventually(45, || async { !consultation_deliveries(&history_of(&runtime, &session).await).is_empty() }).await;
    let delivered = consultation_deliveries(&history_of(&runtime, &session).await);
    assert!(delivered[0].contains(&id) && delivered[0].contains("survived"), "{delivered:?}");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(consultation_deliveries(&history_of(&runtime, &session).await).len(), 1, "once");

    runtime.shutdown().await.unwrap();
}

/// Quickstart §7.1: deleting the asking conversation removes its
/// consultations and the consulted agent's copy of each.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_the_asking_conversation_removes_the_consultees_copy() {
    use vizier_core::storage::subagent::SubagentStorage;
    let Some((_dummyplug, runtime, _dir)) = consultation_harness().await else { return };
    let session = web_session("gone");
    let code = format!(
        "r = consult_agent(consultations=[{{'agent': 'beta', 'request': {request:?}}}])
wait_consultations(ids=[x['id'] for x in r['consultations']])",
        request = answer_with("kept?", 0)
    );
    chat(runtime.transport(), &session, &run_python(&code, false, None)).await;
    let row = runtime.deps().storage.list_subagents(&session, 50).await.unwrap().remove(0);
    let theirs = row.worker_session();
    assert!(!history_of(&runtime, &theirs).await.is_empty());

    let workers = runtime.deps().subagents.delete_session(&session).await;
    vizier_core::agents::subagents::delete_worker_conversations(&runtime.deps().session_files, workers).await;

    assert!(runtime.deps().storage.get_subagent(&row.id).await.unwrap().is_none());
    assert!(history_of(&runtime, &theirs).await.is_empty(), "the consultee's copy goes too");
    runtime.shutdown().await.unwrap();
}

/// A worker's turn survives its agent being updated. Found by spec 064: the
/// next instance took the handed-on turn for a duplicate delivery and dropped it, because the row
/// already carried the process's fence; `hand_on_queued` now releases the claim first.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_turn_survives_its_agent_being_updated() {
    use vizier_core::storage::subagent::SubagentStorage;
    let Some((_dummyplug, runtime, _dir)) = consultation_harness().await else { return };
    let session = web_session("probe");
    let out = call_tool(&runtime, &session, "spawn_subagents", serde_json::json!({
        "tasks": [{ "task": answer_with("worker survived", 3_000) }]
    })).await;
    let start = out.find("\"s_").unwrap() + 1;
    let id = out[start..start + 10].to_string();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut config = agent_config("plug");
    config.description = Some("restarted".into());
    let (resp, updated) = tokio::sync::oneshot::channel();
    runtime.transport().send_agent_command(AgentCommand::Update { agent_id: "plug".into(), config, resp }).await.unwrap();
    tokio::time::timeout(TURN_TIMEOUT, updated).await.unwrap().unwrap();
    for _ in 0..20 {
        let row = runtime.deps().storage.get_subagent(&id).await.unwrap().unwrap();
        if row.state != vizier_core::schema::SubagentState::Running { break }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let row = runtime.deps().storage.get_subagent(&id).await.unwrap().unwrap();
    assert_eq!(row.state, vizier_core::schema::SubagentState::Answered);
    assert_eq!(row.result.as_deref(), Some("worker survived"));
    runtime.shutdown().await.unwrap();
}

// ---------------------------------------------------------------------------------------------
// Spec 065: media usage accounting, through the real loop on the dummyplug media provider.

use vizier_core::{
    schema::{
        agent::{
            EmbeddingConfig, EmbeddingProvider, ImageGenProvider, IndexerConfig, SttProvider,
            TtsProvider,
        },
        usage::{UsageActivity, UsageKind},
    },
    storage::usage::{UsageGroup, UsageGrouping, UsageQuery, UsageStorage},
};

/// An agent whose every media tool and its embeddings run on dummyplug.
async fn create_media_agent(runtime: &VizierRuntime, id: &str) {
    let mut config = agent_config(id);
    config.tools.image_gen.enabled = true;
    config.tools.image_gen.settings.provider = ImageGenProvider::Dummyplug;
    config.tools.tts.enabled = true;
    config.tools.tts.settings.provider = TtsProvider::Dummyplug;
    config.tools.stt.enabled = true;
    config.tools.stt.settings.provider = SttProvider::Dummyplug;
    config.embedding = Some(EmbeddingConfig {
        provider: EmbeddingProvider::Dummyplug,
        model: "dummyplug-embed".into(),
    });
    config.indexer = Some(IndexerConfig::default());
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create { agent_id: id.into(), config, resp })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }
}

fn media_session(topic: &str) -> VizierSession {
    VizierSession(
        "media".into(),
        VizierChannelId::HTTP("e2e".into(), "harness".into()),
        Some(topic.into()),
    )
}

async fn usage(runtime: &VizierRuntime, kind: Option<UsageKind>, grouping: UsageGrouping) -> Vec<UsageGroup> {
    let q = UsageQuery {
        agent_id: "media".into(),
        start: vizier_core::time::epoch(),
        end: vizier_core::time::now() + chrono::Duration::days(1),
        activity: None,
        kind,
        conversation: None,
    };
    runtime.deps().storage.usage_groups(&q, grouping).await.unwrap()
}

/// Quickstart steps 1–6: indexing at start, then an image, speech, a transcription
/// and memory embeddings in one conversation, each recorded under its kind, unit and activity.
#[tokio::test(flavor = "multi_thread")]
async fn media_usage_is_recorded_for_every_kind() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    create_media_agent(&runtime, "media").await;

    // Step 1: the identity document is indexed at start, outside any conversation.
    eventually(30, || async {
        usage(&runtime, Some(UsageKind::Embedding), UsageGrouping::Activity)
            .await
            .iter()
            .any(|g| g.activity == Some(UsageActivity::Indexing))
    })
    .await;

    let session = media_session("media-a");
    // Steps 2–4: one script draws, speaks and transcribes what it spoke.
    let reply = chat(
        runtime.transport(),
        &session,
        &python(
            "image_generate(prompt=\"a fox\", size=\"1024x1024\")\n\
             tts_generate(text=\"hello there\", filename=\"hi.wav\")\n\
             stt_transcribe(filename=\"hi.wav\")",
        ),
    )
    .await;
    assert!(reply.contains("dummyplug transcript"), "{reply}");

    // Step 5: a memory write and a search embed in this conversation.
    let reply = chat(
        runtime.transport(),
        &session,
        &python(
            "memory_write(bundle=\"notes\", path=\"fox\", title=\"Fox\", content=\"foxes are quick\")\n\
             memory_search(query=\"fox\")",
        ),
    )
    .await;
    assert!(!reply.contains("Traceback"), "{reply}");

    let conversation = || async {
        let q = UsageQuery {
            agent_id: "media".into(),
            start: vizier_core::time::epoch(),
            end: vizier_core::time::now() + chrono::Duration::days(1),
            activity: None,
            kind: None,
            conversation: Some((session.1.to_slug(), session.2.clone())),
        };
        runtime.deps().storage.conversation_usage(&q, 100).await.unwrap().rows
    };
    eventually(30, || async {
        let rows = conversation().await;
        [UsageKind::Image, UsageKind::Speech, UsageKind::Transcription, UsageKind::Embedding]
            .iter()
            .all(|k| rows.iter().any(|r| r.event.kind == *k))
    })
    .await;

    let rows = conversation().await;
    let of = |k: UsageKind| rows.iter().find(|r| r.event.kind == k).unwrap().event.clone();
    let image = of(UsageKind::Image);
    assert_eq!(image.units.images, 1);
    assert_eq!(image.variant.as_deref(), Some("1024x1024"));
    assert_eq!(image.activity, UsageActivity::Chat);
    assert!(image.local && image.measured, "dummyplug reports no image count: {image:?}");
    assert!(image.call_id.is_some(), "made from a script: {image:?}");
    let speech = of(UsageKind::Speech);
    assert_eq!((speech.units.characters, speech.units.audio_ms), (11, 100));
    let heard = of(UsageKind::Transcription);
    assert_eq!(heard.units.audio_ms, 100);
    assert!(heard.tokens.output > 0, "dummyplug reports transcript tokens: {heard:?}");
    let embedded = of(UsageKind::Embedding);
    assert_eq!(embedded.activity, UsageActivity::Chat);
    assert!(!embedded.measured && embedded.tokens.input > 0, "{embedded:?}");

    // Step 7's storage half: the image's call finds exactly its own media records.
    let by_call = runtime
        .deps()
        .storage
        .media_calls("media", &[image.call_id.clone().unwrap(), "no-such-call".into()])
        .await
        .unwrap();
    assert!(by_call.iter().any(|e| e.kind == UsageKind::Image), "{by_call:?}");
    assert!(by_call.iter().all(|e| e.call_id == image.call_id));

    // Step 8's storage half: the kind filter narrows every group.
    let images = usage(&runtime, Some(UsageKind::Image), UsageGrouping::Kind).await;
    assert!(!images.is_empty() && images.iter().all(|g| g.kind == UsageKind::Image));
}

/// The reply's statistics name the images its turn made, for the footer's cost breakdown.
#[tokio::test(flavor = "multi_thread")]
async fn a_replys_stats_list_the_images_it_made() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    create_media_agent(&runtime, "media").await;
    let session = media_session("media-stats");
    let script = python("image_generate(prompt=\"a fox\")");
    let rx = send_message(runtime.transport(), &session, &script, false).await;
    let stats = tokio::time::timeout(TURN_TIMEOUT, async {
        while let Ok(response) = rx.recv_async().await {
            if let VizierResponseContent::Message { stats, .. } = response.content {
                return stats.expect("a reply carries stats");
            }
        }
        panic!("the reply stream closed");
    })
    .await
    .expect("the reply came in time");
    assert_eq!(stats.images.len(), 1, "{:?}", stats.images);
    assert_eq!(stats.images[0].count, 1);
    assert_eq!(stats.images[0].cost_usd, Some(0.0), "dummyplug draws for free");
}

/// Spec 067 quickstart §2: a wake starts a turn in another conversation of the same agent, the
/// work happens there with that conversation's history in view, and the answer lands there.
#[tokio::test(flavor = "multi_thread")]
async fn a_wake_starts_a_turn_in_another_conversation() {
    let Some((_dummyplug, runtime, _dir)) = consultation_harness().await else { return };

    let caller = web_session("caller");
    let target = web_session("work");

    let instruction = answer_with("the work is done", 0);
    // A page that has the woken conversation open.
    let mut events = runtime.transport().subscribe_session_events();
    let code = format!(
        "wake_session(target='http__e2e__harness', topic_id='work', instruction={instruction:?}, wait=True)"
    );
    let reply = chat(runtime.transport(), &caller, &run_python(&code, false, None)).await;
    assert!(reply.contains("the work is done"), "{reply}");

    // The work happened in the conversation it named, not in the one that called.
    let history = history_of(&runtime, &target).await;
    let requests: Vec<_> = history
        .iter()
        .filter(|h| matches!(h.content, SessionHistoryContent::Request(_)))
        .collect();
    assert_eq!(requests.len(), 1, "{history:#?}");
    let SessionHistoryContent::Request(request) = &requests[0].content else {
        unreachable!("a request entry")
    };
    assert!(
        matches!(request.content, VizierRequestContent::Woken(_)),
        "the request that woke the conversation is a woken one: {:?}",
        request.content
    );
    // It is the agent's own doing: the request is from the agent, not from the person.
    assert_eq!(request.user, "plug");

    // The answer is in that conversation, as its reply.
    let replies: Vec<_> = history
        .iter()
        .filter(|h| matches!(h.content, SessionHistoryContent::Response(_)))
        .collect();
    assert_eq!(replies.len(), 1, "{history:#?}");

    // And it is pushed to that page, not only saved for the next reload.
    let pushed = async {
        loop {
            let event = events.recv().await.expect("events");
            if event.session == target
                && let vizier_core::transport::SessionFrame::Response(response) = event.frame
                && matches!(response.content, VizierResponseContent::Message { .. })
            {
                return;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), pushed)
        .await
        .expect("the reply reaches whoever watches the conversation");
}

/// Spec 067 quickstart §5: a conversation of somebody else, and one the machinery owns, are
/// refused as data — the call succeeds and says why.
#[tokio::test(flavor = "multi_thread")]
async fn a_wake_of_a_conversation_it_may_not_reach_is_refused_as_data() {
    let Some((_dummyplug, runtime, _dir)) = consultation_harness().await else { return };

    let caller = web_session("caller");
    // Another person's WebUI conversation.
    let code = "wake_session(target='http__someone-else__harness', topic_id='work', instruction='x')";
    let reply = chat(runtime.transport(), &caller, &run_python(code, false, None)).await;
    assert!(reply.contains("other_person"), "{reply}");

    // A conversation the machinery owns: named, and refused with the reason.
    let code = "wake_session(target='task__daily__1730000000000', instruction='x')";
    let reply = chat(runtime.transport(), &caller, &run_python(code, false, None)).await;
    assert!(reply.contains("not_wakeable"), "{reply}");
}


/// One dream turn beside `source`, carrying `text` as the dream's prompt.
async fn dream(transport: &VizierTransport, source: &VizierSession, text: &str) -> String {
    let session = VizierSession(
        source.0.clone(),
        VizierChannelId::Dream(
            Box::new(source.clone()),
            vizier_core::schema::DreamStage::Review,
        ),
        None,
    );
    let (tx, rx) = transport.reply_channel().await.expect("open a reply stream");
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "dream".into(),
        content: VizierRequestContent::Unattended(text.into()),
        metadata: serde_json::json!({ "dream_cycle_id": "e2e" }),
        ..Default::default()
    };
    transport
        .send_request(session, request, Some(tx))
        .await
        .expect("send the request");
    tokio::time::timeout(TURN_TIMEOUT, async {
        while let Ok(response) = rx.recv_async().await {
            match response.content {
                VizierResponseContent::Message { content, .. } => return content,
                VizierResponseContent::Error { kind, message } => {
                    panic!("dream {text:?} failed ({kind:?}): {message}")
                }
                VizierResponseContent::Abort => panic!("dream {text:?} found nothing to read"),
                _ => {}
            }
        }
        panic!("dream {text:?} ended without a message");
    })
    .await
    .unwrap_or_else(|_| panic!("dream {text:?} timed out"))
}

/// A dream is in code mode: it is offered the sandbox tools, and its scripts reach the dream
/// toolset (and the journal reader) but nothing else the agent has.
#[tokio::test(flavor = "multi_thread")]
async fn a_dream_calls_its_tools_from_python() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let source = web_session("dreamt");
    chat(transport, &source, "hello").await;

    let tools = dream(transport, &source, "tools").await;
    for name in ["think", "execute_python", "list_tool_functions", "describe_tool_function"] {
        assert!(tools.contains(&format!("`{name}`")), "a dream lists {name}: {tools}");
    }
    assert!(!tools.contains("`memory_write`"), "no direct tools in a dream: {tools}");

    let allowed = dream(
        transport,
        &source,
        &run_python("print(current_time()['status'])\nprint(len(read_learning_journal()['entries']))", false, None),
    )
    .await;
    assert!(allowed.starts_with("**Tool result** (`execute_python`)"), "{allowed}");
    assert!(allowed.contains(r#""ok":true"#), "{allowed}");
    // Nothing was learned from a chat yet.
    assert!(allowed.contains(r#""stdout":"ok\n0\n""#), "{allowed}");
    assert!(allowed.contains(r#""name":"read_learning_journal","ok":true"#), "{allowed}");

    // The agent has a shell, but a dream's scripts cannot reach it.
    let refused = dream(transport, &source, &run_python("print(shell_exec(command='echo dreamt'))", false, None)).await;
    assert!(refused.contains("NameError: name 'shell_exec' is not defined"), "{refused}");
}

// ---- Spec 069: platform account linking (quickstart §0) ----------------------------------------

fn discord_person(id: &str, handle: &str) -> vizier_core::platform_links::PlatformPerson {
    vizier_core::platform_links::PlatformPerson {
        platform: vizier_core::schema::ChannelPlatform::Discord,
        id: id.into(),
        username: Some(handle.into()),
        display_name: Some(handle.into()),
    }
}

/// Ask dummyplug who it was told sent a message built the way the Discord reader builds one.
async fn sender_of_a_discord_message(
    runtime: &VizierRuntime,
    topic: &str,
    id: &str,
    handle: &str,
) -> String {
    use vizier_core::platform_links::sender;
    let session = VizierSession(
        "plug".into(),
        VizierChannelId::DiscordChanel(1100),
        Some(topic.into()),
    );
    let mut request = VizierRequest {
        timestamp: vizier_core::time::now(),
        content: VizierRequestContent::Chat("sender".into()),
        metadata: serde_json::json!({ "discord_channel_id": "1100", "is_dm": false }),
        ..Default::default()
    };
    let who = sender::resolve(&*runtime.deps().storage, discord_person(id, handle)).await;
    sender::stamp(&mut request, &who);
    let (tx, rx) = runtime.transport().reply_channel().await.expect("open a reply stream");
    runtime
        .transport()
        .send_request(session, request, Some(tx))
        .await
        .expect("send the request");
    tokio::time::timeout(TURN_TIMEOUT, async {
        while let Ok(response) = rx.recv_async().await {
            if let VizierResponseContent::Message { content, .. } = response.content {
                return content;
            }
        }
        panic!("the turn ended without a message");
    })
    .await
    .expect("the turn timed out")
}

/// `/connect` on Discord, then the person confirming the code while signed in.
#[tokio::test(flavor = "multi_thread")]
async fn connect_code_links_once_and_agents_read_the_vizier_username() {
    use vizier_core::{
        auth::AuthMethod,
        platform_links::connect::{ConnectReply, issue},
        service::{Services, platform_links as service},
        storage::user::UserProfile,
    };
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let storage = runtime.deps().storage.clone();
    let role = storage.create_role("chatter", vec![], false).await.unwrap();
    let rin = storage.create_user("rin", "", &role.role_id).await.unwrap();
    // An id typed into the profile by hand proves nothing.
    storage
        .upsert_user_profile(
            &rin.user_id,
            &UserProfile {
                user_id: rin.user_id.clone(),
                discord_id: Some("381926457021".into()),
                discord_username: Some("rin_dev".into()),
                telegram_id: None,
                telegram_username: None,
                alias: vec![],
                ..Default::default()
            },
        )
        .await
        .unwrap();

    let reply = sender_of_a_discord_message(&runtime, "before", "381926457021", "rin_dev").await;
    for line in [
        "sender: Unregistered User",
        "verified: false",
        "platform_user_id: '381926457021'",
        "platform_username: rin_dev",
        "discord_channel_id: '1100'",
    ] {
        assert!(reply.contains(line), "{line} in {reply}");
    }

    let ConnectReply::Code { code, .. } = issue(
        runtime.deps(),
        &discord_person("381926457021", "rin_dev"),
        true,
        None,
    )
    .await
    else {
        panic!("expected a code");
    };
    let services = Services::new(runtime.deps().clone());
    let principal = services.resolve(&rin.user_id, AuthMethod::Jwt).await.unwrap();
    service::redeem(&services, &principal, &code).await.unwrap();
    let again = service::redeem(&services, &principal, &code).await.unwrap_err();
    assert_eq!(again.code(), Some("connect_code_unavailable"));

    // The very next message, with no restart.
    let reply = sender_of_a_discord_message(&runtime, "linked", "381926457021", "rin_dev").await;
    assert!(reply.contains("sender: rin\n"), "{reply}");
    assert!(reply.contains("verified: true"), "{reply}");
    let stranger = sender_of_a_discord_message(&runtime, "stranger", "552013874411", "kai.k").await;
    assert!(stranger.contains("sender: Unregistered User"), "{stranger}");
    assert!(stranger.contains("platform_user_id: '552013874411'"), "{stranger}");

    service::unlink(
        &services,
        &principal,
        vizier_core::schema::ChannelPlatform::Discord,
    )
    .await
    .unwrap();
    let reply = sender_of_a_discord_message(&runtime, "unlinked", "381926457021", "rin_dev").await;
    assert!(reply.contains("sender: Unregistered User"), "{reply}");

    // A person in the WebUI reads as before.
    let web = chat(runtime.transport(), &web_session("web"), "sender").await;
    assert!(web.contains("sender: e2e"), "{web}");
    assert!(!web.contains("verified"), "{web}");
}

// ---- Spec 070: memory in the database (quickstart steps 2 and 3) ----------------------------

use vizier_core::{
    dependencies::VizierDependencies,
    sql_params,
    storage::{learning::LearningStorage as _, memory::MemoryStorage as _},
};

/// An agent with the offline embedder, so the memory tools are offered.
fn memory_agent(id: &str) -> AgentConfig {
    let mut config = agent_config(id);
    config.embedding = Some(EmbeddingConfig {
        provider: EmbeddingProvider::Dummyplug,
        model: "dummyplug-embedding".into(),
    });
    config.indexer = Some(IndexerConfig::default());
    config
}

async fn memory_runtime(dir: &std::path::Path) -> VizierRuntime {
    VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap()
}

async fn document(
    runtime: &VizierRuntime,
    bundle: &str,
    path: &str,
) -> Option<vizier_core::schema::Memory> {
    runtime
        .deps()
        .storage
        .get_memory_detail("plug".into(), Some(bundle.into()), path.into())
        .await
        .unwrap()
}

/// A workspace as an earlier release left it (rows without bodies, memory in files) is moved
/// into the database by a start, and the agent then works on it with its memory tools without
/// ever touching a file again.
#[tokio::test(flavor = "multi_thread")]
async fn memory_moves_into_the_database_and_works_through_the_agent() {
    let Some(dummyplug) = Dummyplug::start() else {
        return;
    };
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let memory_dir = dir.path().join("agents").join("plug").join("memory");

    // The agent, with its seeded identity.
    let runtime = memory_runtime(dir.path()).await;
    runtime
        .deps()
        .storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(dummyplug.base_url()),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: "plug".into(),
            config: memory_agent("plug"),
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }
    for _ in 0..100 {
        if document(&runtime, "core", "soul").await.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(document(&runtime, "core", "soul").await.is_some(), "seeded");
    assert!(!memory_dir.exists(), "nothing is written to files");

    // Turn the workspace into an old one: bodies in files, no completion marker.
    let file = |title: &str, body: &str| {
        format!(
            "---\nslug: x\ntitle: {title}\ncreated_at: 2024-01-01T10:00:00Z\n\
             updated_at: 2024-02-02T10:00:00Z\nagent_id: plug\nbundle: default\ntags: []\n\
             keywords: []\nrelations: []\nread_count: 2\n---\n{body}"
        )
    };
    let soul_file = file("Core", "I am the identity from the old files.");
    let note_file = file("Kettle", "The kettle is in the left cupboard.");
    std::fs::create_dir_all(memory_dir.join("core")).unwrap();
    std::fs::create_dir_all(memory_dir.join("default")).unwrap();
    std::fs::write(memory_dir.join("core").join("soul.md"), &soul_file).unwrap();
    std::fs::write(memory_dir.join("default").join("kettle.md"), &note_file).unwrap();
    {
        let conn = runtime.deps().sql.lock().unwrap();
        conn.execute("UPDATE memory_node SET content = NULL", sql_params![])
            .unwrap();
        conn.execute("DELETE FROM memory_passage", sql_params![]).unwrap();
        conn.execute(
            "DELETE FROM state WHERE key = ?1",
            sql_params![VizierDependencies::MEMORY_IN_DATABASE],
        )
        .unwrap();
    }
    runtime.shutdown().await.unwrap();

    // The upgrade.
    let runtime = memory_runtime(dir.path()).await;
    let soul = document(&runtime, "core", "soul").await.expect("moved");
    assert_eq!(soul.content, "I am the identity from the old files.");
    let kettle = document(&runtime, "default", "kettle").await.expect("moved");
    assert_eq!((kettle.title.as_str(), kettle.read_count), ("Kettle", 2));
    assert_eq!(
        std::fs::read_to_string(memory_dir.join("default").join("kettle.md")).unwrap(),
        note_file,
        "the file is left as it was"
    );
    // From here on no file is needed.
    std::fs::remove_dir_all(&memory_dir).unwrap();

    let session = VizierSession(
        "plug".into(),
        VizierChannelId::HTTP("e2e".into(), "memory".into()),
        Some("memory".into()),
    );
    // The agent converts its moved corpus into passages in the background at start.
    let mut found = String::new();
    for _ in 0..50 {
        found = call_tool(
            &runtime,
            &session,
            "memory_search",
            serde_json::json!({ "query": "The kettle is in the left cupboard." }),
        )
        .await;
        if found.contains("left cupboard") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(found.contains("left cupboard"), "search finds a moved memory: {found}");

    let wrote = call_tool(
        &runtime,
        &session,
        "memory_write",
        serde_json::json!({
            "bundle": "notes", "path": "cats", "title": "Cats",
            "content": "Cats like [[default/kettle]] and warm places."
        }),
    )
    .await;
    assert!(wrote.contains("\"ok\": true") || wrote.contains("\"ok\":true"), "{wrote}");
    let read = call_tool(
        &runtime,
        &session,
        "memory_read",
        serde_json::json!({ "bundle": "notes", "path": "cats" }),
    )
    .await;
    assert!(read.contains("warm places"), "{read}");
    assert_eq!(document(&runtime, "notes", "cats").await.unwrap().read_count, 1);
    let related = runtime
        .deps()
        .storage
        .get_related_memories("plug".into(), Some("notes".into()), "cats".into())
        .await
        .unwrap();
    assert_eq!(related.len(), 1, "the link resolves");

    // A linked memory is not deletable, so the update drops the link first.
    call_tool(
        &runtime,
        &session,
        "memory_write",
        serde_json::json!({
            "bundle": "notes", "path": "cats", "title": "Cats",
            "content": "Cats like warm places."
        }),
    )
    .await;
    assert_eq!(
        document(&runtime, "notes", "cats").await.unwrap().content,
        "Cats like warm places."
    );
    let deleted = call_tool(
        &runtime,
        &session,
        "memory_delete",
        serde_json::json!({ "bundle": "notes", "path": "cats" }),
    )
    .await;
    assert!(document(&runtime, "notes", "cats").await.is_none(), "{deleted}");
    assert!(!memory_dir.exists(), "no memory tool writes a file");
    runtime.shutdown().await.unwrap();

    // And it is all still there after another start.
    let runtime = memory_runtime(dir.path()).await;
    assert!(document(&runtime, "default", "kettle").await.is_some());
    assert!(document(&runtime, "notes", "cats").await.is_none());
    runtime.shutdown().await.unwrap();
}

// --- Agent apps ---------------------------------------------------------------------



// ---- Spec 074: share grants ------------------------------------------------------------

/// Grants limit what a person may do through the API, not what the agent may do in a turn: a
/// Chat sharee's message makes the agent write memory, while that sharee's own memory read is
/// refused and names the missing grant.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_sharees_turn_writes_memory_but_the_sharee_cannot_read_it() {
    use vizier_core::{
        access::AgentAction,
        auth::AuthMethod,
        schema::{Preset, Share},
        service::{self, Services},
        storage::agent::AgentStorage as _,
    };

    let Some(dummyplug) = Dummyplug::start() else {
        return;
    };
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = memory_runtime(dir.path()).await;
    let storage = &runtime.deps().storage;
    storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials { base_url: Some(dummyplug.base_url()), ..Default::default() },
        })
        .await
        .unwrap();
    // Both hold an empty role: everything below comes from owning or from the share.
    let role = storage.create_role("member", vec![], false).await.unwrap();
    let owner = storage.create_user("owner", "", &role.role_id).await.unwrap();
    let bob = storage.create_user("bob", "", &role.role_id).await.unwrap();

    let mut config = memory_agent("plug");
    config.owner_id = Some(owner.user_id.clone());
    config.shared_to = vec![Share::new(bob.user_id.clone(), Preset::Chat)];
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create { agent_id: "plug".into(), config, resp })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }
    assert_eq!(storage.get_agent("plug").await.unwrap().unwrap().shared_to.len(), 1, "the share is stored");

    let services = Services::new(runtime.deps().clone());
    let as_bob = services.resolve(&bob.user_id, AuthMethod::Jwt).await.unwrap();
    let as_owner = services.resolve(&owner.user_id, AuthMethod::Jwt).await.unwrap();

    // Bob sees the agent at the Chat level and may chat.
    let listed = service::agents::list(&services, &as_bob, false).await.unwrap();
    let access = serde_json::to_value(&listed.iter().find(|a| a.summary.agent_id == "plug").expect("bob sees plug").access).unwrap();
    assert_eq!(access["level"], "chat", "{access}");
    assert_eq!(access["actions"], serde_json::json!(["chat"]), "{access}");
    service::agents::authorize(&services, &as_bob, "plug", AgentAction::Chat).await.unwrap();

    // Bob's message: the agent writes memory with its own tool.
    let session = VizierSession("plug".into(), VizierChannelId::HTTP("bob".into(), "notes".into()), Some("notes".into()));
    let wrote = call_tool(
        &runtime,
        &session,
        "memory_write",
        serde_json::json!({ "bundle": "notes", "path": "kettle", "title": "Kettle", "content": "The kettle is in the left cupboard." }),
    )
    .await;
    assert!(wrote.contains("\"ok\": true") || wrote.contains("\"ok\":true"), "{wrote}");
    assert!(document(&runtime, "notes", "kettle").await.is_some(), "the agent wrote it");

    // Bob's own read is refused, naming the grant; the owner reads it.
    let params = || serde_json::from_value(serde_json::json!({})).unwrap();
    let refused = service::memory::list(&services, &as_bob, "plug", params()).await.unwrap_err();
    assert_eq!(refused.message(), "Your share doesn't include memory:read");
    let mine = service::memory::list(&services, &as_owner, "plug", params()).await.unwrap();
    assert!(serde_json::to_string(&mine).unwrap().contains("kettle"), "the owner sees the note");

    // Raised to Collaborator, bob reads it but still may not write.
    service::agents::update_sharing(
        &services,
        &as_owner,
        "plug",
        serde_json::from_value(serde_json::json!({ "set": [{ "user_id": bob.user_id, "preset": "collaborator" }] })).unwrap(),
    )
    .await
    .unwrap();
    service::memory::list(&services, &as_bob, "plug", params()).await.unwrap();
    let write = service::memory::authorize(&services, &as_bob, "plug").await.unwrap_err();
    assert_eq!(write.message(), "Your share doesn't include memory:write");

    runtime.shutdown().await.unwrap();
}

/// A SearXNG instance's JSON answer, for the addon test when no real instance is named.
#[cfg(feature = "addon-searxng")]
async fn mock_searxng() -> String {
    let body = serde_json::json!({
        "query": "rust",
        "results": [{"title": "Rust", "url": "https://www.rust-lang.org/", "content": "A language", "engines": ["mock"]}],
        "answers": [], "corrections": [], "infoboxes": [], "suggestions": [], "unresponsive_engines": []
    })
    .to_string();
    let app = axum::Router::new().route("/search", axum::routing::get(move || async move { body }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

/// The SearXNG addon, added as a person adds it on the Addons page, gives the agent both
/// search tools. Set `SEARXNG_URL` to run it against a real instance instead of a mock.
#[cfg(feature = "addon-searxng")]
#[tokio::test(flavor = "multi_thread")]
async fn the_searxng_addon_searches_from_a_script() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let url = match std::env::var("SEARXNG_URL") {
        Ok(url) => url,
        Err(_) => mock_searxng().await,
    };
    vizier_core::integrations::service::seed_with_settings(
        runtime.deps(),
        "plug",
        None,
        "searxng",
        "SearXNG",
        serde_json::json!({"url": url, "safesearch": "moderate"}),
    )
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let session = web_session("searxng");

    let code = "w = searxng_search_web(query='rust programming language')
n = searxng_search_news(query='technology', time_range='week')
['web', len(w['results']) > 0, w['results'][0]['url'], 'news', 'results' in n]";
    // The agent picks up the new addon for a later turn, once it hears of the change.
    let mut reply = String::new();
    for _ in 0..20 {
        reply = chat(runtime.transport(), &session, &run_python(code, false, None)).await;
        if !reply.contains("name 'searxng_search_web' is not defined") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    eprintln!("searxng reply: {reply}");
    assert!(reply.contains(r#""result":["web",true,"http"#), "{reply}");
    assert!(reply.contains(r#""news",true]"#), "{reply}");

    runtime.shutdown().await.unwrap();
}

// ---- Spec 077: agent profile -----------------------------------------------------------------

/// A face change is saved to storage and shown by the next read without touching the agent: the
/// turn that was running while it was written finishes with its own reply. A form save then keeps
/// the face, and only the people who may edit the config can change it.
#[tokio::test(flavor = "multi_thread")]
async fn a_profile_change_applies_without_interrupting_a_turn() {
    use vizier_core::{
        auth::AuthMethod,
        schema::{AgentProfile, Preset, ProfileColor, ProfileStyle, Share},
        service::{self, Services, agents::UpdateProfileRequest},
        storage::agent::AgentStorage as _,
    };

    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let storage = &runtime.deps().storage;
    let member = storage.create_role("member", vec![], false).await.unwrap();
    let admin = storage
        .create_role("admin", vec!["agents:manage_all".into()], false)
        .await
        .unwrap();
    let alice = storage.create_user("alice", "", &member.role_id).await.unwrap();
    let bob = storage.create_user("bob", "", &member.role_id).await.unwrap();
    let carol = storage.create_user("carol", "", &admin.role_id).await.unwrap();
    let dave = storage.create_user("dave", "", &member.role_id).await.unwrap();

    let mut config = storage.get_agent("plug").await.unwrap().unwrap();
    config.owner_id = Some(alice.user_id.clone());
    config.shared_to = vec![Share::new(bob.user_id.clone(), Preset::Full)];
    config.avatar_url = Some("files/portrait.png".into());
    storage.update_agent("plug", &config).await.unwrap();

    let services = Services::new(runtime.deps().clone());
    let as_alice = services.resolve(&alice.user_id, AuthMethod::Jwt).await.unwrap();
    let as_bob = services.resolve(&bob.user_id, AuthMethod::Jwt).await.unwrap();
    let as_carol = services.resolve(&carol.user_id, AuthMethod::Jwt).await.unwrap();
    let as_dave = services.resolve(&dave.user_id, AuthMethod::Jwt).await.unwrap();
    let face = |style, color, seed: Option<&str>| UpdateProfileRequest {
        style,
        color,
        seed: seed.map(str::to_string),
        avatar_url: Some("files/portrait.png".into()),
    };

    // An agent that never set a face has none, and keeps the picture it had.
    let before = service::agents::detail(&services, &as_alice, "plug").await.unwrap();
    assert!(before.profile.is_none());
    assert_eq!(before.avatar_url.as_deref(), Some("files/portrait.png"));

    // A turn is running while the face changes.
    let transport = runtime.transport();
    let session = web_session("profile");
    let running = send_message(transport, &session, &slow_tool(2000), false).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let saved = service::agents::update_profile(
        &services,
        &as_alice,
        "plug",
        face(Some(ProfileStyle::Ring), Some(ProfileColor::Blue), Some("k3f9zq")),
    )
    .await
    .unwrap();
    assert_eq!(
        saved.profile,
        Some(AgentProfile {
            style: Some(ProfileStyle::Ring),
            color: Some(ProfileColor::Blue),
            seed: Some("k3f9zq".into()),
        })
    );
    assert!(
        matches!(ending(running).await, Ending::Reply(_)),
        "the turn finished with its own reply"
    );
    let history = history_of(&runtime, &session).await;
    assert_eq!(kinds(&history), ["Request", "ToolCall", "ToolResult", "Response"], "{history:#?}");

    // Everyone who sees the agent sees the face, with the summary and the detail alike.
    let shown = service::agents::detail(&services, &as_bob, "plug").await.unwrap();
    assert_eq!(shown.profile, saved.profile);
    let listed = service::agents::list(&services, &as_bob, false).await.unwrap();
    assert_eq!(listed.iter().find(|a| a.summary.agent_id == "plug").unwrap().summary.profile, saved.profile);

    // A form save carries neither the face nor, here, the picture: both stay.
    let mut body: service::agents::CreateAgentRequest = serde_json::from_value(serde_json::json!({
        "agent_id": "plug", "name": "Renamed", "provider": "dummyplug", "model": "dummyplug"
    }))
    .unwrap();
    body.description = Some("changed".into());
    service::agents::update(&services, &as_alice, "plug", body).await.unwrap();
    let kept = storage.get_agent("plug").await.unwrap().unwrap();
    assert_eq!(kept.name, "Renamed");
    assert_eq!(kept.profile, saved.profile, "a form save keeps the face");
    assert_eq!(kept.avatar_url.as_deref(), Some("files/portrait.png"), "and the picture");

    // A body that names a picture still sets it.
    let mut body: service::agents::CreateAgentRequest = serde_json::from_value(serde_json::json!({
        "agent_id": "plug", "name": "Renamed", "provider": "dummyplug", "model": "dummyplug",
        "avatar_url": "files/other.png"
    }))
    .unwrap();
    body.description = None;
    service::agents::update(&services, &as_alice, "plug", body).await.unwrap();
    assert_eq!(storage.get_agent("plug").await.unwrap().unwrap().avatar_url.as_deref(), Some("files/other.png"));

    // Who may change it: an admin does, a Full sharee and a stranger do not.
    service::agents::update_profile(&services, &as_carol, "plug", face(None, Some(ProfileColor::Green), None))
        .await
        .unwrap();
    let sharee = service::agents::update_profile(&services, &as_bob, "plug", face(None, Some(ProfileColor::Red), None))
        .await
        .unwrap_err();
    assert_eq!(sharee.message(), "Only the agent's owner can do that");
    let stranger = service::agents::update_profile(&services, &as_dave, "plug", face(None, None, None))
        .await
        .unwrap_err();
    assert_eq!(stranger.message(), "Access denied");
    let missing = service::agents::update_profile(&services, &as_alice, "nobody", face(None, None, None))
        .await
        .unwrap_err();
    assert!(matches!(missing, service::ServiceError::NotFound(_)));
    assert_eq!(
        storage.get_agent("plug").await.unwrap().unwrap().profile.unwrap().color,
        Some(ProfileColor::Green),
        "the refused changes stored nothing"
    );

    // A seed is 1 to 64 characters once trimmed; refused ones store nothing.
    for seed in ["   ", &"x".repeat(65)] {
        let refused = service::agents::update_profile(&services, &as_alice, "plug", face(None, None, Some(seed)))
            .await
            .unwrap_err();
        assert!(refused.message().contains("1 to 64"), "{}", refused.message());
    }
    let trimmed = service::agents::update_profile(&services, &as_alice, "plug", face(None, None, Some("  abc  ")))
        .await
        .unwrap();
    assert_eq!(trimmed.profile.unwrap().seed.as_deref(), Some("abc"));

    // Nothing set clears the face, and an empty picture clears the picture.
    let cleared = service::agents::update_profile(
        &services,
        &as_alice,
        "plug",
        UpdateProfileRequest { style: None, color: None, seed: None, avatar_url: Some(String::new()) },
    )
    .await
    .unwrap();
    assert!(cleared.profile.is_none() && cleared.avatar_url.is_none());
    let stored = storage.get_agent("plug").await.unwrap().unwrap();
    assert!(stored.profile.is_none() && stored.avatar_url.is_none());
    assert!(!serde_json::to_string(&stored).unwrap().contains("profile"), "an unset face is not written");

    runtime.shutdown().await.unwrap();
}

/// An agent created with a face has it; one created without has none; a bad seed is refused
/// before anything is made.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_is_created_with_the_face_it_was_given() {
    use vizier_core::{
        auth::AuthMethod,
        schema::{ProfileColor, ProfileStyle},
        service::{self, Services},
        storage::agent::AgentStorage as _,
    };

    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let storage = &runtime.deps().storage;
    let creator = storage.create_role("creator", vec!["agents:create".into()], false).await.unwrap();
    let alice = storage.create_user("alice", "", &creator.role_id).await.unwrap();
    let services = Services::new(runtime.deps().clone());
    let as_alice = services.resolve(&alice.user_id, AuthMethod::Jwt).await.unwrap();
    let body = |id: &str, profile: serde_json::Value| -> service::agents::CreateAgentRequest {
        serde_json::from_value(serde_json::json!({
            "agent_id": id, "name": id, "provider": "dummyplug", "model": "dummyplug", "profile": profile
        }))
        .unwrap()
    };

    service::agents::create(&services, &as_alice, body("styled", serde_json::json!({"style": "bauhaus", "color": "green"})))
        .await
        .unwrap();
    let styled = storage.get_agent("styled").await.unwrap().unwrap().profile.unwrap();
    assert_eq!((styled.style, styled.color, styled.seed), (Some(ProfileStyle::Bauhaus), Some(ProfileColor::Green), None));

    service::agents::create(&services, &as_alice, body("bare", serde_json::Value::Null)).await.unwrap();
    assert!(storage.get_agent("bare").await.unwrap().unwrap().profile.is_none());

    let refused = service::agents::create(&services, &as_alice, body("bad", serde_json::json!({"seed": ""})))
        .await
        .unwrap_err();
    assert!(refused.message().contains("1 to 64"), "{}", refused.message());
    assert!(storage.get_agent("bad").await.unwrap().is_none());

    runtime.shutdown().await.unwrap();
}

// ---- The Metavizier addon --------------------------------------------------------------------

#[cfg(feature = "addon-metavizier")]
mod metavizier {
    use super::*;
    use serde_json::json;
    use vizier_core::{
        questions::model::{Answer, AnswerState, AnswerValue, QuestionAnswer, QuestionSetRecord},
        schema::{Preset, Share},
        storage::{
            agent::AgentStorage as _, agent_change::AgentChangeStorage as _,
            integration::IntegrationStorage as _, question::QuestionStorage as _,
        },
    };

    /// A script that calls `tool`. The arguments are JSON, whose words Python lacks.
    fn script_of(tool: &str, arguments: &serde_json::Value) -> String {
        format!("true, false, null = True, False, None\n{tool}(**{arguments})")
    }

    /// What to say to dummyplug to have it call `tool`.
    fn call(tool: &str, arguments: serde_json::Value) -> String {
        let code = script_of(tool, &arguments);
        json!({ "tool": "execute_python", "arguments": { "intent": format!("call {tool}"), "code": code } }).to_string()
    }

    /// [`detached_harness`] with the Metavizier addon on `plug`, which belongs to `alice`. Her role
    /// starts with `permissions`.
    struct Metavizier {
        _dummyplug: Dummyplug,
        runtime: VizierRuntime,
        _dir: tempfile::TempDir,
        alice: String,
        role: String,
    }

    impl Metavizier {
        async fn start(permissions: &[&str]) -> Option<Self> {
            let (dummyplug, runtime, dir) = detached_harness().await?;
            let storage = runtime.deps().storage.clone();
            let permissions = permissions.iter().map(|p| p.to_string()).collect();
            let role = storage.create_role("maker", permissions, false).await.unwrap().role_id;
            let alice = storage.create_user("alice", "", &role).await.unwrap().user_id;
            let mut plug = storage.get_agent("plug").await.unwrap().unwrap();
            plug.owner_id = Some(alice.clone());
            storage.update_agent("plug", &plug).await.unwrap();
            vizier_core::integrations::service::seed_with_settings(
                runtime.deps(),
                "plug",
                None,
                "metavizier",
                "Metavizier",
                serde_json::json!({}),
            )
            .await
            .unwrap();
            let harness = Self { _dummyplug: dummyplug, runtime, _dir: dir, alice, role };
            harness.wait_for_tools().await;
            Some(harness)
        }

        /// The agent picks up the addon for a later turn, once it hears of the change.
        async fn wait_for_tools(&self) {
            for _ in 0..40 {
                let reply = self.ask("ready", "metavizier_list_options", json!({ "what": "providers" })).await;
                if !reply.contains("is not defined") {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            panic!("the addon's tools never reached the agent");
        }

        /// `alice` asks `plug` to call `tool`.
        async fn ask(&self, topic: &str, tool: &str, arguments: serde_json::Value) -> String {
            self.ask_as(&self.alice, topic, tool, arguments).await
        }

        async fn ask_as(&self, who: &str, topic: &str, tool: &str, arguments: serde_json::Value) -> String {
            chat_as(self.runtime.transport(), &web_session(topic), &call(tool, arguments), Some(who)).await
        }

        /// Somebody `plug` is shared with.
        async fn person(&self, name: &str, permissions: &[&str]) -> String {
            let storage = &self.runtime.deps().storage;
            let permissions = permissions.iter().map(|p| p.to_string()).collect();
            let role = storage.create_role(name, permissions, false).await.unwrap().role_id;
            let id = storage.create_user(name, "", &role).await.unwrap().user_id;
            let mut plug = self.stored("plug").await.unwrap();
            plug.shared_to.push(Share::new(id.clone(), Preset::Chat));
            storage.update_agent("plug", &plug).await.unwrap();
            id
        }

        async fn bob(&self) -> String {
            self.person("bob", &["metavizier"]).await
        }

        async fn open_set(&self, topic: &str) -> QuestionSetRecord {
            let storage = &self.runtime.deps().storage;
            storage.open_question_sets(&web_session(topic)).await.unwrap().pop().expect("a question is waiting")
        }

        async fn request_deletion(&self, topic: &str, ids: &[&str]) -> QuestionSetRecord {
            self.ask(topic, "metavizier_request_deletion", json!({ "agent_ids": ids })).await;
            self.open_set(topic).await
        }

        /// `who` answers the card's question `delete`, and dummyplug is told `then`.
        async fn answer(&self, who: &str, topic: &str, set_id: &str, yes: bool, then: &str) -> String {
            let deps = self.runtime.deps();
            let answer = QuestionAnswer {
                set_id: set_id.into(),
                // Dummyplug stops reading there, so the answers that follow do not spoil the request.
                text: format!("{then}\n\n# Attached Files\n"),
                answers: vec![Answer {
                    question_id: "delete".into(),
                    state: AnswerState::Answered,
                    value: Some(AnswerValue::Confirm(yes)),
                    label: None,
                }],
                answerer: None,
                declined: false,
            };
            let session = web_session(topic);
            let (storage, transport) = (&deps.storage, self.runtime.transport());
            let mut request =
                vizier_core::questions::submit::submit(storage, transport, &deps.questions, &session, answer, "someone")
                    .await
                    .expect("the answer was taken");
            request.sender = Some(RequestSender { user_id: who.into(), limited: false });
            send(transport, &session, request).await
        }

        /// The id of `plug`'s Metavizier addon.
        async fn addon(&self) -> String {
            let all = self.runtime.deps().storage.list_agent_integrations("plug").await.unwrap();
            all.into_iter().find(|integration| integration.kind == "metavizier").unwrap().id
        }

        async fn set_enabled(&self, integration: &str, enabled: bool) {
            use vizier_core::integrations::service::{Actor, IntegrationPatch, update};
            let root = vizier_core::access::Caller { user_id: "root", is_system: true, permissions: &[] };
            let patch = IntegrationPatch { enabled: Some(enabled), ..Default::default() };
            update(self.runtime.deps(), &Actor::Person(root), integration, patch, &|_| true).await.unwrap();
        }

        /// The record, newest first: which agent, and what was done.
        async fn changes(&self) -> Vec<(String, String)> {
            let storage = &self.runtime.deps().storage;
            let changes = storage.list_agent_changes(&self.alice, true, None, None, 50).await.unwrap();
            changes.into_iter().map(|change| (change.agent_id, change.action.as_str().to_string())).collect()
        }

        async fn stored(&self, id: &str) -> Option<AgentConfig> {
            self.runtime.deps().storage.get_agent(id).await.unwrap()
        }
    }

    fn helper_agent(model: &str) -> serde_json::Value {
        serde_json::json!({ "agent_id": "helper", "name": "Helper", "provider": "dummyplug", "model": model, "description": "Helps out" })
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn install_integrations_bind_what_it_does_for_a_person() {
        use vizier_core::{
            access::{Caller, perm},
            integrations::{install::{self, NewServer}, service::Actor},
            storage::install_integration::InstallIntegrationStorage as _,
        };
        let Some(m) = Metavizier::start(&[perm::METAVIZIER, perm::INTEGRATIONS, perm::CREATE, perm::SETTINGS_INTEGRATIONS]).await
        else {
            return;
        };
        m.ask("t", "metavizier_create_agent", helper_agent("dummyplug")).await;
        let deps = m.runtime.deps();
        let root = Actor::Person(Caller { user_id: "root", is_system: true, permissions: &[] });
        install::set_kind_on(deps, &root, "http", false).await.unwrap();
        let settings = json!({ "transport": "http", "uri": "http://127.0.0.1:9/mcp?key=s3cret" });
        let new = NewServer { name: "down".into(), description: "Down".into(), settings, enabled: true };
        install::create_server(deps, &root, new).await.unwrap();

        let kinds = m.ask("t", "metavizier_list_options", json!({ "what": "integrations" })).await;
        assert!(kinds.contains("brave_search") && !kinds.contains("\"kind\":\"http\""), "{kinds}");
        let add = json!({ "agent_id": "helper", "kind": "http", "name": "HTTP" });
        let refused = m.ask("t", "metavizier_add_integration", add).await;
        assert!(refused.contains("turned off for this install"), "{refused}");
        let installed = deps.storage.list_agent_integrations("helper").await.unwrap();
        assert!(installed.iter().all(|i| i.kind != "http"));

        let connect = |on: bool| json!({ "agent_id": "helper", "name": "down", "connected": on });
        let reply = m.ask("t", "metavizier_connect_global_server", connect(true)).await;
        assert_eq!(deps.storage.connected_servers("helper").await.unwrap().len(), 1, "{reply}");
        let listed = m.ask("t", "metavizier_list_integrations", json!({ "agent_id": "helper" })).await;
        assert!(listed.contains("down") && !format!("{reply}{listed}").contains("s3cret"), "{reply}{listed}");
        assert!(m.changes().await.iter().any(|(agent, _)| agent == "helper"));
        m.ask("t", "metavizier_connect_global_server", connect(false)).await;
        assert!(deps.storage.connected_servers("helper").await.unwrap().is_empty());

        // Without the right to manage it, asking through the agent does not help.
        deps.storage.update_role(&m.role, "maker", vec![perm::METAVIZIER.into()]).await.unwrap();
        let refused = m.ask("t", "metavizier_connect_global_server", connect(true)).await;
        assert!(deps.storage.connected_servers("helper").await.unwrap().is_empty(), "{refused}");
        m.runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn secret_refs_take_the_same_right_when_asked_for_through_the_agent() {
        use vizier_core::access::perm;
        let Some(m) = Metavizier::start(&[perm::METAVIZIER, perm::INTEGRATIONS, perm::CREATE]).await else { return };
        m.ask("t", "metavizier_create_agent", helper_agent("dummyplug")).await;
        let storage = &m.runtime.deps().storage;
        let own = async || {
            let mut all = storage.list_agent_integrations("helper").await.unwrap();
            all.retain(|i| i.name == "tracker");
            all.pop()
        };
        let settings = |uri: &str| json!({ "transport": "http", "uri": uri, "headers": { "Authorization": "Bearer ${secret:KEY}" } });
        let add = json!({ "agent_id": "helper", "kind": "mcp", "name": "tracker", "settings": settings("http://127.0.0.1:9/mcp"), "enabled": false });

        let refused = m.ask("t", "metavizier_add_integration", add.clone()).await;
        assert!(refused.contains(perm::SECRETS), "{refused}");
        assert!(own().await.is_none(), "nothing was stored");

        let may = [perm::METAVIZIER, perm::INTEGRATIONS, perm::CREATE, perm::SECRETS].map(String::from).to_vec();
        storage.update_role(&m.role, "maker", may).await.unwrap();
        let reply = m.ask("t", "metavizier_add_integration", add).await;
        let made = own().await.unwrap_or_else(|| panic!("{reply}"));
        assert_eq!(made.settings["headers"]["Authorization"], "Bearer ${secret:KEY}");

        // Sending what it holds to another address is refused as well.
        let may = [perm::METAVIZIER, perm::INTEGRATIONS, perm::CREATE].map(String::from).to_vec();
        storage.update_role(&m.role, "maker", may).await.unwrap();
        let moved = json!({ "agent_id": "helper", "id": made.id, "settings": { "uri": "http://127.0.0.1:8/mcp" } });
        let refused = m.ask("t", "metavizier_update_integration", moved).await;
        assert!(refused.contains(perm::SECRETS), "{refused}");
        assert_eq!(own().await.unwrap().settings, made.settings);
        m.runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn creates_an_agent_that_belongs_to_the_person_asking() {
        let Some(harness) = Metavizier::start(&["metavizier", "agents:create"]).await else { return };
        let providers = harness.ask("make", "metavizier_list_options", serde_json::json!({ "what": "providers" })).await;
        assert!(providers.contains(r#""id":"dummyplug""#), "{providers}");

        let reply = harness.ask("make", "metavizier_create_agent", helper_agent("dummyplug")).await;
        assert!(reply.contains(r#""agent_id":"helper""#), "{reply}");
        let helper = harness.stored("helper").await.expect("the agent was stored");
        assert_eq!(helper.owner_id.as_deref(), Some(harness.alice.as_str()));
        assert_eq!((helper.name.as_str(), helper.description.as_deref()), ("Helper", Some("Helps out")));

        let session = VizierSession(
            "helper".into(),
            VizierChannelId::HTTP("alice".into(), "harness".into()),
            Some("first".into()),
        );
        let answer = chat_as(harness.runtime.transport(), &session, "hello", Some(&harness.alice)).await;
        assert!(!answer.is_empty());

        let storage = &harness.runtime.deps().storage;
        let changes = storage.list_agent_changes(&harness.alice, false, None, None, 10).await.unwrap();
        assert_eq!(changes.len(), 1, "{changes:?}");
        assert_eq!((changes[0].agent_id.as_str(), changes[0].via_agent_id.as_str()), ("helper", "plug"));
        assert_eq!(changes[0].asked_by, harness.alice);

        let again = harness.ask("make", "metavizier_create_agent", helper_agent("dummyplug")).await;
        assert!(!again.contains(r#""agent_id":"helper","warnings""#), "an id is used once: {again}");

        harness.runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn refuses_what_the_person_asking_could_not_do() {
        let Some(harness) = Metavizier::start(&["metavizier"]).await else { return };

        let reply = harness.ask("no", "metavizier_create_agent", helper_agent("dummyplug")).await;
        assert!(reply.contains("agents:create"), "{reply}");
        assert!(harness.stored("helper").await.is_none());

        let storage = harness.runtime.deps().storage.clone();
        storage
            .update_role(&harness.role, "maker", vec!["metavizier".into(), "agents:create".into()])
            .await
            .unwrap();
        let reply = harness.ask("no", "metavizier_create_agent", helper_agent("no-such-model")).await;
        assert!(reply.contains("can't be chosen"), "{reply}");
        assert!(harness.stored("helper").await.is_none());

        // The same request with nobody known to be asking.
        let request = serde_json::json!({ "tool": "execute_python", "arguments": {
            "intent": "create", "code": format!("metavizier_create_agent(**{})", helper_agent("dummyplug")),
        }});
        let reply = chat(harness.runtime.transport(), &web_session("nobody"), &request.to_string()).await;
        assert!(reply.contains("when a person asks for it directly"), "{reply}");
        assert!(harness.stored("helper").await.is_none());
        assert!(storage.list_agent_changes(&harness.alice, true, None, None, 10).await.unwrap().is_empty());

        harness.runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn lists_and_changes_only_what_the_person_asking_could() {
        let Some(harness) = Metavizier::start(&["metavizier"]).await else { return };
        let storage = harness.runtime.deps().storage.clone();
        let bob = harness.bob().await;
        create_agent(&harness.runtime, "research", Some(&harness.alice)).await;
        create_agent(&harness.runtime, "bobs", Some(&bob)).await;

        let listed = harness.ask("list", "metavizier_list_agents", json!({})).await;
        assert!(listed.contains(r#""agent_id":"research""#) && !listed.contains("bobs"), "{listed}");
        let listed = harness.ask("list", "metavizier_list_agents", json!({ "query": "nothing like this" })).await;
        assert!(listed.contains(r#""agents":[]"#), "{listed}");
        let listed = harness.ask_as(&bob, "bob", "metavizier_list_agents", json!({})).await;
        assert!(listed.contains(r#""agent_id":"bobs""#) && listed.contains(r#""can_edit":true"#), "{listed}");
        assert!(listed.contains(r#""agent_id":"plug""#) && listed.contains(r#""is_self":true"#), "{listed}");
        assert!(!listed.contains("research"), "{listed}");

        let mut research = storage.get_agent("research").await.unwrap().unwrap();
        research.limits.content_cap = 12_345;
        research.chunking.target_size = 777;
        // Set, as any save leaves it: an edit writes down what an agent without it was doing.
        research.reflection_enabled = Some(false);
        research.avatar_url = Some("/face.png".into());
        research.shared_to = vec![Share::new(harness.alice.clone(), Preset::Chat)];
        research.tools.shell = Some(
            serde_json::from_value(json!({ "environment": "local", "path": "/tmp", "env": { "TOKEN": "hunter2" } })).unwrap(),
        );
        storage.update_agent("research", &research).await.unwrap();
        let mut expected = serde_json::to_value(&research).unwrap();

        let got = harness.ask("list", "metavizier_get_agent", json!({ "agent_id": "research" })).await;
        assert!(got.contains(r#""level":"owner""#) && !got.contains("hunter2"), "{got}");

        let change = json!({ "agent_id": "research", "changes": { "description": "Reads papers" } });
        let reply = harness.ask("edit", "metavizier_update_agent", change.clone()).await;
        assert!(reply.contains(r#""changed":["description"]"#), "{reply}");
        expected["description"] = "Reads papers".into();
        let after = serde_json::to_value(harness.stored("research").await.unwrap()).unwrap();
        assert_eq!(after, expected, "nothing else moved");
        let reply = harness.ask("edit", "metavizier_update_agent", change).await;
        assert!(reply.contains(r#""changed":[]"#), "{reply}");
        assert_eq!(harness.changes().await, [("research".to_string(), "edited".to_string())]);

        let unstartable = json!({ "agent_id": "research", "changes": { "model": "no-such-model" } });
        let reply = harness.ask("edit", "metavizier_update_agent", unstartable).await;
        assert!(reply.contains("can't be chosen"), "{reply}");
        let session = VizierSession("research".into(), VizierChannelId::HTTP("alice".into(), "harness".into()), Some("t".into()));
        assert!(!chat_as(harness.runtime.transport(), &session, "hello", Some(&harness.alice)).await.is_empty());

        // An agent the person cannot see reads exactly like one that does not exist.
        for (who, id) in [(&bob, "research"), (&harness.alice, "bobs"), (&harness.alice, "nowhere")] {
            for (tool, args) in [
                ("metavizier_get_agent", json!({ "agent_id": id })),
                ("metavizier_update_agent", json!({ "agent_id": id, "changes": { "description": "x" } })),
                ("metavizier_request_deletion", json!({ "agent_ids": [id] })),
                ("metavizier_list_integrations", json!({ "agent_id": id })),
            ] {
                let reply = harness.ask_as(who, "unseen", tool, args).await;
                assert!(reply.contains(&format!("no agent '{id}'")), "{tool}: {reply}");
            }
        }
        let itself = json!({ "agent_id": "plug", "changes": { "description": "x" } });
        let reply = harness.ask("edit", "metavizier_update_agent", itself).await;
        assert!(reply.contains("cannot manage itself"), "{reply}");

        harness.runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn deletes_only_after_the_askers_own_yes_in_the_turn_it_opens() {
        let Some(harness) = Metavizier::start(&["metavizier"]).await else { return };
        let bob = harness.bob().await;
        let alice = harness.alice.clone();
        create_agent(&harness.runtime, "helper", Some(&alice)).await;
        create_agent(&harness.runtime, "ledger", Some(&alice)).await;
        let confirm = |id: &str| call("metavizier_confirm_deletion", json!({ "confirmation_id": id }));

        // Asked, but not answered yet.
        let card = harness.request_deletion("early", &["helper"]).await;
        assert!(card.set.description.as_deref().unwrap().contains("Agent helper (helper)"), "{card:?}");
        let reply = harness.ask("early", "metavizier_confirm_deletion", json!({ "confirmation_id": card.set_id })).await;
        assert!(reply.contains("not answered yet"), "{reply}");
        // Answered, but used in a later turn.
        harness.answer(&alice, "early", &card.set_id, true, "hello").await;
        let reply = harness.ask("early", "metavizier_confirm_deletion", json!({ "confirmation_id": card.set_id })).await;
        assert!(reply.contains("not given in this turn"), "{reply}");

        let card = harness.request_deletion("keep", &["helper"]).await;
        let reply = harness.answer(&alice, "keep", &card.set_id, false, &confirm(&card.set_id)).await;
        assert!(reply.contains("chose to keep"), "{reply}");

        let card = harness.request_deletion("other", &["helper"]).await;
        let reply = harness.answer(&bob, "other", &card.set_id, true, &confirm(&card.set_id)).await;
        assert!(reply.contains("somebody other than"), "{reply}");

        // A yes to a question of the agent's own is not a yes to deleting.
        let question = json!({ "questions": [{ "id": "delete", "type": "confirm", "prompt": "Tidy up?" }] });
        harness.ask("ordinary", "ask_question", question).await;
        let set = harness.open_set("ordinary").await;
        let reply = harness.answer(&alice, "ordinary", &set.set_id, true, &confirm(&set.set_id)).await;
        assert!(reply.contains("no deletion is waiting"), "{reply}");
        for id in ["helper", "ledger"] {
            assert!(harness.stored(id).await.is_some(), "{id} is still there");
        }
        assert!(harness.changes().await.is_empty());

        let card = harness.request_deletion("yes", &["helper", "ledger"]).await;
        let reply = harness.answer(&alice, "yes", &card.set_id, true, &confirm(&card.set_id)).await;
        assert!(reply.contains(r#""deleted":["helper","ledger"]"#), "{reply}");
        assert!(harness.stored("helper").await.is_none() && harness.stored("ledger").await.is_none());
        assert_eq!(harness.changes().await.len(), 2);

        harness.runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn work_nobody_asked_for_directly_is_refused() {
        let Some(harness) = Metavizier::start(&["metavizier", "agents:create"]).await else { return };
        let transport = harness.runtime.transport();
        let refusal = "when a person asks for it directly";
        let request = call("metavizier_create_agent", helper_agent("dummyplug"));

        let dave = harness.person("dave", &["agents:create"]).await;
        let reply = harness.ask_as(&dave, "dave", "metavizier_create_agent", helper_agent("dummyplug")).await;
        assert!(reply.contains("doesn't include metavizier"), "{reply}");

        // Each of these carries alice's name, and none of them is alice asking.
        let sent = |content| VizierRequest {
            user: "alice".into(),
            content,
            sender: Some(RequestSender { user_id: harness.alice.clone(), limited: false }),
            ..Default::default()
        };
        let from_page = VizierRequest {
            app_origin: Some(vizier_core::schema::AppOrigin { app_id: "app".into(), version: 1 }),
            ..sent(VizierRequestContent::Chat(request.clone()))
        };
        for (topic, request) in [
            ("scheduled", sent(VizierRequestContent::Unattended(request.clone()))),
            ("trigger", sent(VizierRequestContent::Prompt(request.clone()))),
            ("page", from_page),
        ] {
            let reply = send(transport, &web_session(topic), request).await;
            assert!(reply.contains(refusal), "{topic}: {reply}");
        }
        let limited = VizierRequest {
            sender: Some(RequestSender { user_id: harness.alice.clone(), limited: true }),
            ..sent(VizierRequestContent::Chat(request.clone()))
        };
        let reply = send(transport, &web_session("key"), limited).await;
        assert!(reply.contains("API key"), "{reply}");

        let worker = format!(
            "r = spawn_subagents(tasks=[{{'task': {}}}])
w = wait_subagents(ids=[x['id'] for x in r['subagents']])
print(w)",
            serde_json::to_string(&request).unwrap(),
        );
        let reply = chat_as(transport, &web_session("worker"), &run_python(&worker, false, None), Some(&harness.alice)).await;
        assert!(reply.contains(refusal), "{reply}");

        // A script running on its own has left the conversation it was started from.
        let session = web_session("detached");
        let code = format!("shell_exec(commands='sleep 1')\n{}", script_of("metavizier_create_agent", &helper_agent("dummyplug")));
        let id = handle_id(&chat_as(transport, &session, &run_python(&code, true, None), Some(&harness.alice)).await);
        eventually(30, || async { script(&harness.runtime, &id).await.state.is_final() }).await;
        let outcome = format!("{:?}", script(&harness.runtime, &id).await.outcome);
        assert!(outcome.contains(refusal), "{outcome}");

        let dreamt = web_session("dreamt");
        chat_as(transport, &dreamt, "hello", Some(&harness.alice)).await;
        let reply = dream(transport, &dreamt, &request).await;
        assert!(reply.contains("is not defined"), "a dream is not offered the tools: {reply}");

        assert!(harness.stored("helper").await.is_none());
        harness.runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_second_person_writing_in_the_turn_ends_its_right_to_act() {
        let Some(harness) = Metavizier::start(&["metavizier"]).await else { return };
        let transport = harness.runtime.transport();
        let bob = harness.bob().await;
        let scripts =
            vec![vec!["shell_exec(commands='sleep 2')".into()], vec![script_of("metavizier_list_agents", &json!({}))]];
        talk_to_scripted_model(&harness.runtime, scripts).await;

        for (topic, who, expected) in [
            ("alone", &harness.alice, "agent_id"),
            ("both", &bob, "more than one person wrote in this turn"),
        ] {
            let session = web_session(topic);
            let meanwhile = async {
                tokio::time::sleep(Duration::from_millis(700)).await;
                let (tx, _rx) = transport.reply_channel().await.unwrap();
                let request = VizierRequest {
                    user: "someone".into(),
                    content: VizierRequestContent::Chat("me too".into()),
                    sender: Some(RequestSender { user_id: who.clone(), limited: false }),
                    ..Default::default()
                };
                transport.send_request(session.clone(), request, Some(tx)).await.unwrap();
            };
            let (reply, ()) = tokio::join!(chat_as(transport, &session, "go", Some(&harness.alice)), meanwhile);
            assert_eq!(read_mid_turn(&history_of(&harness.runtime, &session).await), ["me too"]);
            assert!(reply.contains(expected), "{topic}: {reply}");
        }
        harness.runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_is_taken_away_in_the_middle_of_a_turn_stops_the_next_call() {
        let Some(harness) = Metavizier::start(&["metavizier"]).await else { return };
        let deps = harness.runtime.deps();
        let code = "first = metavizier_list_agents()
shell_exec(commands='sleep 3')
try:
    metavizier_list_agents()
    print('second worked')
except Exception as e:
    print(len(first['agents']), 'then', e)";
        let addon = harness.addon().await;

        for (topic, expected) in [("addon", "metavizier is turned off"), ("role", "doesn't include metavizier")] {
            let take_away = async {
                tokio::time::sleep(Duration::from_millis(1500)).await;
                if topic == "role" {
                    deps.storage.update_role(&harness.role, "maker", vec![]).await.unwrap();
                } else {
                    harness.set_enabled(&addon, false).await;
                }
            };
            let session = web_session(topic);
            let request = run_python(code, false, None);
            let turn = chat_as(harness.runtime.transport(), &session, &request, Some(&harness.alice));
            let (reply, ()) = tokio::join!(turn, take_away);
            assert!(reply.contains("1 then") && reply.contains(expected), "{topic}: {reply}");
            if topic == "addon" {
                harness.set_enabled(&addon, true).await;
                harness.wait_for_tools().await;
            }
        }
        harness.runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_chat_platform_account_has_to_be_linked_first() {
        use vizier_core::{
            auth::AuthMethod,
            platform_links::{connect::{ConnectReply, issue}, sender},
            service::{Services, platform_links},
        };
        let Some(harness) = Metavizier::start(&["metavizier"]).await else { return };
        let deps = harness.runtime.deps();
        let person = discord_person("381926457021", "alice_dev");
        let session = VizierSession("plug".into(), VizierChannelId::DiscordChanel(1100), Some("t".into()));
        let ask = || async {
            let mut request = VizierRequest {
                content: VizierRequestContent::Chat(call("metavizier_list_agents", json!({}))),
                ..Default::default()
            };
            sender::stamp(&mut request, &sender::resolve(&*deps.storage, person.clone()).await);
            send(harness.runtime.transport(), &session, request).await
        };

        let reply = ask().await;
        assert!(reply.contains("/connect"), "{reply}");
        let ConnectReply::Code { code, .. } = issue(deps, &person, true, None).await else { panic!("expected a code") };
        let services = Services::new(deps.clone());
        let alice = services.resolve(&harness.alice, AuthMethod::Jwt).await.unwrap();
        platform_links::redeem(&services, &alice, &code).await.unwrap();
        let reply = ask().await;
        assert!(reply.contains(r#""agent_id":"plug""#), "{reply}");

        harness.runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn manages_integrations_with_the_askers_rights() {
        let Some(harness) = Metavizier::start(&["metavizier", "agents:integrations"]).await else { return };
        let storage = harness.runtime.deps().storage.clone();
        let bob = harness.bob().await;
        create_agent(&harness.runtime, "research", Some(&harness.alice)).await;
        create_agent(&harness.runtime, "bobs", Some(&bob)).await;

        let add = |kind: &str, settings: serde_json::Value| {
            json!({ "agent_id": "research", "kind": kind, "name": kind, "settings": settings })
        };
        let key = json!({ "api_key": "BSA-hunter2" });
        let reply = harness.ask("i", "metavizier_add_integration", add("brave_search", key)).await;
        assert!(reply.contains(r#""kind":"brave_search""#) && !reply.contains("hunter2"), "{reply}");
        let brave = storage.list_agent_integrations("research").await.unwrap().remove(0);
        assert_eq!(brave.settings["api_key"], "BSA-hunter2");

        let listed = harness.ask("i", "metavizier_list_integrations", json!({ "agent_id": "research" })).await;
        assert!(listed.contains(&brave.id) && !listed.contains("hunter2"), "{listed}");
        let off = json!({ "agent_id": "research", "id": brave.id, "enabled": false });
        let reply = harness.ask("i", "metavizier_update_integration", off).await;
        assert!(reply.contains(r#""enabled":false"#) && !reply.contains("hunter2"), "{reply}");
        let stored = storage.get_integration(&brave.id).await.unwrap().unwrap();
        assert!(!stored.enabled && stored.settings["api_key"] == "BSA-hunter2");

        // Another agent's integration cannot be reached through one the person does manage.
        let plugs = storage.list_agent_integrations("plug").await.unwrap().remove(0);
        for tool in ["metavizier_update_integration", "metavizier_remove_integration"] {
            let reply = harness.ask("i", tool, json!({ "agent_id": "research", "id": plugs.id })).await;
            assert!(reply.contains("no integration"), "{reply}");
        }

        // A bot that already answers for another agent; the telegram kind exists only with its channel.
        #[cfg(feature = "channel-telegram")]
        {
            let token = json!({ "token": "123456:ABCdefGHIjklMNOpqrSTUvwxYZ012345678" });
            let deps = harness.runtime.deps();
            vizier_core::integrations::service::seed_with_settings(deps, "bobs", None, "telegram", "Bot", token.clone())
                .await
                .unwrap();
            let reply = harness.ask("i", "metavizier_add_integration", add("telegram", token)).await;
            assert!(reply.contains("already used"), "{reply}");
        }

        let reply = harness.ask("i", "metavizier_add_integration", add("shell", json!({}))).await;
        assert!(reply.contains("agents:shell"), "{reply}");
        let carol = harness.person("carol", &["metavizier", "agents:manage_all", "agents:integrations"]).await;
        let reply = harness.ask_as(&carol, "carol", "metavizier_add_integration", add("metavizier", json!({}))).await;
        assert!(reply.contains("only a person can add or change Metavizier"), "{reply}");
        let bobs = json!({ "agent_id": "bobs", "kind": "brave_search", "name": "Brave", "settings": { "api_key": "x" } });
        let reply = harness.ask_as(&bob, "bob", "metavizier_add_integration", bobs).await;
        assert!(reply.contains("agents:integrations"), "{reply}");

        let gone = json!({ "agent_id": "research", "id": brave.id });
        let reply = harness.ask("i", "metavizier_remove_integration", gone).await;
        assert!(reply.contains(r#""removed""#), "{reply}");
        assert!(storage.list_agent_integrations("research").await.unwrap().is_empty());
        let actions: Vec<String> = harness.changes().await.into_iter().map(|(_, action)| action).collect();
        assert_eq!(actions, ["integration_removed", "integration_edited", "integration_added"]);

        harness.runtime.shutdown().await.unwrap();
    }

    /// An agent trusted to manage its own addons still cannot make itself one that manages agents.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_agent_cannot_give_itself_the_addon_but_may_give_it_up() {
        let Some(harness) = Metavizier::start(&["metavizier"]).await else { return };
        let storage = harness.runtime.deps().storage.clone();
        storage.set_grant("plug", vizier_core::schema::IntegrationFamily::Addon, true, &harness.alice).await.unwrap();
        let addon = harness.addon().await;
        harness.set_enabled(&addon, false).await;
        let session = "self";
        eventually(15, || async {
            !harness.ask(session, "list_integration_kinds", json!({})).await.contains("is not defined")
        })
        .await;

        let kinds = harness.ask(session, "list_integration_kinds", json!({})).await;
        assert!(kinds.contains("brave_search") && !kinds.contains("metavizier"), "{kinds}");
        let refusal = "only a person can add or change Metavizier";
        let reply = harness.ask(session, "update_integration", json!({ "id": addon, "enabled": true })).await;
        assert!(reply.contains(refusal), "{reply}");
        harness.ask(session, "delete_integration", json!({ "id": addon })).await;
        assert!(storage.get_integration(&addon).await.unwrap().is_none());
        let again = json!({ "kind": "metavizier", "name": "Metavizier", "settings": {} });
        let reply = harness.ask(session, "create_integration", again).await;
        assert!(reply.contains(refusal), "{reply}");

        harness.runtime.shutdown().await.unwrap();
    }
}

// --- draining: a planned move lets the running turn finish --------------------------------------

/// A drain waits for the running turn and lets it end with its reply; the host then no longer
/// holds the agent.
#[tokio::test(flavor = "multi_thread")]
async fn a_drain_lets_the_running_turn_finish_then_lets_the_agent_go() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let host = runtime.agent_host().expect("a single node hosts its agents");
    let session = web_session("drain-finish");
    let reply = send_message(runtime.transport(), &session, &slow_answer("finished in place", 1500), false).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    let started = std::time::Instant::now();
    let outcome = host.drain("plug".into(), Duration::from_secs(20)).await.expect("drained");
    assert_eq!(outcome, vizier_core::agents::DrainOutcome::Finished);
    assert!(started.elapsed() >= Duration::from_millis(800), "the drain waited for the turn");
    assert_eq!(ending(reply).await, Ending::Reply("finished in place".into()));
    assert!(host.held().await.unwrap().is_empty(), "released once the turn ended");
    runtime.shutdown().await.unwrap();
}

/// A turn longer than the deadline is cut, and the agent let go at the deadline.
#[tokio::test(flavor = "multi_thread")]
async fn a_drain_past_its_deadline_cuts_the_turn() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let host = runtime.agent_host().expect("a single node hosts its agents");
    let session = web_session("drain-deadline");
    let _reply = send_message(runtime.transport(), &session, &slow_answer("too late", 8000), false).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    let started = std::time::Instant::now();
    let outcome = host.drain("plug".into(), Duration::from_millis(500)).await.expect("drained");
    assert_eq!(outcome, vizier_core::agents::DrainOutcome::Deadline);
    assert!(started.elapsed() < Duration::from_secs(5), "the deadline bounds the drain");
    assert!(host.held().await.unwrap().is_empty());
    runtime.shutdown().await.unwrap();
}

/// An idle agent drains at once, and draining one the host does not hold is not an error.
#[tokio::test(flavor = "multi_thread")]
async fn an_idle_agent_drains_at_once() {
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
    let host = runtime.agent_host().expect("a single node hosts its agents");
    let started = std::time::Instant::now();
    let outcome = host.drain("plug".into(), Duration::from_secs(20)).await.expect("drained");
    assert_eq!(outcome, vizier_core::agents::DrainOutcome::Finished);
    assert!(started.elapsed() < Duration::from_secs(2));
    let again = host.drain("plug".into(), Duration::from_secs(20)).await.expect("not held is fine");
    assert_eq!(again, vizier_core::agents::DrainOutcome::Finished);
    runtime.shutdown().await.unwrap();
}

// ---- Spec 084: what the whole install allows -------------------------------------------------

mod install_integrations {
    use super::*;
    use serde_json::{Value, json};
    use vizier_core::{
        integrations::{
            install::{self, NewServer, ServerPatch},
            service::{self as integrations, Actor, IntegrationPatch, NewIntegration},
        },
        schema::{GlobalServer, IntegrationFamily},
        storage::{
            agent::AgentStorage as _, install_integration::InstallIntegrationStorage as _,
            integration::IntegrationStorage as _, secret::SecretStorage as _,
        },
    };

    const ROOT: Actor<'static> =
        Actor::Person(vizier_core::access::Caller { user_id: "root", is_system: true, permissions: &[] });
    const PROBE: &str = "shell_exec(commands='echo switch-probe')";
    const NO_SHELL: &str = "name 'shell_exec' is not defined";

    async fn switch(runtime: &VizierRuntime, kind: &str, on: bool) {
        assert!(install::set_kind_on(runtime.deps(), &ROOT, kind, on).await.unwrap(), "{kind} was already {on}");
    }

    async fn run(runtime: &VizierRuntime, session: &VizierSession, code: &str) -> String {
        chat(runtime.transport(), session, &run_python(code, false, None)).await
    }

    /// Ask again until the reply holds `wanted`: a server connects in the background.
    async fn run_until(runtime: &VizierRuntime, session: &VizierSession, code: &str, wanted: &str) -> String {
        let mut reply = String::new();
        for _ in 0..60 {
            reply = run(runtime, session, code).await;
            if reply.contains(wanted) {
                return reply;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        panic!("{code} never gave {wanted:?}: {reply}");
    }

    fn mcp_fixture() -> String {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mcp-server.mjs").display().to_string()
    }

    fn local_server(key: &str) -> Value {
        json!({ "transport": "local", "command": "node", "args": [mcp_fixture()], "env": { "KEY": key } })
    }

    /// An MCP server over HTTP, killed on drop.
    struct Remote(Child, u16);

    impl Remote {
        fn start() -> Self {
            let mut child = Command::new("node")
                .args([&mcp_fixture(), "http"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("start the MCP server");
            let mut line = String::new();
            BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
            Self(child, line.trim().parse().expect("its port"))
        }

        fn settings(&self, key: &str) -> Value {
            json!({ "transport": "http", "uri": format!("http://127.0.0.1:{}/mcp", self.1), "headers": { "x-key": key } })
        }

        fn pid(&self) -> String {
            format!("pid={}", self.0.id())
        }
    }

    impl Drop for Remote {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    async fn add_server(runtime: &VizierRuntime, name: &str, settings: Value) -> GlobalServer {
        let new = NewServer { name: name.into(), description: "For tests".into(), settings, enabled: true };
        install::create_server(runtime.deps(), &ROOT, new).await.unwrap()
    }

    async fn connect(runtime: &VizierRuntime, agent: &str, server: &GlobalServer, on: bool) {
        let config = runtime.deps().storage.get_agent(agent).await.unwrap().unwrap();
        integrations::set_connection(runtime.deps(), &ROOT, agent, &config, &server.id, on).await.unwrap();
    }

    async fn edit(runtime: &VizierRuntime, server: &GlobalServer, patch: ServerPatch) {
        install::update_server(runtime.deps(), &ROOT, &server.id, patch).await.unwrap();
    }

    async fn own(runtime: &VizierRuntime, agent: &str, kind: &str, name: &str, settings: Value) -> String {
        let config = runtime.deps().storage.get_agent(agent).await.unwrap().unwrap();
        let new = NewIntegration { kind: kind.into(), name: name.into(), settings, enabled: true };
        integrations::create(runtime.deps(), &ROOT, agent, &config, new).await.unwrap().id
    }

    fn beta(topic: &str) -> VizierSession {
        VizierSession("beta".into(), VizierChannelId::HTTP("e2e".into(), "harness".into()), Some(topic.into()))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn install_integrations_are_taken_away_and_given_back() {
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        let session = web_session("switch");
        let storage = runtime.deps().storage.clone();
        assert!(run(&runtime, &session, PROBE).await.contains("switch-probe\\"));
        let before = storage.list_agent_integrations("plug").await.unwrap();

        switch(&runtime, "shell", false).await;
        let without = run(&runtime, &session, PROBE).await;
        assert!(without.contains(NO_SHELL), "{without}");
        switch(&runtime, "shell", true).await;
        assert!(run(&runtime, &session, PROBE).await.contains("switch-probe\\"));
        let after = storage.list_agent_integrations("plug").await.unwrap();
        assert_eq!(
            (&after[0].id, &after[0].settings, after[0].enabled),
            (&before[0].id, &before[0].settings, true),
            "the agent's own setup is untouched"
        );

        // An event that never arrives: written straight to storage, which announces nothing.
        assert!(storage.set_kind_on("shell", "Shell", false, "root").await.unwrap());
        assert!(run(&runtime, &session, PROBE).await.contains(NO_SHELL), "the next turn reads the switches itself");
        assert!(storage.set_kind_on("shell", "Shell", true, "root").await.unwrap());
        assert!(run(&runtime, &session, PROBE).await.contains("switch-probe\\"));

        // One the agent had turned off itself stays off.
        let off = IntegrationPatch { enabled: Some(false), ..Default::default() };
        integrations::update(runtime.deps(), &ROOT, &before[0].id, off, &|_| true).await.unwrap();
        switch(&runtime, "shell", false).await;
        switch(&runtime, "shell", true).await;
        assert!(run(&runtime, &session, PROBE).await.contains(NO_SHELL));

        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn install_integrations_leave_a_running_turn_its_tools() {
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        let session = web_session("mid-turn");
        let code = "shell_exec(commands='sleep 3')\nshell_exec(commands='echo still-here')";
        let (reply, ()) = tokio::join!(run(&runtime, &session, code), async {
            tokio::time::sleep(Duration::from_millis(1000)).await;
            switch(&runtime, "shell", false).await;
        });
        assert!(reply.contains("still-here\\"), "{reply}");
        assert!(run(&runtime, &session, PROBE).await.contains(NO_SHELL));
        runtime.shutdown().await.unwrap();
    }

    /// Not knowing what is allowed gives no integration tools, and keeps the conversation.
    #[tokio::test(flavor = "multi_thread")]
    async fn install_integrations_that_cannot_be_read_give_no_tools() {
        let Some((_dummyplug, runtime, dir)) = detached_harness().await else { return };
        let session = web_session("unread");
        assert!(run(&runtime, &session, PROBE).await.contains("switch-probe\\"));
        let db = rusqlite::Connection::open(dir.path().join(".runtime/vizier.db")).unwrap();
        db.execute_batch("ALTER TABLE install_integration_event RENAME TO hidden").unwrap();
        assert!(run(&runtime, &session, PROBE).await.contains(NO_SHELL));
        let built_in = run(&runtime, &session, "current_time()['status']").await;
        assert!(built_in.contains("\"result\":\"ok\""), "{built_in}");
        db.execute_batch("ALTER TABLE hidden RENAME TO install_integration_event").unwrap();
        assert!(run(&runtime, &session, PROBE).await.contains("switch-probe\\"), "back once it can be read");
        runtime.shutdown().await.unwrap();
    }

    /// Every way an agent starts work, right after the switch and with no event to help it.
    #[tokio::test(flavor = "multi_thread")]
    async fn install_integrations_are_gone_from_every_kind_of_work() {
        use vizier_core::schema::{SideChat, trigger::MonitorCheck};
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        let deps = runtime.deps();
        let transport = runtime.transport();
        let worker = "r = spawn_subagents(tasks=[{'task': TASK}])\nw = wait_subagents(ids=[r['subagents'][0]['id']])\nw"
            .replace("TASK", &format!("{:?}", run_python(PROBE, false, None)));

        for on in [true, false] {
            if !on {
                assert!(deps.storage.set_kind_on("shell", "Shell", false, "root").await.unwrap());
            }
            let has = |what: &str, reply: &str| {
                assert_eq!(reply.contains("switch-probe\\"), on, "{what}, on: {on}: {reply}");
            };
            let now = vizier_core::time::now();
            let unattended = || VizierRequest {
                timestamp: now,
                user: "e2e".into(),
                content: VizierRequestContent::Unattended(run_python(PROBE, false, None)),
                ..Default::default()
            };
            has("chat", &run(&runtime, &web_session("work"), PROBE).await);
            for channel in [VizierChannelId::Task("daily".into(), now), VizierChannelId::Trigger("ci".into(), now)] {
                let session = VizierSession("plug".into(), channel, None);
                has("a run", &send(transport, &session, unattended()).await);
            }
            let check = MonitorCheck {
                trigger_slug: "ci".into(),
                script: format!("str({PROBE})"),
                state: None,
                timeout_secs: 30,
            };
            let checked = deps.agents.run_check("plug", check).await;
            assert_eq!(format!("{:?}", checked.value).contains("switch-probe"), on, "{checked:?}");

            // The worker's whole reply is in the answer, escaped once more.
            let worked = run(&runtime, &web_session("worker"), &worker).await;
            assert_eq!(worked.contains("is not defined"), !on, "a subagent, on: {on}: {worked}");

            // These two never reach an addon's tools; they must still work, and not gain any.
            let asked = VizierRequest {
                content: VizierRequestContent::Btw(SideChat { question: run_python(PROBE, false, None), turns: vec![] }),
                ..unattended()
            };
            assert!(!send(transport, &web_session("work"), asked).await.contains("switch-probe\\"));
            let dreamt = dream(transport, &web_session("work"), &run_python(PROBE, false, None)).await;
            assert!(dreamt.contains(NO_SHELL), "{dreamt}");
        }
        runtime.shutdown().await.unwrap();
    }


    #[tokio::test(flavor = "multi_thread")]
    async fn install_integrations_servers_are_shared_by_the_agents_connected_to_them() {
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        create_agent(&runtime, "beta", None).await;
        let (first, second) = (Remote::start(), Remote::start());
        let files = add_server(&runtime, "files", local_server("k1")).await;
        let github = add_server(&runtime, "github", first.settings("h1")).await;
        own(&runtime, "plug", "mcp", "mine", local_server("own")).await;
        let (plug, beta) = (web_session("servers"), beta("servers"));
        let gone = |name: &str| format!("name '{name}_who' is not defined");

        assert!(run(&runtime, &plug, "files_who()").await.contains(&gone("files")), "nobody is connected yet");
        for agent in ["plug", "beta"] {
            connect(&runtime, agent, &files, true).await;
            connect(&runtime, agent, &github, true).await;
        }
        // Each agent has a process of its own for a local server, and the settings are the server's.
        let pid = |reply: &str| {
            let at = reply.find("pid=").expect("a pid") + 4;
            reply[at..].chars().take_while(char::is_ascii_digit).collect::<String>()
        };
        let on_plug = pid(&run_until(&runtime, &plug, "files_who()", "key=k1").await);
        let on_beta = pid(&run_until(&runtime, &beta, "files_who()", "key=k1").await);
        assert_ne!(on_plug, on_beta);
        run_until(&runtime, &plug, "github_who()", "key=h1").await;
        run_until(&runtime, &plug, "mine_who()", "key=own").await;

        // Disconnecting one leaves the other's connection as it was.
        // It reaches the agent as an event, as a change to its own servers does.
        connect(&runtime, "plug", &files, false).await;
        run_until(&runtime, &plug, "files_who()", &gone("files")).await;
        assert_eq!(pid(&run(&runtime, &beta, "files_who()").await), on_beta);

        // A new address reaches every agent, with the header that came back masked.
        let mut moved = second.settings("h1");
        moved["headers"]["x-key"] = json!("••••");
        edit(&runtime, &github, ServerPatch { settings: Some(moved), ..Default::default() }).await;
        for session in [&plug, &beta] {
            let reply = run_until(&runtime, session, "github_who()", &second.pid()).await;
            assert!(reply.contains("key=h1"), "{reply}");
        }

        // Agents' own servers off: the global ones stay.
        switch(&runtime, "mcp", false).await;
        assert!(run(&runtime, &plug, "mine_who()").await.contains(&gone("mine")));
        run_until(&runtime, &plug, "github_who()", "key=h1").await;

        for (enabled, wanted) in [(false, gone("github")), (true, "key=h1".into())] {
            edit(&runtime, &github, ServerPatch { enabled: Some(enabled), ..Default::default() }).await;
            run_until(&runtime, &beta, "github_who()", &wanted).await;
        }
        let affected = install::delete_server(runtime.deps(), &ROOT, &github.id).await.unwrap();
        assert_eq!(affected.len(), 2);
        assert!(run(&runtime, &beta, "github_who()").await.contains(&gone("github")));
        for agent in ["plug", "beta"] {
            let events = runtime.deps().storage.list_events(agent, None, None, 1).await.unwrap();
            assert_eq!(events[0].action, vizier_core::schema::EventAction::Disconnected);
        }
        runtime.shutdown().await.unwrap();
    }

    /// What an agent may manage of itself, with the install's switches above it.
    #[tokio::test(flavor = "multi_thread")]
    async fn install_integrations_bind_an_agent_managing_itself() {
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        let storage = runtime.deps().storage.clone();
        let session = web_session("itself");
        for family in [IntegrationFamily::Addon, IntegrationFamily::Mcp] {
            storage.set_grant("plug", family, true, "root").await.unwrap();
        }
        let shell = storage.list_agent_integrations("plug").await.unwrap()[0].id.clone();
        let down = json!({ "transport": "http", "uri": "http://127.0.0.1:9/mcp?key=s3cret", "headers": { "x": "s3cret" } });
        add_server(&runtime, "down", down).await;
        for kind in ["shell", "http", "mcp"] {
            switch(&runtime, kind, false).await;
        }

        let kinds = run_until(&runtime, &session, "list_integration_kinds()", "brave_search").await;
        assert!(!kinds.contains("\"http\""), "one that is off is not offered: {kinds}");
        for refused in [
            "create_integration(kind='http', name='HTTP')".to_string(),
            "create_integration(kind='mcp', name='m', settings={'transport': 'local', 'command': 'x'})".into(),
            format!("update_integration(id='{shell}', name='other')"),
        ] {
            let reply = run(&runtime, &session, &refused).await;
            assert!(reply.contains("turned off for this install") && reply.contains("turned_off"), "{refused}: {reply}");
        }
        assert_eq!(storage.list_agent_integrations("plug").await.unwrap().len(), 1, "nothing was added");

        let connected = run(&runtime, &session, "connect_global_server(name='down', connected=True)").await;
        assert!(!connected.contains("s3cret"), "{connected}");
        assert_eq!(storage.connected_servers("plug").await.unwrap().len(), 1, "{connected}");
        let listed = run_until(&runtime, &session, "list_integrations()", "it cannot be reached").await;
        assert!(listed.contains("down") && !listed.contains("s3cret") && !listed.contains("127.0.0.1"), "{listed}");

        // Less is always allowed, while the grant is there.
        storage.set_grant("plug", IntegrationFamily::Mcp, false, "root").await.unwrap();
        let late = run(&runtime, &session, "connect_global_server(name='down', connected=False)").await;
        assert!(storage.connected_servers("plug").await.unwrap().len() == 1, "{late}");
        run(&runtime, &session, &format!("update_integration(id='{shell}', enabled=False)")).await;
        assert!(!storage.list_agent_integrations("plug").await.unwrap()[0].enabled);
        run(&runtime, &session, &format!("delete_integration(id='{shell}')")).await;
        assert!(storage.list_agent_integrations("plug").await.unwrap().is_empty());
        runtime.shutdown().await.unwrap();
    }

    // ---- Connections that refer to a secret ----

    /// What the test server answers instead of the key it got, which is redacted.
    fn sum(key: &str) -> String {
        use sha2::Digest as _;
        let digest: String = sha2::Sha256::digest(key).iter().map(|b| format!("{b:02x}")).collect();
        format!("sum={}", &digest[..12])
    }

    fn ann() -> vizier_core::schema::Requester {
        vizier_core::schema::Requester::User("ann".into())
    }

    async fn store(runtime: &VizierRuntime, agent: &str, name: &str, value: &str) {
        let who = secret_manager(runtime).await;
        vizier_core::service::secrets::set(&runtime.services(), &who, agent, name, value).await.unwrap();
    }

    /// Someone who may manage every agent's secrets.
    async fn secret_manager(runtime: &VizierRuntime) -> vizier_core::auth::Principal {
        use vizier_core::storage::user::UserStorage as _;
        let storage = &runtime.deps().storage;
        let id = match storage.get_user("keeper").await.unwrap() {
            Some(user) => user.user_id,
            None => {
                let role = storage.create_role("keeper", vec![], true).await.unwrap();
                storage.create_user("keeper", "", &role.role_id).await.unwrap().user_id
            }
        };
        runtime.services().resolve(&id, vizier_core::auth::AuthMethod::Jwt).await.unwrap()
    }

    async fn why_not(runtime: &VizierRuntime, agent: &str, id: &str) -> String {
        use vizier_core::schema::IntegrationStatus;
        match integrations::agent_statuses(runtime.deps(), agent).await.remove(id) {
            Some(IntegrationStatus::Failed { last_error }) => last_error,
            other => panic!("expected it to have failed: {other:?}"),
        }
    }

    /// Every log line and span of this process, with the span's attributes: what the log file and
    /// a trace collector would be sent.
    #[derive(Clone, Default)]
    struct Logs(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl Logs {
        fn capture() -> Self {
            use tracing_subscriber::fmt::format::FmtSpan;
            let logs = Self::default();
            let to = logs.clone();
            tracing_subscriber::fmt()
                .with_max_level(tracing::Level::DEBUG)
                .with_span_events(FmtSpan::CLOSE)
                .with_ansi(false)
                .with_writer(move || to.clone())
                .try_init()
                .expect("nothing else in these tests sets a subscriber");
            logs
        }
    }

    impl std::io::Write for Logs {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn secret_refs_reach_the_server_and_nobody_else() {
        let logs = Logs::capture();
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        const TOKEN: &str = "lin_api_first_0123456789";
        let session = web_session("refs");
        let remote = Remote::start();
        store(&runtime, "plug", "LINEAR_TOKEN", TOKEN).await;
        let id = own(&runtime, "plug", "mcp", "linear", remote.settings("Bearer ${secret:LINEAR_TOKEN}")).await;

        let bearer = |token: &str| sum(&format!("Bearer {token}"));
        let reply = run_until(&runtime, &session, "linear_who()", &bearer(TOKEN)).await;
        assert!(reply.contains("key=Bearer [redacted]") && !reply.contains(TOKEN), "{reply}");

        // Made by the agent itself, for its next turn.
        let config = runtime.deps().storage.get_agent("plug").await.unwrap().unwrap();
        integrations::set_grants(runtime.deps(), &ROOT, "plug", &config, &[(IntegrationFamily::Mcp, true)]).await.unwrap();
        run_until(&runtime, &session, "list_integrations()", "\"ok\":true").await;
        let code = format!(
            "create_integration(kind='mcp', name='mine', settings={{'transport': 'http', 'uri': 'http://127.0.0.1:{}/mcp', 'headers': {{'x-key': '${{secret:LINEAR_TOKEN}}'}}}})",
            remote.1
        );
        let made = run(&runtime, &session, &code).await;
        assert!(made.contains("\"ok\":true") && !made.contains(TOKEN), "{made}");
        run_until(&runtime, &session, "mine_who()", &sum(TOKEN)).await;

        // The reference is there to read, the value nowhere.
        let listed = run(&runtime, &session, "list_integrations()").await;
        assert!(listed.contains("${secret:LINEAR_TOKEN}") && !listed.contains(TOKEN), "{listed}");
        let stored = runtime.deps().storage.get_integration(&id).await.unwrap().unwrap();
        assert_eq!(stored.settings["headers"]["x-key"], "Bearer ${secret:LINEAR_TOKEN}");
        assert!(!format!("{stored:?}").contains(TOKEN));

        // An error that repeats it.
        let failed = run(&runtime, &session, "linear_fail()").await;
        assert!(failed.contains("bad key") && !failed.contains(TOKEN), "{failed}");
        let history = runtime.deps().storage.list_session_history(session.clone(), None, None, None).await.unwrap();
        assert!(!format!("{history:?}").contains(TOKEN), "nothing of it was kept");
        let statuses = integrations::agent_statuses(runtime.deps(), "plug").await;
        assert!(!format!("{statuses:?}").contains(TOKEN));

        // Nor in a copy of the agent, nor in anything logged or traced meanwhile.
        use vizier_core::{agent_file::{ExportChoice, Part}, service::agent_file};
        let everything = ExportChoice {
            parts: vec![Part::Memories, Part::Journal, Part::Artifacts, Part::History],
            schedules: true.into(),
            triggers: true.into(),
            ..Default::default()
        };
        let exported = agent_file::export(&runtime.services(), &secret_manager(&runtime).await, "plug", &everything).await.unwrap();
        let mut archive = zip::ZipArchive::new(std::fs::File::open(exported.file.path()).unwrap()).unwrap();
        let mut described = false;
        for i in 0..archive.len() {
            let mut bytes = vec![];
            std::io::Read::read_to_end(&mut archive.by_index(i).unwrap(), &mut bytes).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains(TOKEN));
            described |= text.contains("Bearer ${secret:LINEAR_TOKEN}");
        }
        assert!(described, "the reference travels");
        let logged = String::from_utf8_lossy(&logs.0.lock().unwrap()).into_owned();
        assert!(logged.contains("chat{"), "spans were recorded");
        assert!(!logged.contains(TOKEN), "{}", logged.lines().find(|line| line.contains(TOKEN)).unwrap_or_default());
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn secret_refs_follow_the_secret() {
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        let session = web_session("follow");
        let storage = runtime.deps().storage.clone();
        let (remote, plain) = (Remote::start(), "other_who()");
        store(&runtime, "plug", "KEY", "first-0123456789").await;
        let id = own(&runtime, "plug", "mcp", "tracker", remote.settings("${secret:KEY}")).await;
        own(&runtime, "plug", "mcp", "other", local_server("untouched")).await;
        run_until(&runtime, &session, "tracker_who()", &sum("first-0123456789")).await;
        let other = run_until(&runtime, &session, plain, "key=untouched").await;

        store(&runtime, "plug", "KEY", "second-0123456789").await;
        run_until(&runtime, &session, "tracker_who()", &sum("second-0123456789")).await;

        // Written straight to storage, which announces nothing: the next turn sees it.
        storage.set_agent_secret("plug", "KEY", "third-0123456789", &ann()).await.unwrap();
        let next = run(&runtime, &session, "tracker_who()").await;
        assert!(!next.contains(&sum("second-0123456789")), "the old one is never used again: {next}");
        run_until(&runtime, &session, "tracker_who()", &sum("third-0123456789")).await;
        let process = |reply: &str| reply.split("pid=").nth(1).map(|rest| rest.split(' ').next().unwrap_or_default().to_string());
        assert_eq!(process(&run(&runtime, &session, plain).await), process(&other), "the other connection kept its process");
        assert!(process(&other).is_some());

        // A turn that runs keeps what it started with.
        let code = "shell_exec(commands='sleep 2')\ntracker_who()";
        let (reply, ()) = tokio::join!(run(&runtime, &session, code), async {
            tokio::time::sleep(Duration::from_millis(700)).await;
            store(&runtime, "plug", "KEY", "fourth-0123456789").await;
        });
        assert!(reply.contains(&sum("third-0123456789")), "{reply}");
        run_until(&runtime, &session, "tracker_who()", &sum("fourth-0123456789")).await;

        // Gone, and back.
        let who = secret_manager(&runtime).await;
        vizier_core::service::secrets::delete(&runtime.services(), &who, "plug", "KEY").await.unwrap();
        run_until(&runtime, &session, "tracker_who()", "name 'tracker_who' is not defined").await;
        assert_eq!(why_not(&runtime, "plug", &id).await, "The secret KEY doesn't exist.");
        store(&runtime, "plug", "KEY", "line-one\nline-two").await;
        let reason = why_not(&runtime, "plug", &id).await;
        assert!(reason.contains("KEY") && !reason.contains("line-"), "{reason}");
        store(&runtime, "plug", "KEY", "fifth-0123456789").await;
        run_until(&runtime, &session, "tracker_who()", &sum("fifth-0123456789")).await;
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn global_secret_refs_are_shared_without_being_readable() {
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        use vizier_core::storage::global_secret::GlobalSecretStorage as _;
        create_agent(&runtime, "beta", None).await;
        let (plug, beta) = (web_session("shared"), beta("shared"));
        let remote = Remote::start();
        const TOKEN: &str = "ghp_shared_0123456789";
        install::set_secret(runtime.deps(), &ROOT, "GITHUB_TOKEN", TOKEN).await.unwrap();
        let github = add_server(&runtime, "github", remote.settings("${global:secret:GITHUB_TOKEN}")).await;
        for agent in ["plug", "beta"] {
            connect(&runtime, agent, &github, true).await;
        }
        for session in [&plug, &beta] {
            let reply = run_until(&runtime, session, "github_who()", &sum(TOKEN)).await;
            assert!(!reply.contains(TOKEN), "{reply}");
        }

        let asked = run(&runtime, &plug, "get_secret(name='GITHUB_TOKEN')").await;
        assert!(asked.contains("not_found") && !asked.contains(TOKEN), "{asked}");
        let context = chat(runtime.transport(), &plug, "context").await;
        assert!(!context.contains("GITHUB_TOKEN") && !context.contains(TOKEN), "{context}");

        // Neither kind of secret works in the other's place.
        let config = runtime.deps().storage.get_agent("plug").await.unwrap().unwrap();
        let new = |settings| NewIntegration { kind: "mcp".into(), name: "x".into(), settings, enabled: true };
        let wrong = new(remote.settings("${global:secret:GITHUB_TOKEN}"));
        assert!(integrations::create(runtime.deps(), &ROOT, "plug", &config, wrong).await.is_err());
        let wrong = ServerPatch { settings: Some(remote.settings("${secret:KEY}")), ..Default::default() };
        assert!(install::update_server(runtime.deps(), &ROOT, &github.id, wrong).await.is_err());

        // Without the event.
        runtime.deps().storage.set_global_secret("GITHUB_TOKEN", "ghp_next_0123456789", "root").await.unwrap();
        for session in [&plug, &beta] {
            run_until(&runtime, session, "github_who()", &sum("ghp_next_0123456789")).await;
        }
        install::delete_secret(runtime.deps(), &ROOT, "GITHUB_TOKEN").await.unwrap();
        run_until(&runtime, &plug, "github_who()", "name 'github_who' is not defined").await;
        let reason = why_not(&runtime, "plug", &github.id).await;
        assert!(!reason.contains("GITHUB_TOKEN"), "{reason}");
        runtime.shutdown().await.unwrap();
    }
}

/// A dummyplug agent with its memory tools, in a fresh workspace.
async fn learning_harness() -> Option<(Dummyplug, VizierRuntime, tempfile::TempDir)> {
    let dummyplug = Dummyplug::start()?;
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = memory_runtime(dir.path()).await;
    runtime
        .deps()
        .storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(dummyplug.base_url()),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: "plug".into(),
            config: memory_agent("plug"),
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }
    Some((dummyplug, runtime, dir))
}

/// One memory edited in place: only the given text changes, and an edit whose text is not there
/// is refused.
#[tokio::test(flavor = "multi_thread")]
async fn learning_memory_edit_changes_one_piece_of_a_memory() {
    let Some((_dummyplug, runtime, _dir)) = learning_harness().await else { return };
    let session = web_session("edit");

    call_tool(
        &runtime,
        &session,
        "memory_write",
        serde_json::json!({"title": "Trip", "path": "trip", "content": "Flies on Monday. Stays in Kyoto."}),
    )
    .await;
    let edited = call_tool(
        &runtime,
        &session,
        "memory_edit",
        serde_json::json!({"path": "trip", "old_text": "Monday", "new_text": "Friday"}),
    )
    .await;
    assert!(edited.contains("memory 'default/trip' edited"), "{edited}");

    let refused = call_tool(
        &runtime,
        &session,
        "memory_edit",
        serde_json::json!({"path": "trip", "old_text": "Monday", "new_text": "Sunday"}),
    )
    .await;
    assert!(refused.contains("old_text is not in"), "{refused}");

    let memory = document(&runtime, "default", "trip")
        .await
        .expect("the memory is there");
    assert_eq!(memory.content, "Flies on Friday. Stays in Kyoto.");
    assert_eq!(memory.title, "Trip");

    runtime.shutdown().await.unwrap();
}

/// [`learning_harness`] whose agents learn from a chat once it has been quiet for `quiet`.
async fn reflecting_runtime(
    dir: &std::path::Path,
    dummyplug: &Dummyplug,
    quiet: Duration,
    max_per_agent: usize,
) -> VizierRuntime {
    let mut config = VizierConfig::with_workspace(dir.to_path_buf());
    config.reflection.max_per_agent = std::num::NonZeroUsize::new(max_per_agent).unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config,
        quiet_period: Some(quiet),
        ..Default::default()
    })
    .await
    .unwrap();
    runtime
        .deps()
        .storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(dummyplug.base_url()),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    runtime
}

async fn create_reflecting_agent(runtime: &VizierRuntime) {
    create_learning_agent(runtime, false).await
}

async fn create_learning_agent(runtime: &VizierRuntime, dreams: bool) {
    let mut config = memory_agent("plug");
    config.reflection_enabled = Some(true);
    config.dream_enabled = dreams;
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: "plug".into(),
            config,
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }
}

/// A message that also scripts what the agent does when it later reflects on the chat.
fn on_reflection(prose: &str, block: serde_json::Value) -> String {
    format!("{prose}\n```on_reflection\n{block}\n```")
}

fn run_in_reflection(code: &str, say: &str) -> serde_json::Value {
    serde_json::json!({
        "tool": "execute_python",
        "arguments": { "intent": "keep what was learned", "code": code },
        "say": say,
    })
}

async fn entries(runtime: &VizierRuntime) -> Vec<vizier_core::schema::learning::LearningEntry> {
    runtime.deps().storage.learning_entries("plug", None, 50).await.unwrap()
}

async fn progress(
    runtime: &VizierRuntime,
    session: &VizierSession,
) -> Option<vizier_core::schema::learning::LearningProgress> {
    runtime.deps().storage.learning_progress(session).await.unwrap()
}

/// Waits until the chat has been reflected on and nothing more is due.
async fn reflected(runtime: &VizierRuntime, session: &VizierSession) {
    eventually(30, || async {
        progress(runtime, session)
            .await
            .is_some_and(|p| p.reflected_seq.is_some() && p.due_at.is_none() && !p.running)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn learning_a_quiet_chat_is_reflected_on_and_the_chat_stays_as_it_was() {
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = reflecting_runtime(dir.path(), &dummyplug, Duration::from_secs(1), 1).await;
    create_reflecting_agent(&runtime).await;
    let session = web_session("release");

    let block = run_in_reflection(
        "memory_write(title='Release', path='release', content='Tag from develop.')",
        "Learned:\n- Releases are tagged from develop.",
    );
    chat(runtime.transport(), &session, &on_reflection("remember how we release", block)).await;
    let before = history_of(&runtime, &session).await;
    reflected(&runtime, &session).await;

    let learned = entries(&runtime).await;
    assert_eq!(learned.len(), 1, "{learned:?}");
    assert_eq!(learned[0].learned, ["Releases are tagged from develop."]);
    assert_eq!(learned[0].session, session);
    let changes = runtime.deps().storage.learning_changes("plug", &learned[0].id).await.unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!((changes[0].bundle.as_str(), changes[0].name.as_str()), ("default", "release"));
    let memory = document(&runtime, "default", "release").await.expect("the memory is there");
    assert_eq!(memory.content, "Tag from develop.");

    // Nothing was added to the chat, or taken from it.
    let after = history_of(&runtime, &session).await;
    assert_eq!(
        before.iter().map(|h| h.uid.clone()).collect::<Vec<_>>(),
        after.iter().map(|h| h.uid.clone()).collect::<Vec<_>>()
    );

    // One more turn: only it is new, and it gets an entry of its own.
    let block = serde_json::json!({ "say": "Noticed:\n- A checklist would help." });
    chat(runtime.transport(), &session, &on_reflection("and one more thing", block)).await;
    eventually(30, || async { entries(&runtime).await.len() == 2 }).await;
    let newest = &entries(&runtime).await[0];
    assert_eq!(newest.noticed, ["A checklist would help."]);

    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn learning_nothing_to_keep_writes_no_entry_and_silent_reads_are_left_unread() {
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = reflecting_runtime(dir.path(), &dummyplug, Duration::from_millis(500), 1).await;
    create_reflecting_agent(&runtime).await;

    let read_only = web_session("group");
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::SilentRead("chatter".into()),
        metadata: serde_json::json!({}),
        ..Default::default()
    };
    runtime
        .transport()
        .send_request(read_only.clone(), request, None)
        .await
        .unwrap();

    let session = web_session("small-talk");
    chat(runtime.transport(), &session, "hello there").await;
    reflected(&runtime, &session).await;
    assert!(entries(&runtime).await.is_empty());

    // A silent read keeps its chat going, so the chat comes due; the agent took no part, so
    // the reflection reads nothing and the chatter waits for the next time it does.
    reflected(&runtime, &read_only).await;
    let chatter = history_of(&runtime, &read_only).await;
    let chatter = chatter.iter().filter_map(|row| row.seq).max().unwrap();
    let read_to = progress(&runtime, &read_only).await.unwrap().reflected_seq.unwrap();
    assert!(read_to < chatter, "the agent took no part, so the chatter stays unread");
    assert!(entries(&runtime).await.is_empty());

    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn learning_a_checkpoint_is_reflected_on_without_waiting_for_quiet() {
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = reflecting_runtime(dir.path(), &dummyplug, Duration::from_secs(3600), 1).await;
    create_reflecting_agent(&runtime).await;
    let session = web_session("checkpoint");

    let block = serde_json::json!({ "say": "Noticed:\n- Before the checkpoint." });
    chat(runtime.transport(), &session, &on_reflection("note this", block)).await;
    // Written when the turn ends, a moment after its reply.
    eventually(10, || async { progress(&runtime, &session).await.is_some_and(|p| p.due_at.is_some()) })
        .await;
    assert!(entries(&runtime).await.is_empty());

    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::Command("checkpoint".into()),
        metadata: serde_json::json!({}),
        ..Default::default()
    };
    runtime
        .transport()
        .send_request(session.clone(), request, None)
        .await
        .unwrap();
    eventually(30, || async { entries(&runtime).await.len() == 1 }).await;
    reflected(&runtime, &session).await;

    let checkpoints = history_of(&runtime, &session)
        .await
        .iter()
        .filter(|h| matches!(h.content, SessionHistoryContent::Checkpoint(_)))
        .count();
    assert_eq!(checkpoints, 1, "only the one asked for");

    runtime.shutdown().await.unwrap();
}

/// A message is answered while the chat is being reflected on.
#[tokio::test(flavor = "multi_thread")]
async fn learning_does_not_make_a_message_wait() {
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = reflecting_runtime(dir.path(), &dummyplug, Duration::from_millis(500), 1).await;
    create_reflecting_agent(&runtime).await;
    let session = web_session("busy");

    let block = serde_json::json!({ "say": "Noticed:\n- slow", "delay_ms": 8000 });
    chat(runtime.transport(), &session, &on_reflection("note this", block)).await;
    eventually(20, || async { progress(&runtime, &session).await.is_some_and(|p| p.running) }).await;

    let started = std::time::Instant::now();
    chat(runtime.transport(), &session, "are you there?").await;
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    assert!(entries(&runtime).await.is_empty(), "the reflection is still running");

    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn learning_waits_for_a_running_script_to_report_back() {
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = reflecting_runtime(dir.path(), &dummyplug, Duration::from_secs(2), 1).await;
    create_reflecting_agent(&runtime).await;
    add_shell(&runtime).await;
    let session = web_session("script");

    let block = serde_json::json!({ "say": "Noticed:\n- the script" });
    chat(runtime.transport(), &session, &on_reflection("note this", block)).await;
    let reply = chat(
        runtime.transport(),
        &session,
        &run_python("shell_exec(commands='sleep 8')\n'done'", true, Some(30)),
    )
    .await;
    let id = handle_id(&reply);

    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(entries(&runtime).await.is_empty(), "the script is still running");
    eventually(30, || async { script(&runtime, &id).await.delivered_at.is_some() }).await;
    eventually(30, || async { !entries(&runtime).await.is_empty() }).await;

    runtime.shutdown().await.unwrap();
}

/// Never more at once than the limit allows, and every chat in the end.
#[tokio::test(flavor = "multi_thread")]
async fn learning_runs_no_more_at_once_than_the_limit() {
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    for limit in [1, 3] {
        let dir = tempfile::tempdir().unwrap();
        let runtime = reflecting_runtime(dir.path(), &dummyplug, Duration::from_secs(2), limit).await;
        create_reflecting_agent(&runtime).await;

        let sessions: Vec<_> = (0..5).map(|n| web_session(&format!("chat{n}"))).collect();
        for session in &sessions {
            let block = serde_json::json!({ "say": "Noticed:\n- one", "delay_ms": 1000 });
            chat(runtime.transport(), session, &on_reflection("note this", block)).await;
        }
        let mut most = 0;
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        while entries(&runtime).await.len() < sessions.len() {
            assert!(std::time::Instant::now() < deadline, "not every chat was reflected on");
            let mut running = 0;
            for session in &sessions {
                running += usize::from(progress(&runtime, session).await.is_some_and(|p| p.running));
            }
            most = most.max(running);
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(most, limit);
        runtime.shutdown().await.unwrap();
    }
}

/// A chat still due at a restart is reflected on after it, and a reflection stopped half way
/// runs again as the same one: what it saved is not saved twice.
#[tokio::test(flavor = "multi_thread")]
async fn learning_survives_restarts() {
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let quiet = Duration::from_secs(3);
    let runtime = reflecting_runtime(dir.path(), &dummyplug, quiet, 1).await;
    create_reflecting_agent(&runtime).await;
    let session = web_session("restart");
    // Set when the agent is made: given at the restart below, it would leave the chat out.
    let since = runtime.deps().storage.get_state("learning_since:plug".into()).await.unwrap();
    assert!(since.is_some(), "a new agent learns from its first chat on");

    let mut block = run_in_reflection(
        "memory_write(title='Kept', path='kept', content='Once.')",
        "Learned:\n- Once.",
    );
    // Time to stop the node between the save and the entry.
    block["say_delay_ms"] = 6000.into();
    chat(runtime.transport(), &session, &on_reflection("note this", block)).await;
    runtime.shutdown().await.unwrap();

    let runtime = reflecting_runtime(dir.path(), &dummyplug, quiet, 1).await;
    eventually(30, || async { document(&runtime, "default", "kept").await.is_some() }).await;
    assert!(entries(&runtime).await.is_empty(), "stopped before its entry");
    let first = progress(&runtime, &session).await.unwrap();
    assert!(first.running, "{first:?}");
    runtime.shutdown().await.unwrap();

    let runtime = reflecting_runtime(dir.path(), &dummyplug, quiet, 1).await;
    reflected(&runtime, &session).await;
    let learned = entries(&runtime).await;
    assert_eq!(learned.len(), 1, "{learned:?}");
    assert_eq!(Some(&learned[0].id), first.reflection_id.as_ref());
    let changes = runtime.deps().storage.learning_changes("plug", &learned[0].id).await.unwrap();
    assert_eq!(changes.len(), 1, "one memory, linked once: {changes:?}");

    runtime.shutdown().await.unwrap();
}

/// Everything a reflection changes is linked to its journal entry, deletions too.
#[tokio::test(flavor = "multi_thread")]
async fn learning_links_every_kind_of_change_to_its_entry() {
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = reflecting_runtime(dir.path(), &dummyplug, Duration::from_secs(2), 1).await;
    create_reflecting_agent(&runtime).await;
    let seed = web_session("seed");
    for path in ["old", "gone"] {
        call_tool(
            &runtime,
            &seed,
            "memory_write",
            serde_json::json!({ "title": path, "path": path, "content": "one" }),
        )
        .await;
    }

    let code = [
        "memory_edit(path='old', old_text='one', new_text='two')",
        "memory_delete(path='gone')",
        "memory_write(title='New', path='new', content='x')",
        "schedule_one_time_task(title='Follow up', instruction='check', on_own_initiative=True, schedule='2031-01-01T09:00:00')",
        "delete_task(slug='follow-up')",
        "create_skill(name='releasing', description='how', instruction='tag', keywords=['release'])",
        "update_skill(slug='releasing', content='tag from develop')",
        "create_custom_tool(name='add_one', description='Add one', input_schema={'type':'object','properties':{'a':{'type':'integer'}}}, script=\"input['a'] + 1\")",
    ]
    .join("\n");
    let session = web_session("all");
    let block = run_in_reflection(&code, "Nothing to record.");
    chat(runtime.transport(), &session, &on_reflection("note this", block)).await;
    reflected(&runtime, &session).await;

    let learned = entries(&runtime).await;
    assert_eq!(learned.len(), 1, "{learned:?}");
    let changes = runtime.deps().storage.learning_changes("plug", &learned[0].id).await.unwrap();
    let mut got: Vec<String> = changes
        .iter()
        .map(|c| format!("{} {} {}", c.kind.as_str(), c.action.as_str(), c.name))
        .collect();
    got.sort();
    assert_eq!(
        got,
        [
            "function created add_one",
            "memory created new",
            "memory deleted gone",
            "memory updated old",
            "skill created releasing",
            "skill updated releasing",
            "task created follow-up",
            "task deleted follow-up",
        ]
    );
    // Without a word from the agent, the entry still says that something changed.
    assert_eq!(learned[0].learned, ["Changed 6 things"]);

    // The version the reflection wrote says which entry it belongs to; the earlier one does not.
    let history = vizier_core::service::memory::history(
        &Services::new(runtime.deps().clone()),
        &manager(),
        "plug",
        "default".into(),
        "old",
        serde_json::from_value(serde_json::json!({})).unwrap(),
    )
    .await
    .unwrap();
    let history = serde_json::to_value(history).unwrap();
    assert_eq!(history["revisions"][0]["learning_entry_id"], learned[0].id, "{history}");
    assert!(history["revisions"][1].get("learning_entry_id").is_none(), "{history}");

    runtime.shutdown().await.unwrap();
}

/// Someone who may read every agent of the instance.
fn manager() -> Principal {
    let permissions = vec![vizier_core::access::perm::MANAGE_ALL.to_string()];
    let role = vizier_core::storage::user::Role {
        role_id: "r".into(),
        name: "r".into(),
        permissions: permissions.clone(),
        is_system: false,
        created_at: vizier_core::time::now(),
        models: None,
    };
    Principal {
        user_id: "mo".into(),
        username: "mo".into(),
        permissions,
        role,
        method: vizier_core::auth::AuthMethod::Jwt,
    }
}

/// `/dream` in `session`.
async fn dream_command(runtime: &VizierRuntime, session: &VizierSession) -> String {
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::Command("dream".into()),
        ..Default::default()
    };
    send(runtime.transport(), session, request).await
}

/// One dream tidies what two chats taught, and a change a person made in between is kept.
#[tokio::test(flavor = "multi_thread")]
async fn learning_is_tidied_up_by_one_dream() {
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = reflecting_runtime(dir.path(), &dummyplug, Duration::from_secs(1), 1).await;
    create_learning_agent(&runtime, true).await;
    let seed = web_session("seed");
    let nothing = dream_command(&runtime, &seed).await;
    assert_eq!(nothing, "There is nothing new to review");

    // What the dream will do, where every prompt of the agent carries it.
    let tidy = run_in_reflection(
        "memory_edit(path='deploys', old_text='checked by hand', new_text='checked by hand, tidied')\n\
         memory_delete(path='deploys-again')",
        "Merged the two notes.",
    );
    call_tool(
        &runtime,
        &seed,
        "memory_write",
        serde_json::json!({
            "title": "soul", "path": "soul", "bundle": "core",
            "content": format!("I tidy.\n```on_dream\n{tidy}\n```"),
        }),
    )
    .await;

    let chats = [web_session("one"), web_session("two")];
    for (chat_session, path) in chats.iter().zip(["deploys", "deploys-again"]) {
        let code = format!("memory_write(title='{path}', path='{path}', content='Tuesdays')");
        let block = run_in_reflection(&code, &format!("Learned:\n- {path}"));
        chat(runtime.transport(), chat_session, &on_reflection("note this", block)).await;
        reflected(&runtime, chat_session).await;
    }
    call_tool(
        &runtime,
        &seed,
        "memory_write",
        serde_json::json!({ "title": "deploys", "path": "deploys", "content": "Tuesdays, checked by hand" }),
    )
    .await;
    assert_eq!(entries(&runtime).await.len(), 2);

    assert_eq!(dream_command(&runtime, &seed).await, "Dream cycle started.");
    let storage = &runtime.deps().storage;
    eventually(60, || async {
        let waiting = storage.learning_unreviewed_count("plug").await.unwrap();
        let status = storage.get_dream_status("plug").await.unwrap();
        waiting == 0 && matches!(status, Some(DreamStatus::Idle))
    })
    .await;

    let journal = storage.list_dream_entries("plug".into(), None, None).await.unwrap();
    assert_eq!(journal.len(), 1, "one stage: {journal:?}");
    assert_eq!(journal[0].content, "Merged the two notes.");
    assert!(!journal[0].failed);
    assert_eq!(journal[0].source_sessions.len(), 2);
    for entry in entries(&runtime).await {
        assert_eq!(entry.reviewed_by.as_deref(), Some(journal[0].dream_cycle_id.as_str()));
    }
    let merged = call_tool(&runtime, &seed, "memory_read", serde_json::json!({ "path": "deploys" })).await;
    assert!(merged.contains("checked by hand, tidied"), "{merged}");
    let gone = call_tool(&runtime, &seed, "memory_read", serde_json::json!({ "path": "deploys-again" })).await;
    assert!(!gone.contains("Tuesdays"), "{gone}");

    for chat_session in &chats {
        let history = history_of(&runtime, chat_session).await;
        assert!(
            !history.iter().any(|h| matches!(h.content, SessionHistoryContent::Checkpoint(_))),
            "a dream makes no checkpoint"
        );
    }
    assert_eq!(dream_command(&runtime, &seed).await, "There is nothing new to review");

    runtime.shutdown().await.unwrap();
}

/// Cleanup deletes a conversation that has been quiet longer than its period, and nothing else:
/// the recent one still answers, and with cleanup off nothing goes at all.
#[tokio::test(flavor = "multi_thread")]
async fn cleanup_deletes_only_the_quiet_conversation() {
    use vizier_core::schema::cleanup::{CleanupSettings, CleanupTrigger};
    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let old = web_session("old");
    let recent = web_session("recent");
    assert!(!chat(transport, &old, "hello").await.is_empty());
    assert!(!chat(transport, &recent, "hello").await.is_empty());
    // The old chat went quiet forty days ago.
    {
        let at = chrono::Local::now().timestamp_millis() - 40 * 24 * 3600 * 1000;
        let conn = runtime.deps().sql.lock().unwrap();
        conn.execute(
            "UPDATE session_history SET timestamp = ?1 WHERE topic = 'old'",
            vizier_core::storage::sql::params![at],
        )
        .unwrap();
    }

    let off = vizier_core::cleanup::run(runtime.deps(), CleanupSettings::default(), CleanupTrigger::Cli, None).await;
    assert_eq!(off.conversations_deleted, 0);
    assert!(!history_of(&runtime, &old).await.is_empty());

    let run = vizier_core::cleanup::run(
        runtime.deps(),
        CleanupSettings { conversations: Some(30), files: None },
        CleanupTrigger::Cli,
        None,
    )
    .await;
    assert_eq!(run.conversations_deleted, 1, "{run:?}");
    assert!(history_of(&runtime, &old).await.is_empty());
    assert!(!history_of(&runtime, &recent).await.is_empty());
    assert!(!chat(transport, &recent, "hello").await.is_empty());
}

/// A person with these permissions, for calling the services directly.
fn principal(user_id: &str, permissions: &[&str]) -> Principal {
    let permissions: Vec<String> = permissions.iter().map(|p| p.to_string()).collect();
    Principal {
        user_id: user_id.into(),
        username: user_id.into(),
        role: vizier_core::storage::user::Role {
            role_id: "r".into(),
            name: "r".into(),
            permissions: permissions.clone(),
            is_system: false,
            created_at: vizier_core::time::now(),
            models: None,
        },
        permissions,
        method: vizier_core::auth::AuthMethod::Jwt,
    }
}

/// A runtime on dummyplug with one running agent, `plug`.
async fn running_agent(dummyplug: &Dummyplug) -> (VizierRuntime, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions { config: VizierConfig::with_workspace(dir.path().to_path_buf()), ..Default::default() })
        .await
        .unwrap();
    runtime
        .deps()
        .storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials { base_url: Some(dummyplug.base_url()), ..Default::default() },
        })
        .await
        .unwrap();
    // Created as the WebUI creates one, so an import (which creates the same way) is compared
    // with like.
    let body = serde_json::from_value(serde_json::json!({
        "agent_id": "plug", "name": "Agent plug", "provider": "dummyplug", "model": "dummyplug", "prompt_timeout": "1h",
    }))
    .unwrap();
    vizier_core::service::agents::create(&runtime.services(), &principal("owner-e2e", &[vizier_core::access::perm::CREATE]), body)
        .await
        .unwrap();
    (runtime, dir)
}

fn vizierfile_of(path: &std::path::Path) -> vizier_core::agent_file::vizierfile::Vizierfile {
    vizier_core::agent_file::archive::AgentFile::open(path).unwrap().vizierfile
}

#[tokio::test(flavor = "multi_thread")]
async fn agent_file_an_exported_agent_answers_on_another_install() {
    use vizier_core::agent_file::{ExportChoice, ImportChoices, Part, archive::AgentFile};
    use vizier_core::schema::{Requester, Task, TaskSchedule};
    use vizier_core::schema::revision::{RevisionActor, RevisionOrigin, RevisionTrigger};
    use vizier_core::service::agent_file;
    use vizier_core::storage::{artifact::ArtifactStorage, memory::MemoryStorage, task::TaskStorage};

    let Some(dummyplug) = Dummyplug::start() else {
        return;
    };
    dummyplug.ready().await;
    let (from, _a) = running_agent(&dummyplug).await;
    let deps = from.deps();

    // The memory tools need an embedding index this harness doesn't configure, so the memory is
    // written the way an import writes one; an artifact the agent made, and two schedules.
    let origin = RevisionOrigin { actor: RevisionActor::System, trigger: RevisionTrigger::Api, dream_cycle: None, reflection: None };
    let lisbon = "---\nslug: places/lisbon\ntitle: Lisbon\ncreated_at: 2026-12-01T10:00:00+00:00\nupdated_at: 2026-12-01T10:00:00+00:00\nagent_id: plug\nbundle: notes\n---\nTrams and tiles. See [[artifact:map.txt]].\n";
    deps.storage.import_agent_documents("plug", vec![("notes".into(), "places/lisbon".into(), lisbon.as_bytes().to_vec())], &origin).await.unwrap();
    let now = vizier_core::time::now();
    deps.artifacts.import("plug", Requester::Agent("plug".into()), "map.txt", "text/plain", b"north is up", None, now, now).await.unwrap();
    for (slug, on) in [("weekly-digest", true), ("monthly-review", false)] {
        deps.storage
            .save_task(Task {
                slug: slug.into(),
                requester: Requester::User("owner-e2e".into()),
                agent_id: "plug".into(),
                title: slug.into(),
                instruction: "Sum it up".into(),
                is_active: on,
                schedule: TaskSchedule::CronTask("0 9 * * 1".into()),
                last_executed_at: None,
                timestamp: now,
            })
            .await
            .unwrap();
    }

    // The agent keeps answering while it is exported: the export never pauses it.
    let session = VizierSession("plug".into(), VizierChannelId::HTTP("e2e".into(), "export".into()), Some("export".into()));
    let owner = principal("owner-e2e", &[]);
    let choice = ExportChoice { parts: vec![Part::Memories, Part::Journal, Part::Artifacts], schedules: true.into(), ..Default::default() };
    let services = from.services();
    let (reply, exported) = tokio::join!(chat(from.transport(), &session, "hello"), agent_file::export(&services, &owner, "plug", &choice));
    assert!(!reply.is_empty(), "the agent answered during the export");
    let file = exported.unwrap().file;

    let mut archive = AgentFile::open(file.path()).unwrap();
    assert!(archive.manifest.is_some(), "a .vz carries its manifest");
    for name in ["memory/core/soul.md", "memory/notes/places/lisbon.md", "artifacts/map.txt/artifact.json", "artifacts/map.txt/content"] {
        assert!(archive.names_under(name).iter().any(|n| n == name), "{name} is in the archive: {:?}", archive.names_under(""));
    }
    let memory = String::from_utf8(archive.read("memory/notes/places/lisbon.md").unwrap()).unwrap();
    assert!(memory.contains("[[artifact:map.txt]]"), "the link travels as written: {memory}");

    // Another install: the agent is created like any other and answers there.
    let (to, _b) = running_agent(&dummyplug).await;
    let s = to.services();
    let who = principal("importer-e2e", &[vizier_core::access::perm::CREATE]);
    let plan = agent_file::inspect(&s, &who, file.path()).await.unwrap();
    assert_eq!(plan.agent.agent_id, "plug-2", "plug is taken there, so the next free ID");
    let choices = ImportChoices {
        agent: plan.agent.clone(),
        parts: plan.parts.keys().copied().collect(),
        schedules: plan.schedules.iter().map(|d| (d.slug.clone(), d.active)).collect(),
        triggers: Default::default(),
        integrations: Default::default(),
        secrets: Default::default(),
    };
    agent_file::import(&s, &who, file.path(), choices.clone()).await.unwrap();
    let moved = VizierSession("plug-2".into(), VizierChannelId::HTTP("e2e".into(), "moved".into()), Some("moved".into()));
    assert!(!chat(to.transport(), &moved, "hello").await.is_empty(), "the imported agent answers");
    let tasks = to.deps().storage.get_task_list(Some("plug-2".into()), None).await.unwrap();
    let state = |slug: &str| tasks.iter().find(|t| t.slug == slug).map(|t| t.is_active);
    assert_eq!((state("weekly-digest"), state("monthly-review")), (Some(true), Some(false)), "each schedule keeps its on or off");
    let artifact = to.deps().storage.get_artifact_by_name("plug-2", "map.txt").await.unwrap().expect("the artifact came along");
    assert_eq!(to.deps().artifacts.read_content("plug-2", &artifact.id).await.unwrap(), b"north is up");
    assert!(to.deps().storage.get_memory_detail("plug-2".into(), Some("notes".into()), "places/lisbon".into()).await.unwrap().is_some());

    // Exported again by picks, it answers with those and no others.
    let picked = ExportChoice { schedules: vizier_core::agent_file::Pick::only(["monthly-review"]), ..Default::default() };
    let small = agent_file::export(&services, &owner, "plug", &picked).await.unwrap();
    assert_eq!(small.file_name, "Agent-plug.Vizierfile");
    let mut plan = agent_file::inspect(&s, &who, small.file.path()).await.unwrap();
    plan.agent.agent_id = "plug-picked".into();
    let few = ImportChoices {
        agent: plan.agent,
        parts: vec![],
        schedules: plan.schedules.iter().map(|d| (d.slug.clone(), d.active)).collect(),
        triggers: Default::default(),
        integrations: Default::default(),
        secrets: Default::default(),
    };
    agent_file::import(&s, &who, small.file.path(), few).await.unwrap();
    let moved = VizierSession("plug-picked".into(), VizierChannelId::HTTP("e2e".into(), "picked".into()), Some("picked".into()));
    assert!(!chat(to.transport(), &moved, "hello").await.is_empty(), "the agent made from a few picks answers");
    let tasks = to.deps().storage.get_task_list(Some("plug-picked".into()), None).await.unwrap();
    assert_eq!(tasks.iter().map(|t| (t.slug.as_str(), t.is_active)).collect::<Vec<_>>(), [("monthly-review", false)]);
    assert!(to.deps().storage.get_artifact_by_name("plug-picked", "map.txt").await.unwrap().is_none());

    // A round trip changes nothing but the version, the ID and the time it was written.
    let again = agent_file::export(&s, &principal("importer-e2e", &[]), "plug-2", &choice).await.unwrap().file;
    let (mut first, mut second) = (vizierfile_of(file.path()), vizierfile_of(again.path()));
    for f in [&mut first, &mut second] {
        f.vizier_version.clear();
        f.agent.agent_id.clear();
    }
    assert_eq!(first.to_yaml().unwrap(), second.to_yaml().unwrap());

    // A byte changed in the archive is refused, and writes nothing.
    let mut bytes = std::fs::read(file.path()).unwrap();
    let at = bytes.windows(b"Trams".len()).position(|w| w == b"Trams");
    let damaged = tempfile::NamedTempFile::new().unwrap();
    if let Some(at) = at {
        bytes[at] ^= 0x20;
        std::fs::write(damaged.path(), &bytes).unwrap();
    } else {
        // Compressed, so the text isn't there to change: flip a byte in the middle instead.
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xff;
        std::fs::write(damaged.path(), &bytes).unwrap();
    }
    let mut refused = choices;
    refused.agent.agent_id = "plug-3".into();
    assert!(agent_file::import(&s, &who, damaged.path(), refused).await.is_err(), "a damaged file is refused");
    assert!(to.deps().storage.get_memory_detail("plug-3".into(), Some("notes".into()), "places/lisbon".into()).await.unwrap().is_none());

    to.shutdown().await.unwrap();
    from.shutdown().await.unwrap();
}

/// One dummyplug agent with memory per id, running in one workspace, all owned by `owner`.
async fn owned_agents(dummyplug: &Dummyplug, owner: &str, ids: &[&str]) -> (VizierRuntime, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    runtime
        .deps()
        .storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials { base_url: Some(dummyplug.base_url()), ..Default::default() },
        })
        .await
        .unwrap();
    for id in ids {
        let mut config = memory_agent(id);
        config.owner_id = Some(owner.into());
        let (resp, created) = tokio::sync::oneshot::channel();
        runtime
            .transport()
            .send_agent_command(AgentCommand::Create { agent_id: id.to_string(), config, resp })
            .await
            .unwrap();
        match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
            AgentCommandResult::Ok(_) => {}
            AgentCommandResult::Error(e) => panic!("create failed: {e}"),
        }
    }
    (runtime, dir)
}

/// A WebUI chat of `user`'s with `agent`.
fn own_chat(agent: &str, user: &str, topic: &str) -> VizierSession {
    VizierSession(agent.into(), VizierChannelId::HTTP(user.into(), "vizier-webui".into()), Some(topic.into()))
}

async fn find(
    services: &Services,
    who: &Principal,
    q: &str,
    agent: Option<&str>,
) -> Result<SearchResponse, ServiceError> {
    let query = SearchQuery { q: q.into(), agent: agent.map(String::from), ..Default::default() };
    vizier_core::service::search::search(services, who, query).await
}

fn totals(response: &SearchResponse) -> Vec<(SearchKind, usize)> {
    response.groups.iter().map(|g| (g.kind, g.total)).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn search_finds_messages_in_one_agent() {
    let Some(dummyplug) = Dummyplug::start() else {
        return;
    };
    dummyplug.ready().await;
    let (runtime, _dir) = owned_agents(&dummyplug, "ana", &["pele"]).await;
    let transport = runtime.transport();
    let deps = runtime.deps().clone();
    let session = own_chat("pele", "ana", "invoices");

    chat_as(transport, &session, "the two invoices from Hartmann still show the old VAT number", Some("ana")).await;
    deps.storage
        .save_session_detail(VizierSessionDetail {
            agent_id: "pele".into(),
            channel: session.1.clone(),
            topic: session.2.clone(),
            title: "Q4 supplier invoices".into(),
            is_thinking: false,
        })
        .await
        .unwrap();
    let written = serde_json::json!({ "tool": "execute_python", "arguments": {
        "intent": "note the invoice workflow",
        "code": "memory_write(bundle=\"notes\", path=\"finance/invoice-workflow\", title=\"Invoice workflow\", \
                 content=\"Check the VAT number, match the PO.\")",
    }});
    // Sent as the owner, who may use the tool, into a chat that is not theirs, so the request
    // doesn't count among the messages they search.
    let reply = chat_as(transport, &own_chat("pele", "ben", "tools"), &written.to_string(), Some("ana")).await;
    assert!(reply.contains("\"ok\":true"), "the document was written: {reply}");
    deps.artifacts
        .import(
            "pele",
            Requester::User("ana".into()),
            "invoices-q4.xlsx",
            "application/octet-stream",
            b"cells",
            None,
            vizier_core::time::now(),
            vizier_core::time::now(),
        )
        .await
        .unwrap();

    let services = Services::new(deps.clone());
    let ana = principal("ana", &[]);
    let found = find(&services, &ana, "invoice", Some("pele")).await.unwrap();
    assert_eq!(
        totals(&found),
        // The reply to plain text is filler from the model, so only what was said matches.
        [(SearchKind::Chats, 1), (SearchKind::Messages, 1), (SearchKind::Memory, 1), (SearchKind::Artifacts, 1)]
    );
    let message = &found.groups[1].results[0];
    let excerpt = message.excerpt.as_deref().expect("a message has an excerpt");
    let [from, to] = message.matches[0];
    assert_eq!(excerpt.chars().skip(from).take(to - from).collect::<String>().to_lowercase(), "invoice");
    assert_eq!(message.target.params.get("topic").map(String::as_str), Some("invoices"));
    assert!(message.target.params.contains_key("at"));

    // Every word is required, and the start of one is enough.
    let both = find(&services, &ana, "invoi vat", Some("pele")).await.unwrap();
    assert_eq!(totals(&both), [(SearchKind::Messages, 1), (SearchKind::Memory, 1)]);
    let neither = find(&services, &ana, "invoice zebra", Some("pele")).await.unwrap();
    assert!(neither.groups.is_empty(), "{:?}", totals(&neither));

    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn search_across_agents_respects_access() {
    let Some(dummyplug) = Dummyplug::start() else {
        return;
    };
    dummyplug.ready().await;
    let (runtime, _dir) = owned_agents(&dummyplug, "ana", &["pele", "mara"]).await;
    let transport = runtime.transport();
    chat_as(transport, &own_chat("pele", "ana", "invoices"), "the Hartmann invoice", Some("ana")).await;
    chat_as(transport, &own_chat("mara", "ana", "trip"), "aisle seat, back via Lisbon if cheaper", Some("ana")).await;

    let services = Services::new(runtime.deps().clone());
    let ana = principal("ana", &[]);
    let lisbon = find(&services, &ana, "lisbon", None).await.unwrap();
    assert_eq!(totals(&lisbon), [(SearchKind::Messages, 1)]);
    assert!(lisbon.groups[0].results.iter().all(|r| r.agent.name == "Agent mara"));

    // Someone with no access to either learns nothing, not even that there is something.
    let sam = principal("sam", &[]);
    assert!(find(&services, &sam, "invoice", None).await.unwrap().groups.is_empty());
    assert!(matches!(
        find(&services, &sam, "invoice", Some("pele")).await,
        Err(ServiceError::Forbidden(_))
    ));

    // Shared at Chat: the owner's chats are still not theirs, only their own.
    use vizier_core::storage::agent::AgentStorage as _;
    let mut config = runtime.deps().storage.get_agent("pele").await.unwrap().unwrap();
    config.shared_to = vec![Share::new("sam", Preset::Chat)];
    runtime.deps().storage.update_agent("pele", &config).await.unwrap();
    assert!(find(&services, &sam, "invoice", Some("pele")).await.unwrap().groups.is_empty());
    chat_as(transport, &own_chat("pele", "sam", "mine"), "sam's invoice question", Some("sam")).await;
    let own = find(&services, &sam, "invoice", Some("pele")).await.unwrap();
    assert_eq!(totals(&own), [(SearchKind::Messages, 1)]);
    assert!(own.groups[0].results.iter().all(|r| r.target.params.get("topic").map(String::as_str) == Some("mine")));

    runtime.shutdown().await.unwrap();
}

/// A model and a thinking effort for each of the agent's activities, read back from what the
/// server was really sent.
mod activity_models {
    use super::*;
    use vizier_core::{
        llm::Effort,
        schema::{Activities, ActivitySetting, ModelOverride, SideChat},
        storage::agent::AgentStorage as _,
        service::agents::{self as agents_service, ChatRequest, ModelOverrideRequest},
    };

    async fn update(runtime: &VizierRuntime, config: AgentConfig) {
        let (resp, updated) = tokio::sync::oneshot::channel();
        runtime
            .transport()
            .send_agent_command(AgentCommand::Update { agent_id: "plug".into(), config, resp })
            .await
            .unwrap();
        match tokio::time::timeout(TURN_TIMEOUT, updated).await.unwrap().unwrap() {
            AgentCommandResult::Ok(_) => {}
            AgentCommandResult::Error(e) => panic!("update failed: {e}"),
        }
    }

    fn setting(model: Option<&str>, effort: Option<Effort>) -> ActivitySetting {
        ActivitySetting {
            provider: model.map(|_| ProviderId::DUMMYPLUG),
            model: model.map(String::from),
            effort,
        }
    }

    fn unattended(text: &str) -> VizierRequest {
        VizierRequest {
            timestamp: vizier_core::time::now(),
            user: "e2e".into(),
            content: VizierRequestContent::Unattended(text.into()),
            ..Default::default()
        }
    }

    fn task_run() -> VizierSession {
        VizierSession("plug".into(), VizierChannelId::Task("daily".into(), vizier_core::time::now()), None)
    }

    fn trigger_run() -> VizierSession {
        VizierSession("plug".into(), VizierChannelId::Trigger("ci".into(), vizier_core::time::now()), None)
    }

    /// The error a turn ends with.
    async fn refusal(runtime: &VizierRuntime, session: &VizierSession, request: VizierRequest) -> String {
        let (tx, rx) = runtime.transport().reply_channel().await.unwrap();
        runtime.transport().send_request(session.clone(), request, Some(tx)).await.unwrap();
        tokio::time::timeout(TURN_TIMEOUT, async {
            while let Ok(response) = rx.recv_async().await {
                match response.content {
                    VizierResponseContent::Error { message, .. } => return message,
                    VizierResponseContent::Message { content, .. } => panic!("answered: {content}"),
                    _ => {}
                }
            }
            panic!("the turn ended without an error");
        })
        .await
        .expect("the turn ended in time")
    }

    /// What was saved, in order, with the reasoning beside its kind.
    async fn trail(runtime: &VizierRuntime, session: &VizierSession) -> Vec<String> {
        history_of(runtime, session)
            .await
            .iter()
            .map(|h| match &h.content {
                SessionHistoryContent::Request(_) => "Request".into(),
                SessionHistoryContent::ToolCall { .. } => "ToolCall".into(),
                SessionHistoryContent::ToolResult { .. } => "ToolResult".into(),
                SessionHistoryContent::Response(_) => "Response".into(),
                SessionHistoryContent::Reasoning { text, .. } => format!("Reasoning: {text}"),
                _ => "other".into(),
            })
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_chat_effort_is_sent_replaced_and_kept() {
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        let session = web_session("effort");
        let ask = || chat(runtime.transport(), &session, "which-model");
        assert_eq!(ask().await, "model=dummyplug effort=default");

        let with = |model: &str, effort| AgentConfig {
            model: model.into(),
            effort: Some(effort),
            ..agent_config("plug")
        };
        update(&runtime, with("dummyplug", Effort::High)).await;
        assert_eq!(ask().await, "model=dummyplug effort=high");
        update(&runtime, with("dummyplug", Effort::Max)).await;
        assert_eq!(ask().await, "model=dummyplug effort=high", "the nearest level it has");

        // A model with no levels is sent none, and the saved choice is there for the next one.
        update(&runtime, with("x-plain", Effort::High)).await;
        assert_eq!(ask().await, "model=x-plain effort=default");
        let mut kept = runtime.deps().storage.get_agent("plug").await.unwrap().unwrap();
        assert_eq!(kept.effort, Some(Effort::High));
        kept.model = "dummyplug".into();
        update(&runtime, kept).await;
        assert_eq!(ask().await, "model=dummyplug effort=high");
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn each_activity_uses_its_own_model_and_effort() {
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        let transport = runtime.transport();
        update(&runtime, AgentConfig {
            effort: Some(Effort::High),
            activities: Activities {
                learning: setting(Some("x-learn"), Some(Effort::Medium)),
                scheduled: setting(Some("x-task"), None),
                triggers: setting(None, Some(Effort::Low)),
                ..Default::default()
            },
            ..agent_config("plug")
        })
        .await;

        let chatting = web_session("chat");
        assert_eq!(chat(transport, &chatting, "which-model").await, "model=dummyplug effort=high");

        let run = task_run();
        assert_eq!(send(transport, &run, unattended("which-model")).await, "model=x-task effort=default");
        assert_eq!(chat(transport, &run, "which-model").await, "model=x-task effort=default", "a reply in the run");

        assert_eq!(
            send(transport, &trigger_run(), unattended("which-model")).await,
            "model=dummyplug effort=low"
        );
        assert_eq!(dream(transport, &chatting, "which-model").await, "model=x-learn effort=medium");

        // A subagent thinks as the turn that hired it does.
        let hire = "r = spawn_subagents(tasks=[{'task': 'which-model'}])\nw = wait_subagents(ids=[r['subagents'][0]['id']])\nw";
        let hired = send(transport, &task_run(), unattended(&run_python(hire, false, None))).await;
        assert!(hired.contains("model=x-task effort=default"), "{hired}");
        let hired = chat(transport, &chatting, &run_python(hire, false, None)).await;
        assert!(hired.contains("model=dummyplug effort=high"), "{hired}");
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_reflection_runs_on_the_learning_model() {
        let Some(dummyplug) = Dummyplug::start() else { return };
        dummyplug.ready().await;
        let dir = tempfile::tempdir().unwrap();
        let runtime = reflecting_runtime(dir.path(), &dummyplug, Duration::from_secs(1), 1).await;
        let mut config = memory_agent("plug");
        config.reflection_enabled = Some(true);
        config.activities.learning = setting(Some("x-learn"), None);
        let (resp, created) = tokio::sync::oneshot::channel();
        runtime
            .transport()
            .send_agent_command(AgentCommand::Create { agent_id: "plug".into(), config, resp })
            .await
            .unwrap();
        assert!(matches!(created.await.unwrap(), AgentCommandResult::Ok(_)));

        let session = web_session("learned");
        let block = serde_json::json!({ "say": "Noticed:\n- It works." });
        chat(runtime.transport(), &session, &on_reflection("hello", block)).await;
        reflected(&runtime, &session).await;

        let q = UsageQuery {
            agent_id: "plug".into(),
            start: vizier_core::time::epoch(),
            end: vizier_core::time::now() + chrono::Duration::days(1),
            activity: None,
            kind: None,
            conversation: None,
        };
        let used = runtime.deps().storage.usage_groups(&q, UsageGrouping::Activity).await.unwrap();
        let models = |activity| -> Vec<&str> {
            used.iter().filter(|g| g.activity == Some(activity) && g.kind == UsageKind::Text).map(|g| g.model.as_str()).collect()
        };
        assert_eq!(models(UsageActivity::Reflection), ["x-learn"], "{used:?}");
        assert_eq!(models(UsageActivity::Chat), ["dummyplug"], "{used:?}");
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_unavailable_activity_model_fails_only_that_activity() {
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        let mut config = agent_config("plug");
        config.activities.scheduled = ActivitySetting {
            provider: Some("not-connected".parse().unwrap()),
            model: Some("gone".into()),
            effort: None,
        };
        update(&runtime, config).await;
        let why = refusal(&runtime, &task_run(), unattended("which-model")).await;
        assert!(why.contains("gone") && why.to_lowercase().contains("scheduled"), "{why}");
        let reply = chat(runtime.transport(), &web_session("fine"), "which-model").await;
        assert_eq!(reply, "model=dummyplug effort=default");
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_effort_override_covers_one_turn_and_needs_the_permission() {
        let Some(dummyplug) = Dummyplug::start() else { return };
        dummyplug.ready().await;
        let (runtime, _dir) = owned_agents(&dummyplug, "ana", &["plug"]).await;
        let with = |effort_override, model_override| VizierRequest {
            timestamp: vizier_core::time::now(),
            user: "e2e".into(),
            content: VizierRequestContent::Chat("which-model".into()),
            effort_override,
            model_override,
            ..Default::default()
        };
        let session = web_session("override");
        let transport = runtime.transport();
        assert_eq!(send(transport, &session, with(Some(Effort::Low), None)).await, "model=dummyplug effort=low");
        assert_eq!(send(transport, &session, with(None, None)).await, "model=dummyplug effort=default");
        // A model chosen for the conversation keeps the chat's effort, unless that is chosen too.
        let config = AgentConfig { model: "x-own".into(), effort: Some(Effort::High), ..memory_agent("plug") };
        update(&runtime, AgentConfig { owner_id: Some("ana".into()), ..config }).await;
        let other = || Some(ModelOverride { provider: "dummyplug".into(), model: "dummyplug".into() });
        assert_eq!(send(transport, &session, with(None, other())).await, "model=dummyplug effort=high");
        assert_eq!(
            send(transport, &session, with(Some(Effort::Medium), other())).await,
            "model=dummyplug effort=medium"
        );

        // Through the service, someone who may chat but not choose the model is refused.
        let storage = runtime.deps().storage.clone();
        let role = storage.create_role("chatter", vec![], false).await.unwrap();
        let sam = storage.create_user("sam", "", &role.role_id).await.unwrap();
        let mut config = storage.get_agent("plug").await.unwrap().unwrap();
        config.shared_to = vec![Share::new(sam.user_id.clone(), Preset::Chat)];
        storage.update_agent("plug", &config).await.unwrap();
        let services = Services::new(runtime.deps().clone());
        let ask = |effort_override, model_override| ChatRequest {
            channel_id: "vizier-webui".into(),
            topic_id: "t".into(),
            content: "which-model".into(),
            attachments: None,
            model_override,
            effort_override,
        };
        let who = principal(&sam.user_id, &[]);
        for body in [
            ask(Some(Effort::Low), None),
            ask(None, Some(ModelOverrideRequest { provider: "dummyplug".into(), model: "dummyplug".into() })),
        ] {
            let refused = agents_service::chat(&services, &who, "plug", body).await;
            assert!(matches!(refused, Err(ServiceError::Forbidden(_))), "refused without the permission: {refused:?}");
        }
        runtime.shutdown().await.unwrap();
    }

    /// An agent stored by an earlier version, with a model for its dreams only.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_old_dream_model_becomes_the_learning_model() {
        let Some((_dummyplug, runtime, dir)) = detached_harness().await else { return };
        runtime.shutdown().await.unwrap();
        let db = rusqlite::Connection::open(dir.path().join(".runtime/vizier.db")).unwrap();
        let changed = db
            .execute(
                "UPDATE agent_config SET settings = json_set(json_remove(settings, '$.activities'), \
                 '$.dream_provider', 'dummyplug', '$.dream_model', 'x-dream')",
                [],
            )
            .unwrap();
        assert_eq!(changed, 1);
        drop(db);

        let runtime = VizierRuntime::start(RuntimeOptions {
            config: VizierConfig::with_workspace(dir.path().to_path_buf()),
            ..Default::default()
        })
        .await
        .unwrap();
        let stored = runtime.deps().storage.get_agent("plug").await.unwrap().unwrap();
        assert_eq!(stored.activities.learning, setting(Some("x-dream"), None));
        let source = web_session("old");
        chat(runtime.transport(), &source, "hello").await;
        assert_eq!(dream(runtime.transport(), &source, "which-model").await, "model=x-dream effort=default");

        // An older client sends the whole agent back as it read it.
        let services = Services::new(runtime.deps().clone());
        let root = manager();
        let read = agents_service::detail(&services, &root, "plug").await.unwrap();
        let mut body = serde_json::to_value(&read).unwrap();
        assert_eq!(body["dream_model"], "x-dream", "still there under the old name");
        body["name"] = "Renamed".into();
        let body = serde_json::from_value(body).expect("a read is a valid update");
        agents_service::update(&services, &root, "plug", body).await.unwrap();
        let after = runtime.deps().storage.get_agent("plug").await.unwrap().unwrap();
        assert_eq!(after.name, "Renamed");
        assert_eq!(after.activities, stored.activities);
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reasoning_is_saved_with_its_step_and_read_back_by_the_same_model_only() {
        let Some((_dummyplug, runtime, _dir)) = detached_harness().await else { return };
        let transport = runtime.transport();
        let session = web_session("reasoning");
        assert_eq!(chat(transport, &session, "reason first thought").await, "ok");
        assert_eq!(trail(&runtime, &session).await, ["Request", "Reasoning: first thought", "Response"]);

        let call = serde_json::json!({ "tool": "think", "arguments": { "thought": "noted" } });
        chat(transport, &session, &format!("reason second thought\n{call}")).await;
        let saved = trail(&runtime, &session).await;
        assert_eq!(saved[3..6], ["Request", "Reasoning: second thought", "ToolCall"], "{saved:?}");

        let ask = |model: Option<&str>| VizierRequest {
            timestamp: vizier_core::time::now(),
            user: "e2e".into(),
            content: VizierRequestContent::Chat("what-reasoning".into()),
            model_override: model.map(|m| ModelOverride { provider: "dummyplug".into(), model: m.into() }),
            ..Default::default()
        };
        assert_eq!(send(transport, &session, ask(None)).await, "first thought\nsecond thought");
        update(&runtime, AgentConfig { model: "x-other".into(), ..agent_config("plug") }).await;
        assert_eq!(send(transport, &session, ask(None)).await, "(none)", "another model's reasoning");
        assert_eq!(send(transport, &session, ask(Some("dummyplug"))).await, "first thought\nsecond thought");

        // A side chat leaves nothing behind, its reasoning included.
        let before = history_of(&runtime, &session).await.len();
        let aside = VizierRequest {
            content: VizierRequestContent::Btw(SideChat { question: "reason aside".into(), turns: vec![] }),
            ..ask(None)
        };
        send(transport, &session, aside).await;
        assert_eq!(history_of(&runtime, &session).await.len(), before);
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn saved_reasoning_is_not_searched() {
        let Some(dummyplug) = Dummyplug::start() else { return };
        dummyplug.ready().await;
        let (runtime, _dir) = owned_agents(&dummyplug, "ana", &["plug"]).await;
        // The words are in the request too, so the only hit there may be is that message.
        let session = own_chat("plug", "ana", "hidden");
        chat_as(runtime.transport(), &session, "reason marmalade", Some("ana")).await;
        assert!(trail(&runtime, &session).await.contains(&"Reasoning: marmalade".to_string()));
        let services = Services::new(runtime.deps().clone());
        let found = find(&services, &principal("ana", &[]), "marmalade", Some("plug")).await.unwrap();
        let messages: usize = totals(&found).iter().filter(|(k, _)| *k == SearchKind::Messages).map(|(_, n)| n).sum();
        assert_eq!(messages, 1, "{:?}", totals(&found));
        runtime.shutdown().await.unwrap();
    }
}

// ---- Files between an agent and the workers or agents it asks ----------------------------------

/// Put a file in a conversation the way an upload does; answers its upload id.
async fn give_file(runtime: &VizierRuntime, session: &VizierSession, name: &str, text: &str) -> String {
    use vizier_core::storage::session_file::SessionFileStorage;
    let deps = runtime.deps();
    let upload = deps.file_manager.upload(name, text.into()).await.unwrap();
    deps.storage.save_session_file(session, name, "text/plain", upload.size, &upload.id).await.unwrap();
    deps.storage.label_session_file(session, name, Some("e2e"), None).await.unwrap();
    upload.id
}

/// A conversation's files as (name, upload id, sender), by name.
async fn files_in(runtime: &VizierRuntime, session: &VizierSession) -> Vec<(String, String, String)> {
    use vizier_core::storage::session_file::SessionFileStorage;
    let mut files: Vec<_> = runtime
        .deps()
        .storage
        .list_session_files(session)
        .await
        .unwrap()
        .into_iter()
        .map(|f| (f.filename, f.file_id, f.sender.unwrap_or_default()))
        .collect();
    files.sort();
    files
}

async fn text_of(runtime: &VizierRuntime, file_id: &str) -> String {
    String::from_utf8(runtime.deps().file_manager.get(file_id).await.unwrap().1).unwrap()
}

/// What the script in a reply returned.
fn json_in(reply: &str) -> serde_json::Value {
    let start = reply.find('{').unwrap_or_else(|| panic!("no JSON in {reply}"));
    serde_json::Deserializer::from_str(&reply[start..])
        .into_iter::<serde_json::Value>()
        .next()
        .unwrap()
        .unwrap_or_else(|e| panic!("{e} in {reply}"))["result"]
        .take()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_helper_gets_the_files_named_for_it_and_no_other() {
    use vizier_core::storage::subagent::SubagentStorage;
    let Some((_dummyplug, runtime, _dir)) = consultation_harness().await else { return };
    let session = web_session("hand");
    let notes = give_file(&runtime, &session, "notes.txt", "hello").await;
    give_file(&runtime, &session, "other.txt", "private").await;
    let list = run_python("list_session_files()", false, None);

    let code = format!(
        "r = spawn_subagents(tasks=[{{'task': {list:?}, 'files': ['notes.txt']}}, {{'task': {list:?}}}])
w = wait_subagents(ids=[x['id'] for x in r['subagents']])
c = consult_agent(consultations=[{{'agent': 'beta', 'request': {list:?}, 'files': ['notes.txt']}}])
wait_consultations(ids=[x['id'] for x in c['consultations']])
[x['state'] for x in w['subagents']]"
    );
    let reply = chat(runtime.transport(), &session, &run_python(&code, false, None)).await;
    assert!(reply.contains("answered"), "{reply}");
    let rows = runtime.deps().storage.list_subagents(&session, 50).await.unwrap();
    assert_eq!(rows.len(), 3);
    for row in &rows {
        let result = row.result.clone().unwrap_or_default();
        assert!(!result.contains("other.txt"), "{result}");
        let named = row.consultee_id.is_some() || row.position == 1;
        assert_eq!(result.contains("notes.txt"), named, "{result}");
        let theirs = files_in(&runtime, &row.worker_session()).await;
        let expected = vec![("notes.txt".to_string(), notes.clone(), "plug".to_string())];
        assert_eq!(theirs, if named { expected } else { vec![] }, "the same upload, from plug");
        let history = history_of(&runtime, &row.worker_session()).await;
        let shown = history.iter().find_map(|h| match &h.content {
            SessionHistoryContent::Request(r) => Some(r.attachments.len()),
            _ => None,
        });
        assert_eq!(shown, Some(named as usize), "history shows what came with the request");
    }

    // One bad name starts nobody; access is settled before files are.
    let refused = call_tool(&runtime, &session, "spawn_subagents", serde_json::json!({
        "tasks": [{ "task": "a", "files": ["notes.txt"] }, { "task": "b", "files": ["nope.txt"] }]
    })).await;
    assert!(refused.contains("unknown_file") && refused.contains("nope.txt"), "{refused}");
    let many: Vec<String> = (0..11).map(|n| format!("{n}.txt")).collect();
    let refused = call_tool(&runtime, &session, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "beta", "request": "a", "files": many }]
    })).await;
    assert!(refused.contains("invalid_input"), "{refused}");
    let refused = call_tool(&runtime, &session, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "gamma", "request": "a", "files": ["nope.txt"] }]
    })).await;
    assert!(refused.contains("unknown_agent"), "{refused}");
    assert_eq!(runtime.deps().storage.list_subagents(&session, 50).await.unwrap().len(), 3);

    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn files_a_helper_attaches_come_back_with_its_answer() {
    use vizier_core::storage::{artifact::ArtifactStorage, subagent::SubagentStorage};
    let Some((_dummyplug, runtime, dir)) = consultation_harness().await else { return };
    let session = web_session("back");
    let notes = give_file(&runtime, &session, "notes.txt", "hello").await;
    let made = dir.path().join("made.txt");
    std::fs::write(&made, "made by beta").unwrap();

    // Its own file under a taken name, an artifact, and the file it was sent, unchanged.
    let work = run_python(
        &format!(
            "send_session_file(filename='notes.txt')
promote_artifact(filename='notes.txt', name='kept.txt')
send_attachment(artifact='kept.txt')
load_path_as_session_file(path={made:?}, filename='notes.txt')
send_session_file(filename='notes.txt')"
        ),
        false,
        None,
    );
    let started = call_tool(&runtime, &session, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "beta", "request": work, "files": ["notes.txt"] }]
    })).await;
    let id = consultation_id(&started);
    let waited = call_tool(&runtime, &session, "wait_consultations", serde_json::json!({ "ids": [id] })).await;
    let waited = json_in(&waited);
    let row = &waited["consultations"][0];
    let names: Vec<&str> =
        row["files"].as_array().unwrap_or_else(|| panic!("{row}")).iter().map(|f| f["filename"].as_str().unwrap()).collect();
    assert_eq!(names, ["notes.txt", "kept.txt", "notes (2).txt"], "{row}");

    let mine = files_in(&runtime, &session).await;
    assert_eq!(mine.len(), 3, "{mine:?}");
    let of = |name: &str| mine.iter().find(|f| f.0 == name).cloned().unwrap();
    assert_eq!(of("notes.txt"), ("notes.txt".into(), notes, "e2e".into()), "the person's file is untouched");
    assert_eq!(of("notes (2).txt").2, "beta");
    assert_eq!(text_of(&runtime, &of("notes (2).txt").1).await, "made by beta");
    assert_eq!(text_of(&runtime, &of("kept.txt").1).await, "hello");
    assert!(runtime.deps().storage.get_artifact_by_name("plug", "kept.txt").await.unwrap().is_none());

    // The agent can send what came back.
    let sent = call_tool(&runtime, &session, "send_session_file", serde_json::json!({ "filename": "notes (2).txt" })).await;
    assert!(sent.contains("sent"), "{sent}");

    // Nobody waits: the delivery names the file, which is already there.
    let later = web_session("back-later");
    give_file(&runtime, &later, "a.txt", "a").await;
    let slow = run_python(
        &format!("load_path_as_session_file(path={made:?})\nsend_session_file(filename='made.txt')"),
        false,
        None,
    );
    call_tool(&runtime, &later, "consult_agent", serde_json::json!({
        "consultations": [{ "agent": "beta", "request": slow }]
    })).await;
    eventually(30, || async { !consultation_deliveries(&history_of(&runtime, &later).await).is_empty() }).await;
    let delivered = consultation_deliveries(&history_of(&runtime, &later).await);
    assert!(delivered[0].contains("files added to this conversation: made.txt (text/plain)"), "{delivered:?}");
    assert_eq!(files_in(&runtime, &later).await.len(), 2);

    // One that is stopped after attaching a file hands nothing over.
    let gone = web_session("back-stopped");
    let endless = run_python(
        &format!("load_path_as_session_file(path={made:?})\nsend_session_file(filename='made.txt')\nshell_exec(commands='sleep 20')"),
        false,
        None,
    );
    let started = json_in(&call_tool(&runtime, &gone, "spawn_subagents", serde_json::json!({ "tasks": [{ "task": endless }] })).await);
    let id = started["subagents"][0]["id"].as_str().unwrap().to_string();
    let worker = runtime.deps().storage.get_subagent(&id).await.unwrap().unwrap().worker_session();
    eventually(20, || async { files_in(&runtime, &worker).await.len() == 1 }).await;
    call_tool(&runtime, &gone, "stop_subagent", serde_json::json!({ "id": id })).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(files_in(&runtime, &gone).await.is_empty());

    // Deleting the asking conversation takes beta's copies, and keeps uploads still in use.
    let theirs = runtime.deps().storage.list_subagents(&session, 50).await.unwrap()[0].worker_session();
    assert!(!files_in(&runtime, &theirs).await.is_empty());
    let shared = of("notes (2).txt").1;
    let workers = runtime.deps().subagents.delete_session(&session).await;
    vizier_core::agents::subagents::delete_worker_conversations(&runtime.deps().session_files, workers).await;
    assert!(files_in(&runtime, &theirs).await.is_empty());
    assert_eq!(text_of(&runtime, &shared).await, "made by beta", "plug's conversation still holds it");

    runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_carries_a_file_and_so_does_its_reply() {
    use vizier_core::storage::subagent::SubagentStorage;
    let Some((_dummyplug, runtime, _dir)) = consultation_harness().await else { return };
    let session = web_session("ask-file");
    give_file(&runtime, &session, "notes.txt", "hello").await;
    give_file(&runtime, &session, "other.txt", "more").await;
    let ask = run_python("ask_main_agent(question='this one?', files=['notes.txt'])", false, None);
    let started = json_in(&call_tool(&runtime, &session, "spawn_subagents", serde_json::json!({
        "tasks": [{ "task": ask, "files": ["notes.txt"] }]
    })).await);
    let id = started["subagents"][0]["id"].as_str().unwrap().to_string();
    let waited = json_in(&call_tool(&runtime, &session, "wait_subagents", serde_json::json!({ "ids": [id] })).await);
    let row = &waited["subagents"][0];
    assert_eq!(row["state"], "asking", "{row}");
    assert_eq!(row["files"][0]["filename"], "notes.txt", "{row}");
    assert_eq!(files_in(&runtime, &session).await.len(), 2, "its own file came back once");

    call_tool(&runtime, &session, "reply_subagent", serde_json::json!({
        "id": id, "text": run_python("list_session_files()", false, None), "files": ["other.txt"]
    })).await;
    let waited = json_in(&call_tool(&runtime, &session, "wait_subagents", serde_json::json!({ "ids": [id] })).await);
    let row = &waited["subagents"][0];
    assert_eq!(row["state"], "answered", "{row}");
    assert!(row["result"].as_str().unwrap().contains("other.txt"), "{row}");
    assert!(row.get("files").is_none(), "the question's files are not the answer's: {row}");
    let worker = runtime.deps().storage.get_subagent(&id).await.unwrap().unwrap();
    assert_eq!(files_in(&runtime, &worker.worker_session()).await.len(), 2);

    runtime.shutdown().await.unwrap();
}

fn react(arguments: serde_json::Value, quiet: bool) -> String {
    serde_json::json!({ "tool": "react_to_message", "arguments": arguments, "quiet": quiet }).to_string()
}

/// An agent reacts to its person's messages: live, in history, by name, taken back, and as the
/// whole answer.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_reacts_to_what_its_person_wrote() {
    use vizier_core::schema::{ReactorKind, SessionHistory};
    use vizier_core::transport::SessionFrame;

    let Some((_dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let transport = runtime.transport();
    let session = web_session("reactions");
    let history = || async {
        runtime.deps().storage.list_session_history(session.clone(), None, None, None).await.unwrap()
    };
    let asked = |entries: &[SessionHistory]| -> Vec<SessionHistory> {
        entries.iter().filter(|e| matches!(e.content, SessionHistoryContent::Request(_))).cloned().collect()
    };
    let emojis = |entry: &SessionHistory| entry.reactions.iter().map(|r| r.emoji.clone()).collect::<Vec<_>>();
    let mut events = transport.subscribe_session_events();

    // The message that started the turn, shown before the reply.
    let reply = chat(transport, &session, &react(serde_json::json!({ "emoji": "👀" }), false)).await;
    assert!(reply.contains("\"status\":\"ok\""), "{reply}");
    let first = asked(&history().await)[0].clone();
    assert_eq!(first.reactions.len(), 1);
    assert_eq!((first.reactions[0].kind, first.reactions[0].user_id.as_str()), (ReactorKind::Agent, "plug"));
    let mut live = None;
    while let Ok(event) = events.try_recv() {
        match event.frame {
            SessionFrame::Reactions { history_uid, reactions } => live = Some((history_uid, reactions)),
            SessionFrame::Response(r) if matches!(r.content, VizierResponseContent::Message { .. }) => break,
            _ => {}
        }
    }
    assert_eq!(live, Some((first.uid.clone(), first.reactions.clone())));

    // A reaction and nothing else: one empty reply, no error, and the next turn is an ordinary one.
    // A message is named by its second, so this one is sent in another.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(chat(transport, &session, &react(serde_json::json!({ "emoji": "🎉" }), true)).await, "");
    let entries = history().await;
    assert_eq!(emojis(&asked(&entries)[1]), ["🎉"]);
    let replies = entries.iter().filter(|e| matches!(e.content, SessionHistoryContent::Response(_))).count();
    assert_eq!(replies, 2);

    // An earlier message, by its `sent_at`, taken back.
    let SessionHistoryContent::Request(request) = &first.content else { unreachable!() };
    let back = serde_json::json!({ "emoji": "👀", "remove": true, "sent_at": request.sent_at() });
    let reply = chat(transport, &session, &react(back, false)).await;
    assert!(reply.contains("\"removed\":true"), "{reply}");
    let after = asked(&history().await);
    assert!(after[0].reactions.is_empty());
    assert_eq!(emojis(&after[1]), ["🎉"]);

    // Having taken one back is not an answer: an empty finish fails as it always did.
    let (tx, rx) = transport.reply_channel().await.unwrap();
    let quiet = react(serde_json::json!({ "emoji": "✅", "remove": true }), true);
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::Chat(quiet),
        metadata: serde_json::json!({}),
        ..Default::default()
    };
    transport.send_request(session.clone(), request, Some(tx)).await.unwrap();
    let failed = tokio::time::timeout(TURN_TIMEOUT, async {
        loop {
            match rx.recv_async().await.unwrap().content {
                VizierResponseContent::Error { .. } => return true,
                VizierResponseContent::Message { .. } => return false,
                _ => {}
            }
        }
    });
    assert!(failed.await.unwrap(), "an empty finish with no reaction standing is a failure");

    // Nobody to react to: the tool is not offered.
    let task = VizierSession(
        "plug".into(),
        VizierChannelId::Task("t".into(), vizier_core::time::now()),
        None,
    );
    assert!(!chat(transport, &task, "tools").await.contains("react_to_message"));
}

/// Passes bytes on to dummyplug and keeps what was sent, so a test reads every word a model got.
async fn listening_in(to: &str) -> (String, std::sync::Arc<std::sync::Mutex<Vec<u8>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (host, path) = to.trim_start_matches("http://").split_once('/').unwrap_or((to.trim_start_matches("http://"), ""));
    let host = host.to_string();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/{path}", listener.local_addr().unwrap());
    let heard = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let sent = heard.clone();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let server = tokio::net::TcpStream::connect(&host).await.unwrap();
            let (mut from_client, mut to_client) = client.into_split();
            let (mut from_server, mut to_server) = server.into_split();
            let sent = sent.clone();
            tokio::spawn(async move {
                let mut buffer = vec![0; 1 << 16];
                while let Ok(n @ 1..) = from_client.read(&mut buffer).await {
                    sent.lock().unwrap().extend_from_slice(&buffer[..n]);
                    if to_server.write_all(&buffer[..n]).await.is_err() {
                        break;
                    }
                }
                let _ = to_server.shutdown().await;
            });
            tokio::spawn(async move {
                let _ = tokio::io::copy(&mut from_server, &mut to_client).await;
                let _ = to_client.shutdown().await;
            });
        }
    });
    (url, heard)
}

/// A person's notes reach the agent on their own messages and nobody else's, and are kept nowhere.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_is_told_about_the_one_person_it_answers() {
    use vizier_core::storage::user::ProfilePatch;
    let Some((dummyplug, runtime, _dir)) = detached_harness().await else {
        return;
    };
    let storage = &runtime.deps().storage;
    let transport = runtime.transport();
    let (url, heard) = listening_in(&dummyplug.base_url()).await;
    storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials { base_url: Some(url), ..Default::default() },
        })
        .await
        .unwrap();

    let role = storage.create_role("people", vec![], false).await.unwrap();
    let mut ids = vec![];
    for (username, name, notes) in [("ana", "Ana Owner", "ANA-NOTES"), ("budi", "Budi Visitor", "BUDI-NOTES")] {
        let id = storage.create_user(username, "", &role.role_id).await.unwrap().user_id;
        let patch = ProfilePatch { display_name: Some(Some(name.into())), notes: Some(Some(notes.into())), ..Default::default() };
        storage.change_user_profile(&id, patch).await.unwrap();
        ids.push(id);
    }
    let (ana, budi) = (ids[0].as_str(), ids[1].as_str());
    update_agent(&runtime, "plug", AgentConfig { owner_id: Some(ana.into()), ..agent_config("plug") }).await;
    let session = web_session("who");

    let own = chat_as(transport, &session, "context", Some(ana)).await;
    assert!(own.contains("## Who is writing") && own.contains(r#"- notes: "ANA-NOTES""#), "{own}");

    let visitor = chat_as(transport, &session, "context", Some(budi)).await;
    assert!(visitor.contains(r#"- name: "Budi Visitor""#) && visitor.contains("BUDI-NOTES"), "{visitor}");
    assert!(!visitor.contains("ANA-NOTES"), "the owner's notes reached a visitor: {visitor}");

    let patch = ProfilePatch { notes: Some(Some("NEWER-NOTES".into())), ..Default::default() };
    storage.change_user_profile(budi, patch).await.unwrap();
    let edited = chat_as(transport, &session, "context", Some(budi)).await;
    assert!(edited.contains("NEWER-NOTES") && !edited.contains("BUDI-NOTES"), "{edited}");

    for (what, request) in [
        ("nobody known", VizierRequestContent::Chat("context".into())),
        ("a scheduled run", VizierRequestContent::Unattended("context".into())),
    ] {
        let sender = matches!(request, VizierRequestContent::Unattended(_)).then(|| RequestSender { user_id: ana.into(), limited: false });
        let request = VizierRequest { user: "e2e".into(), content: request, sender, ..Default::default() };
        let told = send(transport, &session, request).await;
        assert!(!told.contains("## Who is writing") && !told.contains("-NOTES"), "{what}: {told}");
    }

    // Budi joins while Ana's turn runs: the model hears who Budi is, and only Ana's notes.
    let shared = web_session("together");
    heard.lock().unwrap().clear();
    let (tx, first) = transport.reply_channel().await.unwrap();
    let from = |id: &str, text: String| VizierRequest {
        user: "e2e".into(),
        content: VizierRequestContent::Chat(text),
        sender: Some(RequestSender { user_id: id.into(), limited: false }),
        ..Default::default()
    };
    transport.send_request(shared.clone(), from(ana, slow_tool(2000)), Some(tx)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    let (tx, joined) = transport.reply_channel().await.unwrap();
    transport.send_request(shared.clone(), from(budi, "me too".into()), Some(tx)).await.unwrap();
    assert_eq!(ending(joined).await, Ending::Steered);
    assert_eq!(ending(first).await, Ending::Reply("**Read mid-turn**:\nme too".into()));
    let said = String::from_utf8_lossy(&heard.lock().unwrap()).into_owned();
    assert!(said.contains("ANA-NOTES") && said.contains("Budi Visitor"), "the turn's model calls were heard");
    assert!(!said.contains("NEWER-NOTES"), "two people's notes met in one turn");

    for conversation in [&session, &shared] {
        // `context` repeats the block in its reply, which is the agent's own words.
        let asked: Vec<_> = history_of(&runtime, conversation)
            .await
            .into_iter()
            .filter(|h| !matches!(h.content, SessionHistoryContent::Response(_)))
            .collect();
        assert!(!format!("{asked:?}").contains("-NOTES"), "notes were stored with the conversation");
    }
    runtime.shutdown().await.unwrap();
}
