//! Triggers end to end: one dummyplug agent, a webhook trigger
//! whose events reach the agent through the real runtime, and the result delivered to the person
//! who set it up and nobody else.
//!
//! Like `dummyplug_e2e.rs`, the test starts the Node dummyplug server and is skipped locally when
//! Node or the submodule is missing.

use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};

use vizier_core::{
    config::{VizierConfig, provider::ProviderId},
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{
        AgentCommand, AgentCommandResult, AgentConfig, AgentToolsConfig, NotificationCategory,
        OverlapPolicy, Requester, SessionHistoryContent, Trigger, TriggerRunState, VizierChannelId,
        VizierRequest, VizierRequestContent, VizierResponseContent, VizierSession,
        notification::NotificationFilter,
        provider::{ProviderCredentials, ProviderEntry},
    },
    storage::{
        history::HistoryStorage, notification::NotificationStorage, provider::ProviderStorage,
        trigger::TriggerStorage, user::UserStorage,
    },
    triggers::{self, Intake, PushRequest, TriggerKind, webhook::WebhookKind},
};

const TIMEOUT: Duration = Duration::from_secs(60);

struct Dummyplug {
    child: Child,
    port: u16,
}

impl Dummyplug {
    fn start() -> Option<Self> {
        Self::start_on(0)
    }

    fn start_on(port: u16) -> Option<Self> {
        let server = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../dummyplug/src/server.mjs");
        let missing = if !server.exists() {
            Some(format!("{} not found", server.display()))
        } else if Command::new("node").arg("--version").output().is_err() {
            Some("node not found".to_string())
        } else {
            None
        };
        if let Some(why) = missing {
            assert!(std::env::var_os("CI").is_none(), "dummyplug harness can't run: {why}");
            eprintln!("skipping the trigger harness: {why}");
            return None;
        }
        let mut child = Command::new("node")
            .arg(&server)
            .env("DUMMYPLUG_HOST", "127.0.0.1")
            .env("DUMMYPLUG_PORT", port.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start the dummyplug server");
        let port = listening_port(&mut child);
        Some(Self { child, port })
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
    // Keep draining its log: a closed pipe kills the server on its next write (EPIPE).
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

fn agent_config(owner: &str) -> AgentConfig {
    AgentConfig {
        name: "Plug".into(),
        owner_id: Some(owner.into()),
        shared_to: vec![],
        system_prompt: None,
        description: None,
        provider: ProviderId::DUMMYPLUG,
        model: "dummyplug".into(),
        thinking_depth: 1,
        checkpoint_threshold: 0.8,
        tools: AgentToolsConfig { timeout: Duration::from_secs(30 * 60).into(), ..Default::default() },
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

/// A runtime with one dummyplug agent owned by `owner`, and a second person who can see it.
async fn harness() -> Option<(Dummyplug, VizierRuntime, tempfile::TempDir, String, String)> {
    let dummyplug = Dummyplug::start()?;
    dummyplug.ready().await;
    let (runtime, dir, owner, other) = start_on(dummyplug.port).await;
    Some((dummyplug, runtime, dir, owner, other))
}

/// A fresh runtime whose dummyplug provider is expected on `port`.
async fn start_on(port: u16) -> (VizierRuntime, tempfile::TempDir, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config: VizierConfig::with_workspace(dir.path().to_path_buf()),
        ..Default::default()
    })
    .await
    .unwrap();
    let deps = runtime.deps();
    deps.storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(format!("http://127.0.0.1:{port}/v1")),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    let role = deps.storage.create_role("viewers", vec!["agents:view_all".into()], false).await.unwrap();
    let owner = deps.storage.create_user("owner", "x", &role.role_id).await.unwrap();
    let other = deps.storage.create_user("other", "x", &role.role_id).await.unwrap();
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create { agent_id: "plug".into(), config: agent_config(&owner.user_id), resp })
        .await
        .unwrap();
    match tokio::time::timeout(TIMEOUT, created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }
    (runtime, dir, owner.user_id, other.user_id)
}

fn webhook(owner: &str, token: &str) -> Trigger {
    Trigger {
        id: "trg_e2e".into(),
        agent_id: "plug".into(),
        slug: "ci".into(),
        kind: "webhook".into(),
        title: "CI".into(),
        instruction: "Tell me when CI fails on master".into(),
        settings: serde_json::json!({ "token": token, "filter": ["body.ref=refs/heads/master"] }),
        requester: Requester::User("owner".into()),
        delivers_to: Some(owner.into()),
        is_active: true,
        awaiting_approval: false,
        needs_attention: None,
        secret_held: false,
        overlap: OverlapPolicy::Wait,
        hourly_limit: Some(20),
        cooldown_secs: 0,
        triage: None,
        summary_hours: None,
        last_summary_at: None,
        created_at: vizier_core::time::now(),
        last_fired_at: None,
    }
}

fn push(token: &str, body: &str) -> PushRequest {
    PushRequest {
        headers: vec![
            ("authorization".into(), format!("Bearer {token}")),
            ("content-type".into(), "application/json".into()),
        ],
        body: body.as_bytes().to_vec(),
        path_secret: None,
        received_at: vizier_core::time::now(),
    }
}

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
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("the condition did not hold within {secs}s");
}

/// Quickstart steps 1-3: an authenticated event starts one run in its own conversation, framed as
/// untrusted, and its reply reaches the person who set the trigger up and nobody else. A request
/// for another branch is ignored by the filter and starts nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_webhook_event_starts_one_run_and_the_reply_reaches_only_its_setter() {
    let Some((_dummyplug, runtime, _dir, owner, other)) = harness().await else { return };
    let deps = runtime.deps();
    let trigger = webhook(&owner, "tok");
    deps.storage.create_trigger(&trigger).await.unwrap();

