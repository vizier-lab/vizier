//! The in-process dummyplug harness (`specs/037-core-extraction/` T008/T015, research R11): one
//! agent on the `dummyplug` provider in a temp workspace, driven through the transport the way
//! a channel drives it, through `VizierRuntime` only (T033), checked against `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`.
//!
//! `dummyplug` is the Node server in the `dummyplug` submodule, reached over HTTP like any
//! OpenAI-compatible provider. The harness starts it on a free port and points the provider's
//! stored `base_url` at it. Without Node or the submodule the test is skipped locally and fails
//! under `CI`.

use std::{
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};

use vizier_core::{
    config::{VizierConfig, provider::ProviderId},
    runtime::{RuntimeEvent, RuntimeExit, RuntimeOptions, SubsystemState, VizierRuntime},
    schema::{
        AgentCommand, AgentConfig, AgentToolsConfig, AgentCommandResult, SessionHistoryContent, VizierChannelId, VizierRequest,
        VizierRequestContent, VizierResponseContent, VizierSession,
        provider::{ProviderCredentials, ProviderEntry},
    },
    storage::{
        history::HistoryStorage, project::ProjectStorage, provider::ProviderStorage,
        user::UserStorage,
    },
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
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let child = Command::new("node")
            .arg(&server)
            .env("DUMMYPLUG_HOST", "127.0.0.1")
            .env("DUMMYPLUG_PORT", port.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start the dummyplug server");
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
        dream_enabled: false,
        dream_schedule: None,
        dream_provider: None,
        dream_model: None,
        avatar_url: None,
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
    let (tx, rx) = transport.reply_channel().await.expect("open a reply stream");
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "e2e".into(),
        content: VizierRequestContent::Chat(text.into()),
        metadata: serde_json::json!({}),
        ..Default::default()
    };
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
    for name in ["think", "execute_python", "list_tool_functions", "describe_tool_function"] {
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

    // One engine per workspace: a second start is refused while this one runs (R14).
    let second = VizierRuntime::start(RuntimeOptions {
        config,
        ..Default::default()
    }).await;
    let error = second.err().expect("a second runtime on the same workspace is refused");
    assert!(error.to_string().contains("already in use"), "{error}");

    // A subsystem that stops is reported, and the process keeps running (SC-008).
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

/// Spec 040: the workspace shell is offered in a project session, runs a command in the project
/// folder, and is absent from an ordinary conversation.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_session_can_run_the_workspace_shell() {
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

    let role = runtime
        .deps()
        .storage
        .create_role(
            "projects",
            vec!["all_agents:view".into(), "all_agents:projects".into()],
            false,
        )
        .await
        .unwrap();
    runtime
        .deps()
        .storage
        .create_user("e2e", "", &role.role_id)
        .await
        .unwrap();

    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("AGENTS.md"), "Always answer in French.").unwrap();
    std::fs::write(folder.path().join("main.rs"), "fn greet() {}\nfn main() { greet(); }\n").unwrap();
    let project = vizier_core::schema::Project {
        id: "p3xY9aQ2mZ".into(),
        agent_id: "plug".into(),
        name: "alpha".into(),
        folder: std::fs::canonicalize(folder.path()).unwrap(),
        owner_id: "u-e2e".into(),
        shell_enabled: true,
        lsp_enabled: false,
        created_at: 0,
        removed_at: None,
    };
    runtime.deps().storage.open_project(project).await.unwrap();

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
    let transport = runtime.transport();

    let project_session = VizierSession(
        "plug".into(),
        VizierChannelId::Project("e2e".into(), "p3xY9aQ2mZ".into()),
        Some("project-1".into()),
    );
    // The shell is a Build-mode tool; a new project chat starts in Plan (spec 041 FR-009).
    runtime
        .deps()
        .storage
        .set_project_chat_mode(
            "plug",
            &project_session.1.to_slug(),
            "project-1",
            vizier_core::schema::ProjectMode::Build,
        )
        .await
        .unwrap();
    let list = chat(
        transport,
        &project_session,
        r#"{"tool":"list_tool_functions","arguments":{"category":"coding"}}"#,
    )
    .await;
    assert!(list.contains("workspace_shell"), "project shell is listed under coding: {list}");

    let outcome = chat(
        transport,
        &project_session,
        r#"{"tool":"execute_python","arguments":{"intent":"run echo in the project folder","code":"print(workspace_shell(command='echo hello'))"}}"#,
    )
    .await;
    assert!(outcome.contains("hello"), "the command output comes back: {outcome}");
    assert!(outcome.contains("exit_code"), "the result carries the exit code: {outcome}");

    // The coding tools read and edit through the same code-mode bridge, with the stale-read
    // guard making the edit legal only after the read (spec 041 US1, quickstart §3).
    let outcome = chat(
        transport,
        &project_session,
        r#"{"tool":"execute_python","arguments":{"intent":"rename greet","code":"print(read_file(path='main.rs'))\nprint(edit_file(path='main.rs', old_text='greet', new_text='hello'))"}}"#,
    )
    .await;
    assert!(outcome.contains("stale_read") || outcome.contains("edit_ambiguous"), "an unread or ambiguous edit is refused: {outcome}");
    let outcome = chat(
        transport,
        &project_session,
        r#"{"tool":"execute_python","arguments":{"intent":"rename greet everywhere","code":"print(read_file(path='main.rs'))\nprint(edit_file(path='main.rs', old_text='greet', new_text='hello', replace_all=True))"}}"#,
    )
    .await;
    assert!(outcome.contains("replacements"), "the edit applies after a read: {outcome}");
    assert_eq!(
        std::fs::read_to_string(folder.path().join("main.rs")).unwrap(),
        "fn hello() {}\nfn main() { hello(); }\n"
    );

    // An ordinary conversation has neither the tool nor the project section.
    let ordinary = VizierSession(
        "plug".into(),
        VizierChannelId::HTTP("e2e".into(), "harness".into()),
        Some("plain-1".into()),
    );
    let list = chat(
        transport,
        &ordinary,
        r#"{"tool":"list_tool_functions","arguments":{"category":"coding"}}"#,
    )
    .await;
    assert!(!list.contains("workspace_shell"), "ordinary turn has no project shell: {list}");

    runtime.shutdown().await.unwrap();
}

/// Spec 054 (quickstart §1 and §3): a project chat is offered the `lsp_*` tools, an edit's result
/// says whether the code still holds together, and switching the feature off takes all of it away.
/// The server is the `fake_lsp` example, set as the project's override, so nothing needs installing.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_edit_learns_what_it_broke_from_a_language_server() {
    use vizier_core::schema::ServerOverride;

    let Some(dummyplug) = Dummyplug::start() else {
        return;
    };
    dummyplug.ready().await;

    let fake = {
        let exe = std::env::current_exe().unwrap();
        let names: &[&str] =
            if cfg!(windows) { &["fake_lsp.exe", "fake_lsp"] } else { &["fake_lsp"] };
        // `target/debug/deps/` on an older cargo, `target/debug/build/<package>/<hash>/` on a
        // newer one: look in every ancestor.
        exe.ancestors()
            .skip(1)
            .flat_map(|dir| names.iter().map(move |name| dir.join("examples").join(name)))
            .find(|candidate| candidate.is_file())
            .unwrap_or_else(|| exe.parent().unwrap().parent().unwrap().join("examples").join("fake_lsp"))
    };
    assert!(fake.exists(), "build the fixture first: cargo build -p vizier-core --example fake_lsp");

    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    let storage = &runtime.deps().storage;
    storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(dummyplug.base_url()),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    let role = storage
        .create_role("projects", vec!["all_agents:view".into(), "all_agents:projects".into()], false)
        .await
        .unwrap();
    storage.create_user("e2e", "", &role.role_id).await.unwrap();

    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join("src")).unwrap();
    std::fs::write(folder.path().join("src/lib.rs"), "pub fn greet() -> u32 { 1 }\n").unwrap();
    storage
        .open_project(vizier_core::schema::Project {
            id: "p3xY9aQ2mZ".into(),
            agent_id: "plug".into(),
            name: "alpha".into(),
            folder: std::fs::canonicalize(folder.path()).unwrap(),
            owner_id: "u-e2e".into(),
            shell_enabled: true,
            lsp_enabled: true,
            created_at: 0,
            removed_at: None,
        })
        .await
        .unwrap();
    storage
        .set_lsp_override(
            "p3xY9aQ2mZ",
            "rust",
            &ServerOverride {
                command: fake.to_string_lossy().into_owned(),
                args: vec!["--script".into(), "diagnostics".into()],
                env: Default::default(),
            },
            "u-e2e",
            0,
        )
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
    let transport = runtime.transport();
    let session = VizierSession(
        "plug".into(),
        VizierChannelId::Project("e2e".into(), "p3xY9aQ2mZ".into()),
        Some("project-1".into()),
    );
    storage
        .set_project_chat_mode(
            "plug",
            &session.1.to_slug(),
            "project-1",
            vizier_core::schema::ProjectMode::Build,
        )
        .await
        .unwrap();

    // §1: the five tools are listed, and the state line reads on.
    let list = chat(transport, &session, r#"{"tool":"list_tool_functions","arguments":{"category":"coding"}}"#).await;
    for name in ["lsp_diagnostics", "lsp_definition", "lsp_references", "lsp_hover", "lsp_symbols"] {
        assert!(list.contains(name), "{name} is listed under coding: {list}");
    }
    let context = chat(transport, &session, "context").await;
    assert!(context.contains("Language servers: on."), "the state line is in the context: {context}");

    // §3: reading the file starts the server in the background; once it is ready the edit's own
    // result carries what it broke.
    chat(
        transport,
        &session,
        r#"{"tool":"execute_python","arguments":{"intent":"read","code":"print(read_file(path='src/lib.rs')['total_lines'])"}}"#,
    )
    .await;
    let began = std::time::Instant::now();
    loop {
        let ready = runtime.deps().lsp.status("p3xY9aQ2mZ").iter().any(|s| s.state == "ready");
        if ready {
            break;
        }
        assert!(began.elapsed() < Duration::from_secs(20), "the server never became ready");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let broken = chat(
        transport,
        &session,
        r#"{"tool":"execute_python","arguments":{"intent":"break it","code":"r = edit_file(path='src/lib.rs', old_text='{ 1 }', new_text='{ ERROR }')\nprint(r['diagnostics']['status'], r['diagnostics']['errors'], r['diagnostics']['items'][0]['message'], r['diagnostics']['items'][0]['path'], r['diagnostics']['items'][0]['line'])"}}"#,
    )
    .await;
    assert!(broken.contains("current 1 found ERROR src/lib.rs 1"), "the edit reports its error: {broken}");

    let fixed = chat(
        transport,
        &session,
        r#"{"tool":"execute_python","arguments":{"intent":"fix it","code":"r = edit_file(path='src/lib.rs', old_text='{ ERROR }', new_text='{ 2 }')\nprint(r['diagnostics']['status'], r['diagnostics']['errors'])"}}"#,
    )
    .await;
    assert!(fixed.contains("current 0"), "reverting reports no errors: {fixed}");

    // A question by meaning, in the same chat.
    let hover = chat(
        transport,
        &session,
        r#"{"tool":"execute_python","arguments":{"intent":"hover","code":"print(lsp_hover(path='src/lib.rs', line=1, symbol='greet')['signature'])"}}"#,
    )
    .await;
    assert!(hover.contains("fn resolve()"), "hover answers: {hover}");

    // An ordinary conversation has none of it.
    let ordinary = VizierSession(
        "plug".into(),
        VizierChannelId::HTTP("e2e".into(), "harness".into()),
        Some("plain-1".into()),
    );
    let list = chat(transport, &ordinary, r#"{"tool":"list_tool_functions","arguments":{"category":"coding"}}"#).await;
    assert!(!list.contains("lsp_definition"), "ordinary turn has no lsp tools: {list}");

    // Off: the tools go, the edit still works and carries no diagnostics, and nothing keeps running.
    storage.set_project_lsp("p3xY9aQ2mZ", false).await.unwrap();
    runtime.deps().lsp.close_project("p3xY9aQ2mZ").await;
    assert!(runtime.deps().lsp.status("p3xY9aQ2mZ").is_empty());
    let list = chat(transport, &session, r#"{"tool":"list_tool_functions","arguments":{"category":"coding"}}"#).await;
    assert!(!list.contains("lsp_definition"), "off removes the tools: {list}");
    let off = chat(
        transport,
        &session,
        r#"{"tool":"execute_python","arguments":{"intent":"edit while off","code":"r = edit_file(path='src/lib.rs', old_text='{ 2 }', new_text='{ 3 }')\nprint('diagnostics' in r, r['replacements'])"}}"#,
    )
    .await;
    assert!(off.contains("False 1"), "an edit while off succeeds without diagnostics: {off}");
    let context = chat(transport, &session, "context").await;
    assert!(context.contains("Language servers: off."), "the state line follows the switch: {context}");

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

/// A running runtime with one dummyplug agent `plug` that has a local shell.
async fn detached_harness() -> Option<(Dummyplug, VizierRuntime, tempfile::TempDir)> {
    let dummyplug = Dummyplug::start()?;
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
    match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }
    // The Shell addon, as a person adds it on the agent's Addons page.
    let shell = dir.path().join("shell");
    std::fs::create_dir_all(&shell).unwrap();
    vizier_core::integrations::service::seed_with_settings(
        runtime.deps(),
        "plug",
        None,
        vizier_core::integrations::kinds::shell::ID,
        vizier_core::integrations::kinds::shell::DEFAULT_NAME,
        serde_json::json!({ "path": shell.to_string_lossy() }),
    )
    .await
    .unwrap();
    // The agent recomposes its tools for its next turn once it hears of the change.
    tokio::time::sleep(Duration::from_millis(500)).await;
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

/// The `- <call_id> <record> <size>` lines of a dummyplug `pruned` reply (§7).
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
/// which a test sends a second message while the turn is busy (contracts/dummyplug-steer.md).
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
/// the message exactly once (FR-003, SC-002). An in-process agent update is not used here: a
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

// --- Consultations (spec 064) ------------------------------------------------------------------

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
/// nobody, so `e2e` may consult `beta` and not `gamma` (spec 064 FR-010).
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

/// Quickstart §2.2 and §2.3 (spec 064 US6): aborting the asking turn does not stop its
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

/// Quickstart §7.1 (spec 064 FR-022): deleting the asking conversation removes its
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

/// A worker's turn survives its agent being updated (spec 059 FR-017a). Found by spec 064: the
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

/// Quickstart steps 1–6 (spec 065): indexing at start, then an image, speech, a transcription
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

/// Spec 067 quickstart §2: a wake starts a turn in another conversation of the same agent, the
/// work happens there with that conversation's history in view, and the answer lands there.
#[tokio::test(flavor = "multi_thread")]
async fn a_wake_starts_a_turn_in_another_conversation() {
    let Some((_dummyplug, runtime, _dir)) = consultation_harness().await else { return };

    let caller = web_session("caller");
    let target = web_session("work");

    let instruction = answer_with("the work is done", 0);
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


/// One dream extraction turn over `source`, carrying `text` as the dream's prompt.
async fn dream(transport: &VizierTransport, source: &VizierSession, text: &str) -> String {
    let session = VizierSession(
        source.0.clone(),
        VizierChannelId::Dream(
            Box::new(source.clone()),
            vizier_core::schema::DreamStage::Extraction,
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
        &run_python("print(current_time()['status'])\nprint(len(read_dream_journal()['entries']))", false, None),
    )
    .await;
    assert!(allowed.starts_with("**Tool result** (`execute_python`)"), "{allowed}");
    assert!(allowed.contains(r#""ok":true"#), "{allowed}");
    // The earlier `tools` dream already wrote one journal entry.
    assert!(allowed.contains(r#""stdout":"ok\n1\n""#), "{allowed}");
    assert!(allowed.contains(r#""name":"read_dream_journal","ok":true"#), "{allowed}");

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
    storage::memory::MemoryStorage as _,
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

// --- Agent apps (spec 071) ---------------------------------------------------------------------

#[cfg(feature = "subapp")]
mod apps {
    use super::*;
    use vizier_core::{
        apps::Apps,
        storage::app::{AppRecord, AppStorage},
    };

    /// An apps-enabled runtime with the person `ana` and two dummyplug agents of theirs, `plug`
    /// (with a shell) and `scout`.
    async fn harness() -> Option<(Dummyplug, VizierRuntime, tempfile::TempDir, String)> {
        let dummyplug = Dummyplug::start()?;
        dummyplug.ready().await;
        let dir = tempfile::tempdir().unwrap();
        let runtime = VizierRuntime::start(RuntimeOptions {
            config: VizierConfig::with_workspace(dir.path().to_path_buf()),
            apps: true,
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
        let storage = runtime.deps().storage.clone();
        let role = storage.create_role("system", vec![], true).await.unwrap();
        let ana = storage.create_user("ana", "", &role.role_id).await.unwrap();
        create_agent(&runtime, "plug", Some(&ana.user_id)).await;
        create_agent(&runtime, "scout", Some(&ana.user_id)).await;
        let shell = dir.path().join("shell");
        std::fs::create_dir_all(&shell).unwrap();
        vizier_core::integrations::service::seed_with_settings(
            runtime.deps(),
            "plug",
            None,
            vizier_core::integrations::kinds::shell::ID,
            vizier_core::integrations::kinds::shell::DEFAULT_NAME,
            serde_json::json!({ "path": shell.to_string_lossy() }),
        )
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        Some((dummyplug, runtime, dir, ana.user_id))
    }

    fn apps_of(runtime: &VizierRuntime) -> Apps {
        runtime.deps().apps.clone().expect("apps are on")
    }

    async fn draft(runtime: &VizierRuntime, owner: &str) -> AppRecord {
        apps_of(runtime)
            .create_draft(owner, Some("plug"), "Habits", None)
            .await
            .unwrap()
    }

    fn app_session(agent: &str, app: &str, topic: &str) -> VizierSession {
        VizierSession(
            agent.into(),
            VizierChannelId::App("ana".into(), app.into()),
            Some(topic.into()),
        )
    }

    fn task_session(agent: &str) -> VizierSession {
        VizierSession(
            agent.into(),
            VizierChannelId::Task("daily".into(), vizier_core::time::now()),
            None,
        )
    }

    /// Run `code` in a script of the conversation and return the echoed report.
    async fn script_in(runtime: &VizierRuntime, session: &VizierSession, code: &str) -> String {
        chat(runtime.transport(), session, &run_python(code, false, None)).await
    }

    async fn list_category(runtime: &VizierRuntime, session: &VizierSession, category: &str) -> String {
        let request = serde_json::json!({
            "tool": "list_tool_functions", "arguments": { "category": category }
        });
        chat(runtime.transport(), session, &request.to_string()).await
    }

    const PAGE: &str = "<h1 id=t>Habits</h1><button id=b>Add</button>";
    const HABIT: &str = "CREATE TABLE habit (id INTEGER PRIMARY KEY, name TEXT NOT NULL)";

    fn first_version() -> String {
        format!(
            "print(app_edit(base_version=0, page={PAGE:?}, name='Habits', icon='square-check', \
             manifest={{'migrations': {{'append': [{HABIT:?}]}}}}))"
        )
    }

    const ADD_ROW: &str =
        "app_query(sql=\"insert into habit(name) values ('Read')\", mode='write')";

    /// quickstart §1: a draft's conversation offers the app tools and says it is a draft; the
    /// first version names it; an ordinary chat gets none of it.
    #[tokio::test(flavor = "multi_thread")]
    async fn apps_create() {
        let Some((_dummyplug, runtime, _dir, ana)) = harness().await else { return };
        let app = draft(&runtime, &ana).await;
        let session = app_session("plug", &app.id, &app.last_topic);

        let context = chat(runtime.transport(), &session, "context").await;
        assert!(context.contains("## App state"), "{context}");
        assert!(context.contains("draft: no version yet"), "{context}");
        let listed = list_category(&runtime, &session, "apps").await;
        for name in ["app_edit", "app_read", "app_query", "app_functions"] {
            assert!(listed.contains(name), "{name} in {listed}");
        }

        // A first version needs a page; the person has named the app already.
        let bare = script_in(&runtime, &session, "print(app_edit(base_version=0))").await;
        assert!(bare.contains("invalid") && bare.contains("page_required"), "{bare}");

        let saved = script_in(&runtime, &session, &first_version()).await;
        assert!(saved.contains("saved") && saved.contains("migrations_applied"), "{saved}");
        let stored = runtime.deps().storage.get_app(&app.id).await.unwrap().unwrap();
        assert_eq!((stored.current_version, stored.name.as_str()), (1, "Habits"), "{saved}");
        assert_eq!(stored.icon.as_deref(), Some("square-check"));
        assert_eq!(apps_of(&runtime).page(&app.id, 1).await.unwrap().as_deref(), Some(PAGE));

        let ordinary = script_in(&runtime, &web_session("ordinary"), "app_query(sql='select 1')").await;
        assert!(ordinary.contains("NameError"), "{ordinary}");

        runtime.shutdown().await.unwrap();
    }

    /// quickstart §3 and §3a: edits, stale bases, migrations that fail or append, rolling back
    /// without touching data, reading and the guide, and no app tools anywhere else.
    #[tokio::test(flavor = "multi_thread")]
    async fn apps_change() {
        let Some((_dummyplug, runtime, _dir, ana)) = harness().await else { return };
        let app = draft(&runtime, &ana).await;
        let session = app_session("plug", &app.id, &app.last_topic);
        script_in(&runtime, &session, &first_version()).await;
        script_in(&runtime, &session, ADD_ROW).await;
        let version = |runtime: &VizierRuntime| {
            let storage = runtime.deps().storage.clone();
            let id = app.id.clone();
            async move {
                let app = storage.get_app(&id).await.unwrap().unwrap();
                (app.current_version, app.latest_version)
            }
        };

        let edit = "print(app_edit(base_version=1, edits=[{'find': 'Habits</h1>', 'replace': 'My habits</h1>'}]))";
        let saved = script_in(&runtime, &session, edit).await;
        assert!(saved.contains("unverified"), "no tab checked it: {saved}");
        assert_eq!(version(&runtime).await, (2, 2), "{saved}");
        let stale = script_in(&runtime, &session, edit).await;
        assert!(stale.contains("stale_base"), "{stale}");

        let append = "print(app_edit(base_version=2, manifest={'migrations': {'append': ['ALTER TABLE habit ADD COLUMN optional_sunday INTEGER NOT NULL DEFAULT 0']}}))";
        let appended = script_in(&runtime, &session, append).await;
        assert_eq!(version(&runtime).await, (3, 3), "{appended}");
        let failing = "print(app_edit(base_version=3, manifest={'migrations': {'append': ['CREATE TABLE habit (x)']}}))";
        let failed = script_in(&runtime, &session, failing).await;
        assert!(failed.contains("migration_failed"), "{failed}");
        assert_eq!(version(&runtime).await, (3, 3));

        // Rolling back keeps the data and the column.
        assert!(apps_of(&runtime).run_version(&app.id, 1).await.unwrap());
        let count = script_in(
            &runtime,
            &session,
            "print('rows', app_query(sql='select count(*), count(optional_sunday) from habit')['rows'])",
        )
        .await;
        assert!(count.contains("rows [[1, 1]]"), "{count}");
        // A change made after the roll back still builds on the latest version (FR-015).
        let latest = script_in(&runtime, &session, "print(app_read(part='page')['page'])").await;
        assert!(latest.contains("My habits"), "reading defaults to the latest: {latest}");
        let behind = script_in(
            &runtime,
            &session,
            "print(app_edit(base_version=1, edits=[{'find': 'Add', 'replace': 'New'}]))",
        )
        .await;
        assert!(behind.contains("stale_base"), "{behind}");
        let after = script_in(
            &runtime,
            &session,
            "print(app_edit(base_version=3, edits=[{'find': 'Add', 'replace': 'New'}]))",
        )
        .await;
        assert_eq!(version(&runtime).await, (4, 4), "{after}");
        let page = apps_of(&runtime).page(&app.id, 4).await.unwrap().unwrap();
        assert!(page.contains("My habits</h1>") && page.contains(">New</button>"), "{page}");

        let read = script_in(&runtime, &session, "print(app_read(version=3, diff_from=1)['diff'])").await;
        assert!(read.contains("My habits") && read.contains("optional_sunday"), "{read}");
        let guide = chat(
            runtime.transport(),
            &session,
            r#"{"tool":"describe_tool_function","arguments":{"name":"app_edit"}}"#,
        )
        .await;
        assert!(guide.contains("# app_edit guide"), "{guide}");

        // The kit's element guides are offered; drawing a page in the reply is not.
        let ui = list_category(&runtime, &session, "ui").await;
        assert!(ui.contains("ui_describe_elements") && ui.contains("ui_examples"), "{ui}");
        let drawn = script_in(&runtime, &session, "ui_render(title='x', html='<p>x</p>')").await;
        assert!(drawn.contains("NameError"), "{drawn}");

        // Nowhere else: not in a dream of this agent, not in a scheduled run.
        let dreamt = dream(runtime.transport(), &session, &run_python("print(app_read())", false, None)).await;
        assert!(dreamt.contains("NameError"), "{dreamt}");
        let scheduled = script_in(&runtime, &task_session("plug"), "print(app_read())").await;
        assert!(scheduled.contains("NameError"), "{scheduled}");
        // Another agent in the app's own channel gets no app tools either.
        let other = app_session("scout", &app.id, &app.last_topic);
        let foreign = script_in(&runtime, &other, "print(app_read())").await;
        assert!(foreign.contains("NameError"), "{foreign}");

        runtime.shutdown().await.unwrap();
    }

    /// quickstart §3b and §3c: two conversations share the data, the driver's own background
    /// work wakes one and has the app there, another agent may not, and a reply notifies the
    /// owner with a link to the conversation.
    #[tokio::test(flavor = "multi_thread")]
    async fn apps_conversations_and_wake() {
        use vizier_core::{auth::AuthMethod, service::Services};
        let Some((_dummyplug, runtime, _dir, ana)) = harness().await else { return };
        let app = draft(&runtime, &ana).await;
        let first = app_session("plug", &app.id, &app.last_topic);
        script_in(&runtime, &first, &first_version()).await;
        script_in(&runtime, &first, ADD_ROW).await;
        let second = app_session("plug", &app.id, "second0001");
        let count = script_in(
            &runtime,
            &second,
            "print('rows', app_query(sql='select count(*) from habit')['rows'])",
        )
        .await;
        assert!(count.contains("rows [[1]]"), "{count}");

        // A file the app's page added and then sent is one file of the conversation.
        {
            use vizier_core::{
                schema::{VizierAttachment, VizierAttachmentContent},
                storage::session_file::SessionFileStorage,
            };
            let upload = apps_of(&runtime)
                .add_upload(&second, "a.csv", b"a,b\n".to_vec())
                .await
                .unwrap();
            let (tx, rx) = runtime.transport().reply_channel().await.unwrap();
            let request = VizierRequest {
                timestamp: vizier_core::time::now(),
                user: "ana".into(),
                content: VizierRequestContent::Chat("context".into()),
                metadata: serde_json::json!({}),
                attachments: vec![VizierAttachment {
                    content: VizierAttachmentContent::Local(format!(
                        "/api/v1/files/{}",
                        upload.file_id
                    )),
                    filename: upload.filename.clone(),
                }],
                ..Default::default()
            };
            runtime.transport().send_request(second.clone(), request, Some(tx)).await.unwrap();
            while let Ok(response) = rx.recv_async().await {
                if matches!(response.content, VizierResponseContent::Message { .. }) {
                    break;
                }
            }
            let files = runtime.deps().storage.list_session_files(&second).await.unwrap();
            let names: Vec<&str> = files.iter().map(|file| file.filename.as_str()).collect();
            assert_eq!(names, ["a.csv"]);
        }

        let wake = format!(
            "print(wake_session(target='app__ana__{}', topic_id='second0001', instruction='context', wait=True))",
            app.id
        );
        let woke = script_in(&runtime, &task_session("plug"), &wake).await;
        assert!(woke.contains("## App state"), "{woke}");

        let refused = script_in(&runtime, &task_session("scout"), &wake).await;
        assert!(refused.contains("not_wakeable"), "{refused}");

        let services = Services::new(runtime.deps().clone());
        let principal = services.principal_for(&ana, AuthMethod::Jwt).await.unwrap();
        let expected = format!("/apps/{}/second0001", app.id);
        eventually(10, || async {
            let page = vizier_core::service::notifications::list(&services, &principal, None, None, None)
                .await
                .unwrap();
            page.items.iter().any(|item| {
                item.href == expected
                    && item.title.as_deref().is_some_and(|t| t.starts_with("Habits · "))
            })
        })
        .await;

        runtime.shutdown().await.unwrap();
    }

    /// quickstart §3d: a locked app offers no `app_edit`, keeps everything else, and refuses a
    /// save from a turn that began before the lock.
    #[tokio::test(flavor = "multi_thread")]
    async fn apps_lock() {
        let Some((_dummyplug, runtime, _dir, ana)) = harness().await else { return };
        let app = draft(&runtime, &ana).await;
        let session = app_session("plug", &app.id, &app.last_topic);
        script_in(&runtime, &session, &first_version()).await;

        // Locked while a turn that started unlocked is still working.
        let late = "shell_exec(commands='sleep 3')\nprint(app_edit(base_version=1, edits=[{'find': 'Add', 'replace': 'New'}]))";
        let running = {
            let transport = runtime.transport().clone();
            let session = session.clone();
            tokio::spawn(async move { chat(&transport, &session, &run_python(late, false, None)).await })
        };
        tokio::time::sleep(Duration::from_millis(1500)).await;
        apps_of(&runtime).set_lock(&app.id, true).await.unwrap();
        let late = running.await.unwrap();
        assert!(late.contains("'status': 'locked'"), "{late}");
        let stored = runtime.deps().storage.get_app(&app.id).await.unwrap().unwrap();
        assert_eq!(stored.latest_version, 1);

        let listed = list_category(&runtime, &session, "apps").await;
        assert!(!listed.contains("app_edit") && listed.contains("app_read"), "{listed}");
        let context = chat(runtime.transport(), &session, "context").await;
        assert!(context.contains("## App state") && context.contains("locked:"), "{context}");
        let absent = script_in(&runtime, &session, "app_edit(base_version=1, name='x')").await;
        assert!(absent.contains("NameError"), "{absent}");
        let works = script_in(
            &runtime,
            &session,
            "print('read', app_read(part='page')['status'], app_query(sql='select 1')['rows'], app_functions())",
        )
        .await;
        assert!(works.contains("read ok [[1]]"), "{works}");

        runtime.shutdown().await.unwrap();
    }
}

/// Spec 071 Story 6: an app's function runs from the page with no turn, its schedules run with
/// nothing open, a failing one tells the owner once per episode, and the driver sees both.
#[cfg(feature = "subapp")]
#[tokio::test(flavor = "multi_thread")]
async fn apps_functions_and_schedules() {
    use vizier_core::{
        apps::database::QueryMode,
        schema::{AppCall, AppCallOutcome, AppCaller, NotificationCategory},
        storage::{app::AppStorage, notification::NotificationStorage},
    };

    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        apps: true,
        ..Default::default()
    })
    .await
    .unwrap();
    let deps = runtime.deps();
    deps.storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(dummyplug.base_url()),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    let role = deps
        .storage
        .create_role("owner", vec!["owned_agents:view".into()], false)
        .await
        .unwrap();
    let person = deps.storage.create_user("e2e", "", &role.role_id).await.unwrap();
    create_agent(&runtime, "plug", Some(&person.user_id)).await;
    let apps = deps.apps.clone().unwrap();
    let app = apps
        .create_draft(&person.user_id, Some("plug"), "Tracker", None)
        .await
        .unwrap();
    let session = VizierSession(
        "plug".into(),
        VizierChannelId::App("e2e".into(), app.id.clone()),
        Some(app.last_topic.clone()),
    );

    let build = r#"
app_edit(base_version=0, name="Tracker", icon="list", page="<p>log</p>", manifest={
    "migrations": {"append": ["CREATE TABLE log (id INTEGER PRIMARY KEY, what TEXT)"]},
    "functions": {"upsert": [
        {"name": "stamp", "description": "Write a line.",
         "script": "app_query(sql='INSERT INTO log(what) VALUES (?)', params=['tick'], mode='write')\n'done'"},
        {"name": "broken", "description": "Always fails.", "script": "raise ValueError('nope')"},
    ]},
    "page_callable": {"add": ["stamp"]},
    "schedules": {"upsert": [
        {"name": "ticker", "cron": "* * * * *", "run": "stamp"},
        {"name": "failing", "cron": "* * * * *", "run": "broken"},
        {"name": "daily", "cron": "* * * * *", "ask": "say hello"},
    ]},
})
"#;
    let reply = chat(runtime.transport(), &session, &run_python(build, false, None)).await;
    assert!(reply.contains("saved"), "{reply}");
    let before = history_of(&runtime, &session).await.len();
    let rows = || async {
        apps.query(
            &app.id,
            "SELECT COUNT(*) FROM log".into(),
            vec![],
            QueryMode::Read,
            vizier_core::apps::limits::PAGE_QUERY,
        )
        .await
        .unwrap()
        .unwrap()
        .rows[0][0]
            .as_i64()
            .unwrap()
    };

    // From the page: no turn, one row.
    let call = |function: &str| AppCall {
        app_id: app.id.clone(),
        version: 1,
        function: function.into(),
        input: serde_json::json!({}),
        caller: AppCaller::Page { user_id: person.user_id.clone() },
        deadline_ms: 30_000,
    };
    let outcome = deps.agents.app_function("plug", call("stamp")).await.unwrap();
    assert_eq!(outcome, AppCallOutcome::Ok { output: "done".into() });
    assert_eq!(rows().await, 1);
    assert_eq!(history_of(&runtime, &session).await.len(), before, "a page call is not a turn");
    let outcome = deps.agents.app_function("plug", call("broken")).await.unwrap();
    assert!(matches!(outcome, AppCallOutcome::Failed { .. }), "{outcome:?}");
    let outcome = deps.agents.app_function("plug", call("absent")).await.unwrap();
    assert!(matches!(outcome, AppCallOutcome::Refused { .. }), "{outcome:?}");

    // Three minutes of schedules, with nothing open.
    let start = vizier_core::time::now();
    for minute in 1..=3 {
        vizier_core::apps::schedules::tick(deps, start + chrono::Duration::minutes(minute)).await;
        eventually(60, || async {
            let mut done = 0;
            for name in ["ticker", "failing", "daily"] {
                let runs = deps.storage.list_app_runs(&app.id, name, 10).await.unwrap();
                done += runs
                    .iter()
                    .filter(|run| run.finished_at.is_some())
                    .count();
            }
            done == 3 * minute as usize
        })
        .await;
    }
    assert_eq!(rows().await, 4, "the run schedule wrote each minute");
    let states = |name: &'static str| {
        let (deps, id) = (deps.clone(), app.id.clone());
        async move {
            deps.storage
                .list_app_runs(&id, name, 10)
                .await
                .unwrap()
                .into_iter()
                .map(|run| (run.state.as_str(), run.reason))
                .collect::<Vec<_>>()
        }
    };
    assert!(states("ticker").await.iter().all(|(state, _)| *state == "ok"));
    assert!(states("failing").await.iter().all(|(state, _)| *state == "failed"));
    let daily = states("daily").await;
    assert!(daily.iter().all(|(state, _)| *state == "ok"), "{daily:?}");
    let scheduled = VizierSession(
        "plug".into(),
        VizierChannelId::App("e2e".into(), app.id.clone()),
        Some("sched-daily".into()),
    );
    let asked = history_of(&runtime, &scheduled)
        .await
        .iter()
        .filter(|h| {
            matches!(&h.content, SessionHistoryContent::Request(r)
                if matches!(r.content, VizierRequestContent::AppScheduled(_)))
        })
        .count();
    assert_eq!(asked, 3, "each ask posts into the schedule's own conversation");

    let failures = || async {
        deps.storage
            .list_notifications(
                &person.user_id,
                &["plug".into()],
                vizier_core::schema::NotificationFilter::All,
                None,
                50,
            )
            .await
            .unwrap()
            .into_iter()
            .filter(|row| row.category == NotificationCategory::AppScheduleFailed)
            .count()
    };
    eventually(10, || async { failures().await >= 1 }).await;
    assert_eq!(failures().await, 1, "one notification for the whole episode");

    let reply = chat(
        runtime.transport(),
        &session,
        &run_python("print(app_schedules(name='failing'))", false, None),
    )
    .await;
    assert!(reply.contains("'failures': 3") || reply.contains("\\'failures\\': 3"), "{reply}");
    let reply = chat(
        runtime.transport(),
        &session,
        &run_python("print(app_set_badge(count=3))", false, None),
    )
    .await;
    assert!(reply.contains("ok"), "{reply}");
    assert_eq!(deps.storage.get_app(&app.id).await.unwrap().unwrap().badge, Some(3));

    // Every model call here was the app's work, in the chat or on its schedule (FR-035). Usage
    // is written off the call's path, so wait for the schedules' rows.
    let place = format!("app:{}", app.id);
    let counted = |sql: &'static str| {
        let conn = deps.sql.lock().unwrap();
        conn.query_row(sql, [place.clone()], |row| row.get::<_, i64>(0)).unwrap()
    };
    const APP: &str = "SELECT COUNT(*) FROM usage_event WHERE activity = 'app' AND place = ?1";
    const SCHEDULED: &str = "SELECT COUNT(*) FROM usage_event \
        WHERE activity = 'app' AND place = ?1 AND topic = 'sched-daily'";
    const ELSEWHERE: &str = "SELECT COUNT(*) FROM usage_event \
        WHERE agent_id = 'plug' AND (activity <> 'app' OR place <> ?1) AND activity <> 'indexing'";
    eventually(10, || async { counted(SCHEDULED) >= 3 }).await;
    assert!(counted(APP) > counted(SCHEDULED), "the chat's turns too");
    assert_eq!(counted(ELSEWHERE), 0);

    // With no driver a due schedule is recorded as skipped, and tells nobody (quickstart §5).
    assert!(apps.set_driver(&app.id, None).await.unwrap());
    vizier_core::apps::schedules::tick(deps, start + chrono::Duration::minutes(4)).await;
    eventually(10, || async {
        let latest = states("ticker").await.into_iter().next();
        latest == Some(("skipped", Some("no_driver".to_string())))
    })
    .await;
    assert_eq!(rows().await, 4, "nothing ran");
    assert_eq!(failures().await, 1);
}