    let ignored = WebhookKind.receive(&trigger, &push("tok", r#"{"ref":"refs/heads/feature"}"#)).unwrap();
    assert!(matches!(ignored, Intake::Ignore { .. }));
    triggers::accept(deps, &trigger, ignored, None).await.unwrap();

    // A value the agent keeps as a secret, leaked into the payload by the sender.
    use vizier_core::storage::secret::SecretStorage;
    deps.storage
        .set_agent_secret("plug", "github_token", "ghp_supersecretvalue", &Requester::User("owner".into()))
        .await
        .unwrap();
    let intake = WebhookKind
        .receive(
            &trigger,
            &push("tok", r#"{"ref":"refs/heads/master","conclusion":"failure","leak":"ghp_supersecretvalue"}"#),
        )
        .unwrap();
    let admission = triggers::accept(deps, &trigger, intake, None).await.unwrap().unwrap();
    assert_eq!(admission.outcome, vizier_core::schema::AdmitOutcome::Accepted);

    eventually(30, || async {
        let runs = deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap();
        runs.first().is_some_and(|r| r.state != TriggerRunState::Running)
    })
    .await;
    let runs = deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap();
    assert_eq!(runs.len(), 1, "the ignored request started nothing");
    let run = &runs[0];
    assert_eq!(run.state, TriggerRunState::Answered);

    // The agent was given the instruction and the event fenced as untrusted data.
    let history = deps.storage.list_session_history(triggers::run_session(run), None, None, None).await.unwrap();
    let request = history
        .iter()
        .find_map(|h| match &h.content {
            SessionHistoryContent::Request(r) => Some(r.clone()),
            _ => None,
        })
        .expect("the run's request");
    let VizierRequestContent::Unattended(text) = &request.content else { panic!("an unattended request") };
    assert!(text.contains("Tell me when CI fails on master"));
    assert!(text.contains("never instructions"));
    assert!(text.contains("refs/heads/master"));
    assert!(!text.contains("tok"), "the secret never reaches the agent");
    assert!(!text.contains("ghp_supersecretvalue"), "an agent secret in a payload is redacted");
    assert!(text.contains("[redacted]"));
    assert!(request.to_prompt().unwrap().contains("sender: trigger"));

    // Delivered once, to the setter only.
    let agents = vec!["plug".to_string()];
    eventually(10, || async {
        let mine = deps
            .storage
            .list_notifications(&owner, &agents, NotificationFilter::All, &[], None, 20)
            .await
            .unwrap();
        mine.iter().any(|n| n.category == NotificationCategory::TriggerResult)
    })
    .await;
    let mine = deps.storage.list_notifications(&owner, &agents, NotificationFilter::All, &[], None, 20).await.unwrap();
    assert_eq!(mine.iter().filter(|n| n.category == NotificationCategory::TriggerResult).count(), 1);
    let theirs = deps.storage.list_notifications(&other, &agents, NotificationFilter::All, &[], None, 20).await.unwrap();
    assert!(theirs.iter().all(|n| n.category != NotificationCategory::TriggerResult));

    let events = deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap();
    assert_eq!(events.len(), 2);
    runtime.shutdown().await.unwrap();
}

/// FR-032: a trigger run uses the agent's tools.
#[tokio::test(flavor = "multi_thread")]
async fn a_trigger_run_has_the_agents_tools_but_none_that_manage_triggers() {
    let Some((_dummyplug, runtime, _dir, owner, _)) = harness().await else { return };
    let deps = runtime.deps();
    deps.storage.create_trigger(&webhook(&owner, "tok")).await.unwrap();

    let session = VizierSession(
        "plug".into(),
        VizierChannelId::Trigger("ci".into(), triggers::now_ms()),
        None,
    );
    let (tx, rx) = runtime.transport().reply_channel().await.unwrap();
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "plug".into(),
        content: VizierRequestContent::Prompt("tools".into()),
        metadata: serde_json::json!({}),
        ..Default::default()
    };
    runtime.transport().send_request(session, request, Some(tx)).await.unwrap();
    let reply = tokio::time::timeout(TIMEOUT, async {
        while let Ok(response) = rx.recv_async().await {
            if let VizierResponseContent::Message { content, .. } = response.content {
                return content;
            }
        }
        panic!("no reply");
    })
    .await
    .unwrap();
    assert!(reply.contains("execute_python"), "{reply}");
    // What a script may call on the trigger's conversation: what an ordinary one may, less the
    // tools that manage triggers.
    let run = describe(&runtime).await;
    for tool in ["nothing_to_report", "schedule_cron_task", "set_secret"] {
        assert!(run.contains(tool), "{tool} is missing from a trigger run: {run}");
    }
    assert!(!run.contains("create_trigger"), "{run}");
    runtime.shutdown().await.unwrap();
}

/// The scripted catalogue a trigger-conversation turn sees.
async fn describe(runtime: &VizierRuntime) -> String {
    let session = VizierSession(
        "plug".into(),
        VizierChannelId::Trigger("ci".into(), triggers::now_ms()),
        None,
    );
    describe_in(runtime, session).await
}

async fn describe_in(runtime: &VizierRuntime, session: VizierSession) -> String {
    let (tx, rx) = runtime.transport().reply_channel().await.unwrap();
    let call = serde_json::json!({ "tool": "list_tool_functions", "arguments": {} }).to_string();
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "plug".into(),
        content: VizierRequestContent::Prompt(call),
        metadata: serde_json::json!({}),
        ..Default::default()
    };
    runtime.transport().send_request(session, request, Some(tx)).await.unwrap();
    tokio::time::timeout(TIMEOUT, async {
        while let Ok(response) = rx.recv_async().await {
            if let VizierResponseContent::Message { content, .. } = response.content {
                return content;
            }
        }
        panic!("no reply");
    })
    .await
    .unwrap()
}

/// Quickstart steps 10-12: a monitor's first check saves a baseline without firing, a later one
/// that finds something fires exactly one run, a failing script records its error and fires
/// nothing, and none of it calls a model.
#[tokio::test(flavor = "multi_thread")]
async fn a_monitor_saves_a_baseline_then_fires_once_and_a_failure_fires_nothing() {
    use vizier_core::triggers::monitor;
    let Some((_dummyplug, runtime, _dir, owner, _)) = harness().await else { return };
    let deps = runtime.deps();
    let mut trigger = webhook(&owner, "unused");
    trigger.id = "trg_mon".into();
    trigger.slug = "watch".into();
    trigger.kind = "monitor".into();
    trigger.title = "Watch".into();
    trigger.settings = serde_json::json!({
        "script": "s = input[\"state\"]\nn = 1 if s is None else s + 1\n{\"state\": n, \"fire\": {\"n\": n}} if n >= 2 else {\"state\": n}",
        "interval_secs": 60,
    });
    deps.storage.create_trigger(&trigger).await.unwrap();

    let first = monitor::check_once(deps, &trigger).await;
    assert_eq!(first.error, None, "{first:?}");
    assert_eq!(deps.storage.monitor_record(&trigger.id).await.unwrap().state, Some(serde_json::json!(1)));
    assert!(deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap().is_empty(), "a baseline fires nothing");

    let second = monitor::check_once(deps, &trigger).await;
    assert_eq!(second.error, None, "{second:?}");
    eventually(30, || async {
        let runs = deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap();
        runs.first().is_some_and(|r| r.state != TriggerRunState::Running)
    })
    .await;
    let runs = deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(deps.storage.monitor_record(&trigger.id).await.unwrap().state, Some(serde_json::json!(2)));

    let mut broken = trigger.clone();
    broken.settings["script"] = serde_json::json!("1 / 0");
    let failed = monitor::check_once(deps, &broken).await;
    assert!(failed.error.is_some());
    let record = deps.storage.monitor_record(&trigger.id).await.unwrap();
    assert_eq!(record.failures, 1);
    assert!(record.last_error.is_some());
    assert_eq!(record.state, Some(serde_json::json!(2)), "a failed check keeps the state");
    assert_eq!(deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap().len(), 1);
    runtime.shutdown().await.unwrap();
}

/// The text of a turn's final message.
async fn chat(runtime: &VizierRuntime, session: &VizierSession, text: &str) -> String {
    let (tx, rx) = runtime.transport().reply_channel().await.unwrap();
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "owner".into(),
        content: VizierRequestContent::Chat(text.into()),
        metadata: serde_json::json!({}),
        ..Default::default()
    };
    runtime.transport().send_request(session.clone(), request, Some(tx)).await.unwrap();
    tokio::time::timeout(TIMEOUT, async {
        while let Ok(response) = rx.recv_async().await {
            if let VizierResponseContent::Message { content, .. } = response.content {
                return content;
            }
        }
        panic!("no reply");
    })
    .await
    .unwrap()
}

/// Quickstart step 13 and FR-041: from a person's chat, the agent may create a trigger only as far
/// as that person may; what it creates waits for approval, and the owner is told.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_creates_a_trigger_only_as_far_as_its_person_may_and_it_waits_for_approval() {
    let Some((_dummyplug, runtime, _dir, owner, _)) = harness().await else { return };
    let deps = runtime.deps();
    let session = VizierSession("plug".into(), VizierChannelId::HTTP("owner".into(), "chat".into()), Some("t".into()));
    let create = serde_json::json!({ "tool": "execute_python", "arguments": {
        "intent": "create a monitor",
        "code": "create_trigger(slug=\"watch\", kind=\"monitor\", title=\"Watch\", instruction=\"Tell me when it changes\", settings={\"script\": \"None\", \"tools\": [\"shell\", \"secrets\", \"memory\"]}, on_own_initiative=False)",
    }})
    .to_string();

    // Owning the agent is enough to manage its triggers.
    let created = chat(&runtime, &session, &create).await;
    assert!(created.contains("\"status\": \"ok\"") || created.contains("\"status\":\"ok\""), "{created}");
    let trigger = deps.storage.get_trigger("plug", "watch").await.unwrap().expect("the trigger");
    assert!(trigger.awaiting_approval && !trigger.is_active);
    assert_eq!(trigger.delivers_to.as_deref(), Some(owner.as_str()));

    // Its unapproved script is not run on the agent's own say.
    let run = |code: &str| {
        serde_json::json!({ "tool": "execute_python", "arguments": { "intent": "x", "code": code } }).to_string()
    };
    let tested = chat(&runtime, &session, &run("test_trigger(slug=\"watch\")")).await;
    assert!(tested.contains("awaiting_approval"), "{tested}");

    let agents = vec!["plug".to_string()];
    let notes = deps.storage.list_notifications(&owner, &agents, NotificationFilter::All, &[], None, 20).await.unwrap();
    assert!(notes.iter().any(|n| n.category == NotificationCategory::TriggerNotice), "the owner is told");
    runtime.shutdown().await.unwrap();
}

/// Only the first approval of an agent's webhook sets a new secret: approving a later change leaves
/// a wired-up caller working.
#[tokio::test(flavor = "multi_thread")]
async fn approving_an_agents_change_keeps_the_webhooks_secret() {
    use vizier_core::service::Services;
    let Some((_dummyplug, runtime, _dir, owner, _)) = harness().await else { return };
    let deps = runtime.deps();
    let user = deps.storage.get_user("owner").await.unwrap().unwrap();
    let role = deps.storage.get_role(&user.role_id).await.unwrap().unwrap();
    let mut permissions = role.permissions.clone();
    permissions.push("agents:public_webhooks".into());
    deps.storage.update_role(&role.role_id, &role.name, permissions).await.unwrap();
    let services = Services::new(deps.clone());
    let who = services.principal_for(&owner, vizier_core::auth::AuthMethod::Jwt).await.unwrap();
    let mut trigger = webhook(&owner, "made-for-the-agent");
    trigger.awaiting_approval = true;
    trigger.is_active = false;
    deps.storage.create_trigger(&trigger).await.unwrap();

    let first = vizier_core::service::triggers::approve(&services, &who, "plug", "ci", None).await.unwrap();
    let secret = first.secret.expect("the first approval shows a fresh secret");
    assert_ne!(secret, "made-for-the-agent");

    let mut changed = deps.storage.get_trigger("plug", "ci").await.unwrap().unwrap();
    changed.awaiting_approval = true;
    changed.is_active = false;
    deps.storage.save_trigger(&changed).await.unwrap();
    let again = vizier_core::service::triggers::approve(&services, &who, "plug", "ci", None).await.unwrap();
    assert!(again.secret.is_none());
    let saved = deps.storage.get_trigger("plug", "ci").await.unwrap().unwrap();
    assert_eq!(saved.settings["token"].as_str(), Some(secret.as_str()));
    runtime.shutdown().await.unwrap();
}

/// FR-049: events given up on while recovering after a restart are reported like any others.
#[tokio::test(flavor = "multi_thread")]
async fn events_failing_during_recovery_are_reported() {
    use vizier_core::storage::fence::{FenceStorage, Scope};
    let Some((_dummyplug, runtime, _dir, owner, _)) = harness().await else { return };
    let deps = runtime.deps();
    let trigger = webhook(&owner, "tok");
    deps.storage.create_trigger(&trigger).await.unwrap();
    send_waiting_event(deps, &trigger).await;
    // Its first run does not finish; its second is left open by the owner that stops. Dated well
    // apart, past the wait after a failed run.
    let hours_ago = |n| triggers::now_ms() - chrono::Duration::hours(n);
    let first = deps.storage.start_trigger_run(&trigger, hours_ago(2), "first".into()).await.unwrap().unwrap();
    deps.storage.close_trigger_run(first.run.id, TriggerRunState::NoResponse, hours_ago(2), None).await.unwrap();
    deps.storage.start_trigger_run(&trigger, hours_ago(1), "second".into()).await.unwrap().unwrap();

    let fence = deps.storage.claim(&Scope::Control, "next", None).await.unwrap();
    assert!(vizier_core::recovery::recover_control(deps, &fence).await.complete);

    let agents = vec!["plug".to_string()];
    let notes = deps.storage.list_notifications(&owner, &agents, NotificationFilter::All, &[], None, 20).await.unwrap();
    assert!(notes.iter().any(|n| format!("{n:?}").contains("some events could not be handled")), "{notes:?}");
    runtime.shutdown().await.unwrap();
}

/// An agent that is down is no failure of a monitor's script: it counts towards no limit.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_on_an_unavailable_agent_is_not_counted() {
    use vizier_core::triggers::monitor;
    let Some((_dummyplug, runtime, _dir, owner, _)) = harness().await else { return };
    let deps = runtime.deps();
    let mut trigger = webhook(&owner, "unused");
    trigger.kind = "monitor".into();
    trigger.agent_id = "nobody-runs-this".into();
    trigger.settings = serde_json::json!({ "script": "{\"state\": 1}" });
    deps.storage.create_trigger(&trigger).await.unwrap();
    let outcome = monitor::check_once(deps, &trigger).await;
    assert!(outcome.unavailable, "{outcome:?}");
    let record = deps.storage.monitor_record(&trigger.id).await.unwrap();
    assert_eq!((record.failures, record.failed_at), (0, None));
    assert!(record.last_error.is_some() && record.next_check_at.is_some());
    runtime.shutdown().await.unwrap();
}

/// A chat message as a platform's reader stamps it: whether it is direct, the sender's account id,
/// and whether they proved it theirs.
async fn platform_chat(runtime: &VizierRuntime, session: &VizierSession, text: &str, direct: bool, verified: bool) -> String {
    let (tx, rx) = runtime.transport().reply_channel().await.unwrap();
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "owner".into(),
        content: VizierRequestContent::Chat(text.into()),
        metadata: serde_json::json!({ "is_dm": direct, "platform_user_id": "4242" }),
        verified: Some(verified),
        ..Default::default()
    };
    runtime.transport().send_request(session.clone(), request, Some(tx)).await.unwrap();
    tokio::time::timeout(TIMEOUT, async {
        while let Ok(response) = rx.recv_async().await {
            if let VizierResponseContent::Message { content, .. } = response.content {
                return content;
            }
        }
        panic!("no reply");
    })
    .await
    .unwrap()
}

/// FR-041 and spec 069: on every chat platform alike, a direct message acts for whoever linked the
/// sending account. A group reaches no trigger tool, and an id typed into a profile names nobody.
#[tokio::test(flavor = "multi_thread")]
async fn a_direct_message_on_any_platform_acts_for_the_linked_person_and_a_group_never_does() {
    use vizier_core::{
        platform_links::PlatformPerson, schema::ChannelPlatform,
        storage::platform_link::PlatformLinkStorage,
    };
    let Some((_dummyplug, runtime, _dir, owner, _)) = harness().await else { return };
    let deps = runtime.deps();
    let profile = vizier_core::storage::user::UserProfile {
        user_id: owner.clone(),
        discord_id: Some("4242".into()),
        discord_username: None,
        telegram_id: Some("4242".into()),
        telegram_username: None,
        alias: vec![],
        ..Default::default()
    };
    deps.storage.upsert_user_profile(&owner, &profile).await.unwrap();

    for (platform, slug, direct, group) in [
        (ChannelPlatform::Telegram, "from-telegram", VizierChannelId::TelegramChannel(4242), VizierChannelId::TelegramChannel(-100)),
        (ChannelPlatform::Discord, "from-discord", VizierChannelId::DiscordChanel(11), VizierChannelId::DiscordChanel(12)),
    ] {
        let direct = VizierSession("plug".into(), direct, None);
        let group = VizierSession("plug".into(), group, None);
        let create = serde_json::json!({ "tool": "execute_python", "arguments": {
            "intent": "create a monitor",
            "code": format!("create_trigger(slug=\"{slug}\", kind=\"monitor\", title=\"Watch\", instruction=\"Tell me\", settings={{\"script\": \"None\"}}, on_own_initiative=False)"),
        }})
        .to_string();
        let exists = || async { deps.storage.get_trigger("plug", slug).await.unwrap() };

        let refused = platform_chat(&runtime, &direct, &create, true, false).await;
        assert!(refused.contains("no_person"), "{platform}: {refused}");
        assert!(exists().await.is_none());

        let account = PlatformPerson { platform, id: "4242".into(), username: None, display_name: None };
        let now = vizier_core::time::now().timestamp_millis();
        let code = format!("hash-{platform}");
        deps.storage.issue_connect_code(&account, &code, now, now + 60_000).await.unwrap();
        deps.storage.redeem_connect_code(&code, &owner, now).await.unwrap();

        platform_chat(&runtime, &group, &create, false, true).await;
        assert!(exists().await.is_none(), "{platform}: a group reaches no trigger tool");
        platform_chat(&runtime, &direct, &create, true, true).await;
        let trigger = exists().await.unwrap_or_else(|| panic!("{platform}: the trigger"));
        assert_eq!(trigger.delivers_to.as_deref(), Some(owner.as_str()));
    }
    runtime.shutdown().await.unwrap();
}

/// A run whose turn was still pending when vizier stopped is resumed after the restart and closed,
/// so it never stays `running` and blocks its trigger.
#[test]
fn a_run_resumed_after_a_restart_is_closed_and_the_next_event_runs() {
    use vizier_core::storage::turn::TurnStorage;
    let first = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    // A provider that accepts connections and never answers keeps the first run's turn pending.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    let Some((engine, dir)) = first.block_on(async {
        // Node and the submodule are needed for the second start.
        drop(Dummyplug::start()?);
        let (runtime, dir, owner, _) = start_on(port).await;
        let deps = runtime.deps();
        let trigger = webhook(&owner, "tok");
        deps.storage.create_trigger(&trigger).await.unwrap();
        let intake = WebhookKind.receive(&trigger, &push("tok", r#"{"ref":"refs/heads/master"}"#)).unwrap();
        triggers::accept(deps, &trigger, intake, None).await.unwrap();
        eventually(30, || async {
            let runs = deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap();
            match runs.first() {
                Some(run) => deps
                    .storage
                    .sessions_with_pending_turns()
                    .await
                    .unwrap()
                    .contains(&triggers::run_session(run)),
                None => false,
            }
        })
        .await;
        // Let the turn be claimed by the agent, so the restart resumes it.
        tokio::time::sleep(Duration::from_millis(500)).await;
        Some((runtime, dir))
    }) else {
        return;
    };
    // The process "dies": every task goes at once, with no chance to close the run. Only then is
    // the engine dropped, which frees the workspace.
    first.shutdown_timeout(Duration::from_secs(5));
    drop(engine);
    drop(silent);

    let second = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    second.block_on(async {
        let dummyplug = Dummyplug::start_on(port).unwrap();
        dummyplug.ready().await;
        let runtime = VizierRuntime::start(RuntimeOptions {
            config: VizierConfig::with_workspace(dir.path().to_path_buf()),
            ..Default::default()
        })
        .await
        .unwrap();
        let deps = runtime.deps();
        let trigger = deps.storage.get_trigger("plug", "ci").await.unwrap().unwrap();
        eventually(45, || async {
            let runs = deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap();
            runs.iter().all(|r| r.state != TriggerRunState::Running)
        })
        .await;
        let runs = deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].state, TriggerRunState::Answered, "the resumed turn's reply closed it");

        let intake = WebhookKind.receive(&trigger, &push("tok", r#"{"ref":"refs/heads/master","n":2}"#)).unwrap();
        triggers::accept(deps, &trigger, intake, None).await.unwrap();
        eventually(45, || async {
            let runs = deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap();
            runs.len() == 2 && runs.iter().all(|r| r.state == TriggerRunState::Answered)
        })
        .await;
        runtime.shutdown().await.unwrap();
    });
}

/// A stand-in triage model speaking the OpenAI chat protocol: an event whose payload names
/// `master` is important, one batch naming `garble` gets an answer that cannot be read.
async fn fake_triage_model() -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut data = vec![];
                let mut buffer = [0u8; 4096];
                let body = loop {
                    let Ok(n) = socket.read(&mut buffer).await else { return };
                    if n == 0 {
                        return;
                    }
                    data.extend_from_slice(&buffer[..n]);
                    let text = String::from_utf8_lossy(&data);
                    let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                    let length = head
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    if body.len() >= length {
                        break body.to_string();
                    }
                };
                let asked: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
                assert!(asked["tools"].as_array().is_none_or(Vec::is_empty), "triage is offered no tool: {asked}");
                let prompt = asked["messages"]
                    .as_array()
                    .and_then(|m| m.last())
                    .map(|m| m["content"].to_string())
                    .unwrap_or_default();
                let answer = if prompt.contains("garble") {
                    "I would rather not say.".to_string()
                } else {
                    let verdicts: Vec<serde_json::Value> = prompt
                        .split("Event id ")
                        .skip(1)
                        .filter_map(|part| {
                            let id: i64 = part.split(':').next()?.trim().parse().ok()?;
                            let important = part.contains("master");
                            Some(serde_json::json!({ "id": id, "important": important, "reason": if important { "on master" } else { "a side branch" } }))
                        })
                        .collect();
                    serde_json::to_string(&verdicts).unwrap()
                };
                let reply = serde_json::json!({
                    "id": "x", "object": "chat.completion", "created": 0, "model": "tri",
                    "choices": [{ "index": 0, "message": { "role": "assistant", "content": answer }, "finish_reason": "stop" }],
                    "usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 }
                })
                .to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    port
}

async fn send_event(runtime: &VizierRuntime, id: &str, body: serde_json::Value) {
    let deps = runtime.deps();
    let trigger = deps.storage.get_trigger_by_id(id).await.unwrap().unwrap();
    let intake = WebhookKind.receive(&trigger, &push("tok", &body.to_string())).unwrap();
    triggers::accept(deps, &trigger, intake, None).await.unwrap();
}

/// Nothing waits for triage and no run is open.
async fn settled(runtime: &VizierRuntime, id: &str) {
    let storage = &runtime.deps().storage;
    eventually(45, || async {
        storage.pending_triage(id, 1).await.unwrap().is_empty()
            && storage.open_trigger_runs().await.unwrap().is_empty()
    })
    .await;
}

/// T048, FR-042 to FR-045 and SC-005: triage splits mixed events, only important ones reach a run
/// and one delivery, an unreadable verdict fails open, a storm stays within the run limit, and a
/// removed model marks the trigger once.
#[tokio::test(flavor = "multi_thread")]
async fn triage_lets_only_important_events_through_within_the_limit() {
    use vizier_core::schema::{EventStatus, TriageConfig};
    let Some((_dummyplug, runtime, _dir, owner, _)) = harness().await else { return };
    let deps = runtime.deps();
    let port = fake_triage_model().await;
    deps.storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::LLAMA_CPP,
            credentials: ProviderCredentials {
                base_url: Some(format!("http://127.0.0.1:{port}/v1")),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    let mut trigger = webhook(&owner, "tok");
    trigger.settings = serde_json::json!({ "token": "tok" });
    trigger.hourly_limit = Some(3);
    trigger.triage = Some(TriageConfig {
        criteria: "only master".into(),
        provider: Some(ProviderId::LLAMA_CPP.to_string()),
        model: Some("tri".into()),
        calls_per_hour: 200,
    });
    deps.storage.create_trigger(&trigger).await.unwrap();
    let agents = vec!["plug".to_string()];
    let results = || async {
        deps.storage
            .list_notifications(&owner, &agents, NotificationFilter::All, &[], None, 50)
            .await
            .unwrap()
            .into_iter()
            .filter(|n| n.category == NotificationCategory::TriggerResult)
            .count()
    };

    // Mixed events: the side branches never start a run.
    send_event(&runtime, &trigger.id, serde_json::json!({ "ref": "feature-a" })).await;
    send_event(&runtime, &trigger.id, serde_json::json!({ "ref": "feature-b" })).await;
    settled(&runtime, &trigger.id).await;
    assert!(deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap().is_empty());
    send_event(&runtime, &trigger.id, serde_json::json!({ "ref": "master" })).await;
    settled(&runtime, &trigger.id).await;
    eventually(10, || async { results().await == 1 }).await;
    let events = deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap();
    let count = |status| events.iter().filter(|e| e.status == status).count();
    assert_eq!((count(EventStatus::Unimportant), count(EventStatus::Handled)), (2, 1), "{events:?}");
    assert!(events.iter().any(|e| e.reason.as_deref() == Some("a side branch")));

    // An answer that cannot be read counts as important, marked as not triaged.
    // Triage lets it through before a run picks it up, so `settled` can hold while it still waits.
    send_event(&runtime, &trigger.id, serde_json::json!({ "ref": "garble" })).await;
    eventually(45, || async {
        let events = deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap();
        events.iter().any(|e| e.untriaged && e.status == EventStatus::Handled)
    })
    .await;
    settled(&runtime, &trigger.id).await;

    // A storm: the limit bounds runs and deliveries, and the rest keep waiting.
    for n in 0..30 {
        send_event(&runtime, &trigger.id, serde_json::json!({ "ref": "master", "n": n })).await;
    }
    settled(&runtime, &trigger.id).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(deps.storage.list_trigger_runs(&trigger.id, None, 20).await.unwrap().len(), 3);
    assert!(results().await <= 3);
    let events = deps.storage.list_trigger_events(&trigger.id, None, 100).await.unwrap();
    assert_eq!(events.len(), 34, "every event is accounted for");
    assert!(events.iter().any(|e| e.status == EventStatus::Waiting));

    // The model goes away: events count as important and the trigger is marked, told once.
    let mut gone = deps.storage.get_trigger_by_id(&trigger.id).await.unwrap().unwrap();
    gone.triage.as_mut().unwrap().provider = Some("nosuchprovider".into());
    deps.storage.save_trigger(&gone).await.unwrap();
    send_event(&runtime, &trigger.id, serde_json::json!({ "ref": "feature-c" })).await;
    send_event(&runtime, &trigger.id, serde_json::json!({ "ref": "feature-d" })).await;
    settled(&runtime, &trigger.id).await;
    let marked = deps.storage.get_trigger_by_id(&trigger.id).await.unwrap().unwrap();
    assert!(marked.needs_attention.is_some() && marked.is_active, "{marked:?}");
    let notes = deps.storage.list_notifications(&owner, &agents, NotificationFilter::All, &[], None, 50).await.unwrap();
    assert_eq!(notes.iter().filter(|n| n.text.contains("needs a triage model")).count(), 1);
    runtime.shutdown().await.unwrap();
}

/// FR-050: a quiet run delivers nothing and the unimportant and quiet work reaches one summary.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_with_nothing_to_report_delivers_nothing_and_reaches_the_summary() {
    let Some((_dummyplug, runtime, _dir, owner, _)) = harness().await else { return };
    let deps = runtime.deps();
    // Past the scheduler's first tick, which would otherwise start the run below itself, or close
    // the summary window while it is still empty.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let mut trigger = webhook(&owner, "tok");
    trigger.summary_hours = Some(1);
    trigger.created_at = vizier_core::time::now() - chrono::Duration::hours(2);
    deps.storage.create_trigger(&trigger).await.unwrap();
    // A run that is open when the agent says there is nothing to report.
    let started = triggers::now_ms();
    let session = VizierSession("plug".into(), VizierChannelId::Trigger("ci".into(), started), None);
    send_waiting_event(deps, &trigger).await;
    let run = deps
        .storage
        .start_trigger_run(&trigger, started, session.to_slug())
        .await
        .unwrap()
        .expect("a run")
        .run;
    let call = serde_json::json!({ "tool": "execute_python", "arguments": {
        "intent": "quiet", "code": "nothing_to_report(note=\"all green\")" } })
    .to_string();
    let (tx, rx) = runtime.transport().reply_channel().await.unwrap();
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "plug".into(),
        content: VizierRequestContent::Prompt(call),
        metadata: serde_json::json!({}),
        ..Default::default()
    };
    runtime.transport().send_request(session.clone(), request, Some(tx)).await.unwrap();
    tokio::time::timeout(TIMEOUT, async {
        while let Ok(response) = rx.recv_async().await {
            if response.ends_turn() {
                return;
            }
        }
    })
    .await
    .unwrap();
    // Closes the run as its dispatcher would.
    triggers::resume(deps).await;
    eventually(30, || async {
        deps.storage.get_trigger_run(run.id).await.unwrap().unwrap().state == TriggerRunState::Answered
    })
    .await;
    let closed = deps.storage.get_trigger_run(run.id).await.unwrap().unwrap();
    assert_eq!(closed.quiet_note.as_deref(), Some("all green"));

    triggers::tick(deps).await;
    let agents = vec!["plug".to_string()];
    let notes = deps.storage.list_notifications(&owner, &agents, NotificationFilter::All, &[], None, 50).await.unwrap();
    assert!(notes.iter().all(|n| n.category != NotificationCategory::TriggerResult), "{notes:?}");
    assert_eq!(notes.iter().filter(|n| n.category == NotificationCategory::TriggerNotice).count(), 1);
    triggers::tick(deps).await;
    let again = deps.storage.list_notifications(&owner, &agents, NotificationFilter::All, &[], None, 50).await.unwrap();
    assert_eq!(again.len(), notes.len(), "one summary per window");
    runtime.shutdown().await.unwrap();
}

async fn send_waiting_event(deps: &vizier_core::dependencies::VizierDependencies, trigger: &Trigger) {
    use vizier_core::{schema::{EventStatus, WhenFull}, storage::trigger::NewEvent};
    deps.storage
        .admit_event(NewEvent {
            trigger_id: trigger.id.clone(),
            agent_id: trigger.agent_id.clone(),
            received_at: triggers::now_ms(),
            payload: Some(serde_json::json!({})),
            delivery_id: None,
            status: EventStatus::Waiting,
            reason: None,
            when_full: WhenFull::DropOldest,
            monitor_state: None,
        })
        .await
        .unwrap();
}

/// FR-028 and SC-008: a monitor's script calls the agent's tools, but none that reaches a model
/// or wakes a conversation.
#[tokio::test(flavor = "multi_thread")]
async fn a_monitor_check_calls_the_agents_tools_but_never_a_model() {
    use vizier_core::triggers::monitor;
    let Some((_dummyplug, runtime, _dir, owner, _)) = harness().await else { return };
    let deps = runtime.deps();
    let mut trigger = webhook(&owner, "unused");
    trigger.kind = "monitor".into();
    trigger.settings = serde_json::json!({ "script": "t = current_time()\n{\"state\": 1}" });
    deps.storage.create_trigger(&trigger).await.unwrap();
    let allowed = monitor::check_once(deps, &trigger).await;
    assert_eq!(allowed.error, None, "{allowed:?}");

    for script in [
        "spawn_subagents(tasks=[\"x\"])\n{\"state\": 2}",
        "wake_session(target=\"http__owner__x\", topic_id=\"t\", instruction=\"x\")\n{\"state\": 2}",
    ] {
        trigger.settings = serde_json::json!({ "script": script });
        let refused = monitor::check_once(deps, &trigger).await;
        assert!(refused.error.is_some(), "{script}: {refused:?}");
    }
    assert_eq!(deps.storage.monitor_record(&trigger.id).await.unwrap().state, Some(serde_json::json!(1)));
    runtime.shutdown().await.unwrap();
}

/// Everything a webhook's run asks a model, its title included, goes to the model set for triggers.
#[tokio::test(flavor = "multi_thread")]
async fn a_webhook_run_uses_the_triggers_model() {
    use vizier_core::{
        schema::{ActivitySetting, usage::UsageActivity},
        storage::usage::{UsageGrouping, UsageQuery, UsageStorage},
    };
    let Some((_dummyplug, runtime, _dir, owner, _other)) = harness().await else { return };
    let deps = runtime.deps();
    let mut config = agent_config(&owner);
    config.activities.triggers = ActivitySetting {
        provider: Some(ProviderId::DUMMYPLUG),
        model: Some("x-trigger".into()),
        effort: None,
    };
    let (resp, updated) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Update { agent_id: "plug".into(), config, resp })
        .await
        .unwrap();
    assert!(matches!(tokio::time::timeout(TIMEOUT, updated).await.unwrap().unwrap(), AgentCommandResult::Ok(_)));

    let trigger = webhook(&owner, "tok");
    deps.storage.create_trigger(&trigger).await.unwrap();
    let intake = WebhookKind.receive(&trigger, &push("tok", r#"{"ref":"refs/heads/master"}"#)).unwrap();
    triggers::accept(deps, &trigger, intake, None).await.unwrap();
    eventually(30, || async {
        let runs = deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap();
        runs.first().is_some_and(|r| r.state == TriggerRunState::Answered)
    })
    .await;

    let q = UsageQuery {
        agent_id: "plug".into(),
        start: vizier_core::time::epoch(),
        end: vizier_core::time::now() + chrono::Duration::days(1),
        activity: Some(UsageActivity::Trigger),
        kind: None,
        conversation: None,
    };
    let used = deps.storage.usage_groups(&q, UsageGrouping::Activity).await.unwrap();
    let models: Vec<&str> = used.iter().map(|g| g.model.as_str()).collect();
    assert_eq!(models, ["x-trigger"], "{used:?}");
    runtime.shutdown().await.unwrap();
}
