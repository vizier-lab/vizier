//! What an administrator sets up for many agents at once, end to end: through the services a
//! person's page calls, and through agents that then work with it.

mod common;
#[path = "../src/plugins/test_plugin.rs"]
mod test_plugin;

use std::{path::PathBuf, time::Duration};

use common::*;
use serde_json::{Value, json};
use vizier_core::{
    access::perm,
    auth::{AuthMethod, Principal},
    config::{VizierConfig, provider::ProviderId},
    integrations::{
        install::{NewServer, ServerPatch},
        service::IntegrationPatch,
    },
    plugins::{fetch::PluginSource, requirements::ProgramState, review::Blocker},
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{
        AgentCommand, AgentCommandResult, IntegrationFamily, VizierChannelId, VizierSession,
        plugin::{InstallState, PluginHealth},
        policy::{Availability, ConnectionPolicy, HeldSetting, Hold, PolicySubject},
        provider::{ProviderCredentials, ProviderEntry},
    },
    service::{ServiceError, Services, files, global_secrets, install_integrations as install, integrations, plugins},
    storage::{integration::IntegrationStorage, provider::ProviderStorage, user::Role},
};

const KEY: &str = "BSA-shared-key-7731";
const KEY_NAME: &str = "BRAVE_SHARED";

fn person(id: &str, permissions: &[&str]) -> Principal {
    let permissions: Vec<String> = permissions.iter().map(|p| p.to_string()).collect();
    let role = Role {
        models: None,
        role_id: id.into(),
        name: id.into(),
        permissions: permissions.clone(),
        is_system: false,
        created_at: vizier_core::time::now(),
    };
    Principal { user_id: id.into(), username: id.into(), permissions, role, method: AuthMethod::Jwt }
}

fn admin() -> Principal {
    person("mo", &[perm::MANAGE_ALL, perm::INTEGRATIONS, perm::SETTINGS_INTEGRATIONS, perm::SETTINGS_SECRETS])
}

/// Owns `iris` and may set up nothing for others.
fn owner() -> Principal {
    person("ann", &["agents:integrations"])
}

struct World {
    _dummyplug: Dummyplug,
    runtime: VizierRuntime,
    services: Services,
    _dir: tempfile::TempDir,
}

impl World {
    /// `talos`, owned by nobody, and `iris`, owned by [`owner`].
    async fn start() -> Option<Self> {
        let dummyplug = Dummyplug::start()?;
        dummyplug.ready().await;
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig::with_workspace(dir.path().to_path_buf());
        let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
        let credentials = ProviderCredentials { base_url: Some(dummyplug.base_url()), ..Default::default() };
        let provider = ProviderEntry { id: ProviderId::DUMMYPLUG, credentials };
        runtime.deps().storage.upsert_provider(&provider).await.unwrap();
        let services = Services::new(runtime.deps().clone());
        let world = Self { _dummyplug: dummyplug, runtime, services, _dir: dir };
        world.create("talos", None).await;
        world.create("iris", Some("ann")).await;
        Some(world)
    }

    async fn create(&self, id: &str, owner: Option<&str>) {
        let mut config = agent_config(id);
        config.owner_id = owner.map(str::to_string);
        let (resp, created) = tokio::sync::oneshot::channel();
        let create = AgentCommand::Create { agent_id: id.into(), config, resp };
        self.runtime.transport().send_agent_command(create).await.unwrap();
        match tokio::time::timeout(TURN_TIMEOUT, created).await.unwrap().unwrap() {
            AgentCommandResult::Ok(_) => {}
            AgentCommandResult::Error(e) => panic!("create {id} failed: {e}"),
        }
    }

    async fn run(&self, agent: &str, code: &str) -> String {
        self.try_run(agent, code).await.expect("the turn runs")
    }

    async fn try_run(&self, agent: &str, code: &str) -> Result<String, String> {
        let session =
            VizierSession(agent.into(), VizierChannelId::HTTP("e2e".into(), "policy".into()), Some("policy".into()));
        let call = json!({ "tool": "execute_python", "arguments": { "intent": "policy", "code": code } });
        try_send(self.runtime.transport(), &session, message(&call.to_string(), None)).await
    }

    /// Whether `agent` can call `tool` in the turn it starts now.
    async fn has_tool(&self, agent: &str, tool: &str) -> bool {
        let reply = self.run(agent, &format!("describe_tool('{tool}')")).await;
        !reply.contains("\"available\":false")
    }

    async fn policy(&self, policy: ConnectionPolicy) -> Result<install::PolicyView, ServiceError> {
        install::set_policy(&self.services, &admin(), policy).await
    }

    async fn addon(&self, who: &Principal, agent: &str, kind: &str) -> Option<integrations::IntegrationItem> {
        let listed = integrations::list(&self.services, who, agent, Some(IntegrationFamily::Addon)).await.unwrap();
        listed.items.into_iter().find(|item| item.integration.kind == kind)
    }

    async fn share_the_key(&self) {
        global_secrets::set(&self.services, &admin(), KEY_NAME, KEY).await.unwrap();
    }
}

fn brave(availability: Availability) -> ConnectionPolicy {
    let mut policy = ConnectionPolicy::new(PolicySubject::addon("brave_search"));
    policy.all.availability = availability;
    let value = json!(format!("${{global:secret:{KEY_NAME}}}"));
    policy.all.settings.insert("api_key".into(), HeldSetting { hold: Hold::Locked, value });
    policy
}

fn of(subject: PolicySubject, availability: Availability) -> ConnectionPolicy {
    let mut policy = ConnectionPolicy::new(subject);
    policy.all.availability = availability;
    policy
}

fn refused(result: Result<impl std::fmt::Debug, ServiceError>, what: &str) {
    match result.expect_err("refused") {
        ServiceError::Conflict { data: Some(body), .. } => {
            assert_eq!(body["error"], "set_by_administrator", "{body}");
            assert_eq!(body["what"], what, "{body}");
        }
        other => panic!("expected set_by_administrator, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shared_addon_reaches_every_agent_and_the_key_nobody() {
    let Some(w) = World::start().await else { return };
    assert!(!w.has_tool("talos", "brave_search_web").await);

    // Without the secret, sharing it is refused; so is a key typed into the policy.
    let mut typed = brave(Availability::Default);
    typed.all.settings.get_mut("api_key").unwrap().value = json!(KEY);
    assert!(w.policy(typed).await.is_err());
    w.share_the_key().await;
    w.policy(brave(Availability::Default)).await.unwrap();
    for agent in ["talos", "iris"] {
        assert!(w.has_tool(agent, "brave_search_web").await, "{agent} has it in its next turn");
    }

    let item = w.addon(&owner(), "iris", "brave_search").await.expect("it is listed");
    let note = item.policy.clone().expect("with who decided");
    assert_eq!((note.availability, note.locked.as_slice()), (Availability::Default, ["api_key".to_string()].as_slice()));

    // Off for one agent, and still there for the other.
    let off = integrations::set_default_addon(&w.services, &owner(), "iris", "brave_search", false).await.unwrap();
    assert!(!off.integration.enabled && off.policy.unwrap().turned_off_here);
    assert!(!w.has_tool("iris", "brave_search_web").await);
    assert!(w.has_tool("talos", "brave_search_web").await);
    let kinds = install::list_kinds(&w.services, &admin()).await.unwrap();
    let brave = kinds.into_iter().find(|kind| kind.id == "brave_search").unwrap();
    assert_eq!(brave.agents.iter().map(|a| a.agent_id.as_str()).collect::<Vec<_>>(), ["talos"], "who has it");

    // Everything an owner can read, searched for the key and its name.
    let who = owner();
    let mut seen = vec![
        serde_json::to_string(&integrations::list(&w.services, &who, "iris", None).await.unwrap().items).unwrap(),
        serde_json::to_string(&integrations::events(&w.services, &who, "iris", None, None, None).await.unwrap()).unwrap(),
        w.run("talos", "list_integrations()").await,
    ];
    for seen in &seen {
        assert!(!seen.contains(KEY_NAME), "an owner reads the name of the key: {seen}");
    }
    let everything = install::list_events(&w.services, &admin(), None, None).await.unwrap();
    seen.push(serde_json::to_string(&everything).unwrap());
    for seen in &seen {
        assert!(!seen.contains(KEY), "the key is shown: {seen}");
    }
    let uses = serde_json::to_string(&global_secrets::list(&w.services, &admin()).await.unwrap()).unwrap();
    assert!(uses.contains("brave_search"), "the secret's page says where it is used: {uses}");

    // An agent made later has it in its first turn.
    w.create("later", None).await;
    assert!(w.has_tool("later", "brave_search_web").await);
    w.runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_required_addon_is_refused_every_way_out() {
    let Some(w) = World::start().await else { return };
    w.share_the_key().await;
    let own = integrations::CreateIntegration {
        kind: "brave_search".into(),
        name: "Brave Search".into(),
        settings: json!({"api_key": "own-key", "safesearch": false}),
        enabled: true,
    };
    let own = integrations::create(&w.services, &owner(), "iris", own).await.unwrap().integration;
    w.policy(brave(Availability::Default)).await.unwrap();
    integrations::set_default_addon(&w.services, &owner(), "talos", "brave_search", false).await.unwrap_err();
    integrations::set_default_addon(&w.services, &admin(), "talos", "brave_search", false).await.unwrap();
    w.policy(brave(Availability::Required)).await.unwrap();
    assert!(w.has_tool("talos", "brave_search_web").await, "requiring it brings back what was turned off");

    let who = owner();
    let (s, id) = (&w.services, own.id.as_str());
    let patch = |settings: Option<Value>, enabled| IntegrationPatch { name: None, settings, enabled };
    refused(integrations::remove(s, &who, "iris", id).await, "required");
    refused(integrations::delete(s, &who, id, true).await, "required");
    refused(integrations::update(s, &who, id, patch(None, Some(false))).await, "required");
    refused(integrations::set_default_addon(s, &who, "iris", "brave_search", false).await, "required");
    refused(integrations::update(s, &who, id, patch(Some(json!({"api_key": "other"})), None)).await, "locked");
    // What isn't locked stays the owner's.
    integrations::update(s, &who, id, patch(Some(json!({"safesearch": true})), None)).await.unwrap();
    // The policy's own row can't be edited as if it were a connection.
    assert!(integrations::remove(s, &admin(), "talos", "policy:brave_search").await.is_err());
    // Turning the addon off for the whole install waits for the policy too.
    assert!(install::set_kind(s, &admin(), "brave_search", false).await.is_err());

    // The same through the agent itself, which may otherwise manage its own addons.
    integrations::set_grants(s, &admin(), "iris", &[(IntegrationFamily::Addon, true)]).await.unwrap();
    // A grant reaches the running agent by an event.
    tokio::time::sleep(Duration::from_millis(500)).await;
    for code in [
        format!("delete_integration(id='{id}')"),
        format!("update_integration(id='{id}', enabled=False)"),
        format!("update_integration(id='{id}', settings={{'api_key': 'other'}})"),
    ] {
        let reply = w.run("iris", &code).await;
        assert!(reply.contains("administrator"), "{code}: {reply}");
    }

    // The owner's own key was kept underneath, and is in force again without the policy.
    w.policy(ConnectionPolicy::new(PolicySubject::addon("brave_search"))).await.unwrap();
    let kept = w.runtime.deps().storage.get_integration(id).await;
    assert_eq!(kept.unwrap().unwrap().settings["api_key"], "own-key");
    assert!(!w.has_tool("talos", "brave_search_web").await);
    w.runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_required_server_that_is_down_costs_only_its_tools() {
    let Some(w) = World::start().await else { return };
    let s = &w.services;
    let wiki = NewServer {
        name: "wiki".into(),
        description: "Pages".into(),
        settings: json!({"transport": "http", "uri": "http://127.0.0.1:9/mcp"}),
        enabled: true,
    };
    let wiki = install::create_server(s, &admin(), wiki).await.unwrap().id;
    let subject = || PolicySubject::server(&wiki);

    let own = integrations::CreateIntegration {
        kind: "mcp".into(),
        name: "wiki".into(),
        settings: json!({"transport": "http", "uri": "http://127.0.0.1:9/own"}),
        enabled: true,
    };
    let own = integrations::create(s, &owner(), "iris", own).await.unwrap().integration;
    let check = install::check_policy(s, &admin(), of(subject(), Availability::Required)).await.unwrap();
    assert_eq!((check.agents_covered, check.agents_gained, check.names_in_the_way), (2, 2, 1));
    assert!(w.policy(of(subject(), Availability::Required)).await.is_err(), "a name is in the way");
    integrations::remove(s, &owner(), "iris", &own.id).await.unwrap();
    w.policy(of(subject(), Availability::Required)).await.unwrap();

    refused(integrations::set_global_server(s, &owner(), "iris", &wiki, false).await, "required");
    let again = integrations::CreateIntegration {
        kind: "mcp".into(),
        name: "wiki".into(),
        settings: json!({"transport": "http", "uri": "http://127.0.0.1:9/own"}),
        enabled: true,
    };
    refused(integrations::create(s, &owner(), "iris", again).await, "required");
    let off = ServerPatch { enabled: Some(false), ..Default::default() };
    assert!(install::update_server(s, &admin(), &wiki, off).await.is_err());
    assert!(install::delete_server(s, &admin(), &wiki, true).await.is_err());

    let reply = tokio::time::timeout(Duration::from_secs(45), w.run("iris", "1 + 1")).await.expect("the turn runs on");
    assert!(reply.contains('2'), "{reply}");
    w.runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_administrator_sets_a_policy() {
    let Some(w) = World::start().await else { return };
    let shell = || of(PolicySubject::addon("shell"), Availability::Required);
    let forbidden = install::set_policy(&w.services, &owner(), shell()).await;
    assert!(matches!(forbidden, Err(ServiceError::MissingPermission { .. })), "{forbidden:?}");
    assert!(install::get_policy(&w.services, &owner(), PolicySubject::addon("shell")).await.is_err());
    assert!(w.policy(of(PolicySubject::addon("telegram"), Availability::Required)).await.is_err());
    assert!(matches!(
        w.policy(of(PolicySubject::addon("nope"), Availability::Required)).await,
        Err(ServiceError::NotFound(_))
    ));

    // Sharing a secret takes the right to manage secrets as well.
    w.share_the_key().await;
    let without = person("jo", &[perm::SETTINGS_INTEGRATIONS]);
    assert!(install::set_policy(&w.services, &without, brave(Availability::Default)).await.is_err());
    w.runtime.shutdown().await.unwrap();
}

/// An agent that can't tell what it was given or forbidden does nothing until it can.
#[tokio::test(flavor = "multi_thread")]
async fn no_work_starts_while_the_policy_cannot_be_read() {
    let Some(w) = World::start().await else { return };
    assert!(w.run("talos", "1 + 1").await.contains('2'));
    w.policy(of(PolicySubject::addon("http"), Availability::Required)).await.unwrap();
    let db = w._dir.path().join(".runtime").join("vizier.db");
    let sql = |sql: &str| {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.busy_timeout(Duration::from_secs(5)).unwrap();
        conn.execute_batch(sql).unwrap();
    };
    // A change the agent has not taken in yet, and then policies that can't be read.
    sql("ALTER TABLE connection_policy RENAME TO connection_policy_away");
    sql("INSERT INTO install_integration_event (subject, subject_id, subject_name, actor, action, fields, at) \
         SELECT subject, subject_id, subject_name, actor, action, fields, at FROM install_integration_event LIMIT 1");
    let refusal = w.try_run("talos", "1 + 1").await.expect_err("nothing starts");
    assert!(refusal.contains("Try again in a moment"), "{refusal}");
    sql("ALTER TABLE connection_policy_away RENAME TO connection_policy");
    assert!(w.run("talos", "1 + 1").await.contains('2'), "and it works again without a restart");
    w.runtime.shutdown().await.unwrap();
}

/// Installs plugins, and nothing else.
fn installer() -> Principal {
    person("petra", &[perm::SETTINGS_PLUGINS])
}

impl World {
    /// Where each start of the test plugin leaves a line.
    fn mark(&self) -> PathBuf {
        self._dir.path().join("starts")
    }

    fn starts(&self) -> usize {
        std::fs::read_to_string(self.mark()).unwrap_or_default().lines().count()
    }

    fn folder(&self) -> PathBuf {
        self._dir.path().join("package")
    }

    /// The test plugin as `echo`, in the same folder each time.
    fn package(&self, version: &str, more: &str) -> PluginSource {
        test_plugin::package(&self.folder(), "echo", version, more, &self.mark());
        PluginSource::Folder { path: self.folder().to_string_lossy().into_owned() }
    }

    async fn settled(&self, id: &str) -> plugins::InstallView {
        for _ in 0..600 {
            let install = plugins::get_install(&self.services, &installer(), id).await.unwrap();
            if !install.state.is_running() {
                return install;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the install never settles");
    }

    async fn review(&self, source: Option<PluginSource>, update: Option<&str>) -> plugins::InstallView {
        let body = plugins::StartInstall { source, update: update.map(str::to_string) };
        let install = plugins::start_install(&self.services, &installer(), body).await.unwrap();
        self.settled(&install.id).await
    }

    async fn approve(&self, install: &plugins::InstallView) -> plugins::InstallView {
        assert_eq!(install.state, InstallState::Review, "{:?}", install.problem);
        let body = plugins::ApproveInstall {
            fingerprint: install.fingerprint.clone().unwrap(),
            settings: Default::default(),
            limits: None,
        };
        plugins::approve(&self.services, &installer(), &install.id, body).await.unwrap();
        self.settled(&install.id).await
    }

    async fn install(&self, version: &str, more: &str) {
        let review = self.review(Some(self.package(version, more)), None).await;
        let done = self.approve(&review).await;
        assert_eq!(done.state, InstallState::Ready, "{:?}", done.problem);
        self.is(version, |health| health.is_ready()).await;
    }

    async fn update(&self, version: &str, more: &str) -> plugins::InstallView {
        self.package(version, more);
        let review = self.review(None, Some("echo")).await;
        self.approve(&review).await
    }

    /// Wait until version `version` is on and its health is as `check` wants it.
    async fn is(&self, version: &str, check: impl Fn(&PluginHealth) -> bool) {
        let mut last = None;
        for _ in 0..600 {
            let seen = plugins::get(&self.services, &installer(), "echo").await.unwrap();
            if seen.current.version == version && check(&seen.plugin.health) {
                return;
            }
            last = Some((seen.current.version, seen.plugin.health));
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("version {version} never got there: {last:?}");
    }

    async fn give(&self, agent: &str, settings: Value) {
        let addon = integrations::CreateIntegration { kind: "echo".into(), name: "Echo".into(), settings, enabled: true };
        integrations::create(&self.services, &admin(), agent, addon).await.unwrap();
    }

    /// What the plugin was told with a call of `agent`.
    async fn echo(&self, agent: &str) -> Value {
        let reply = self.run(agent, "import json\nprint('<<' + json.dumps(echo_echo(text='hi')) + '>>')").await;
        let found = reply.split_once("<<").and_then(|(_, rest)| rest.split_once(">>"));
        let text = found.unwrap_or_else(|| panic!("{agent} got no answer: {reply}")).0;
        // The reply shows the output as the JSON string it is in.
        serde_json::from_str(text)
            .or_else(|_| serde_json::from_str::<String>(&format!("\"{text}\"")).and_then(|text| serde_json::from_str(&text)))
            .unwrap_or_else(|e| panic!("{e}: {reply}"))
    }
}

const TOOLS: &str = "tools: {}\nsettings:\n  - { key: tone, label: Tone, type: string }\n  - { key: key, label: Key, type: secret }\n";

#[tokio::test(flavor = "multi_thread")]
async fn an_approved_plugin_serves_every_agent_with_its_own_settings() {
    let Some(w) = World::start().await else { return };
    let review = w.review(Some(w.package("1.0.0", TOOLS)), None).await;
    assert_eq!(review.state, InstallState::Review, "{:?}", review.problem);
    w.run("talos", "1").await;
    assert_eq!(w.starts(), 0, "nothing of it runs before a person approves it");
    assert!(!w.has_tool("talos", "echo_echo").await);
    assert_eq!(w.approve(&review).await.state, InstallState::Ready);
    w.is("1.0.0", |health| health.is_ready()).await;
    assert!(!w.has_tool("talos", "echo_echo").await, "installing it gives it to nobody");

    let agents: Vec<String> = (0..50).map(|n| format!("agent-{n}")).collect();
    futures::future::join_all(agents.iter().map(async |agent| {
        w.create(agent, None).await;
        w.give(agent, json!({ "tone": format!("tone of {agent}"), "key": format!("key of {agent}") })).await;
    }))
    .await;
    let starts = w.starts();
    let answers = futures::future::join_all(agents.iter().map(|agent| w.echo(agent))).await;
    for (agent, answer) in agents.iter().zip(&answers) {
        let told = &answer["vizier"];
        assert_eq!(told["agent"]["id"], json!(agent));
        assert_eq!(told["settings"], json!({ "tone": format!("tone of {agent}"), "key": format!("key of {agent}") }));
        assert_eq!(answer["process"], answers[0]["process"], "one program serves them all");
    }
    assert_eq!(w.starts(), starts);
    assert!(!w.has_tool("iris", "echo_echo").await);
    w.runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_uploaded_archive_is_the_same_plugin_as_its_folder() {
    let Some(w) = World::start().await else { return };
    let folder = w.review(Some(w.package("1.0.0", TOOLS)), None).await;
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(vec![], flate2::Compression::fast()));
    tar.append_dir_all("echo-1.0.0", w.folder()).unwrap();
    let bytes = bytes::Bytes::from(tar.into_inner().unwrap().finish().unwrap());
    let body = Box::pin(futures::stream::iter([Ok(bytes)]));
    let stored = files::upload_stream(&w.services, &installer(), "echo.tar.gz".into(), body).await.unwrap();
    let file = stored.url.rsplit('/').next().unwrap().to_string();
    let archive = w.review(Some(PluginSource::Upload { file }), None).await;
    assert_eq!(archive.state, InstallState::Review, "{:?}", archive.problem);
    assert_eq!(archive.fingerprint, folder.fingerprint);
    assert_eq!(w.approve(&archive).await.state, InstallState::Ready);
    w.give("talos", json!({ "tone": "calm" })).await;
    w.is("1.0.0", |health| health.is_ready()).await;
    assert_eq!(w.echo("talos").await["vizier"]["settings"]["tone"], "calm");
    w.runtime.shutdown().await.unwrap();
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_build_that_fails_says_why_and_leaves_the_installed_version() {
    let Some(w) = World::start().await else { return };
    w.install("1.0.0", TOOLS).await;
    w.give("talos", json!({ "tone": "calm" })).await;
    let builds = [
        ("1.1.0", "echo it needs a compiler; exit 2", "2"),
        // Nobody is there to answer a question, so it ends at once.
        ("1.2.0", "read answer || { echo nobody answers; exit 3; }", "3"),
        ("1.3.0", "echo going on; sleep 600", "2 seconds"),
    ];
    for (version, script, why) in builds {
        let build = format!("{TOOLS}build: {{ commands: [[sh, -c, {}]], timeout: 2s }}\n", json!(script));
        let failed = w.update(version, &build).await;
        let problem = failed.problem.expect("it fails");
        assert_eq!((failed.state, problem.code.as_str()), (InstallState::Failed, "build_failed"), "{problem:?}");
        assert!(problem.message.contains(why), "{version}: {}", problem.message);
        let output = plugins::install_output(&w.services, &installer(), &failed.id, 0).await.unwrap();
        assert!(!output.text.is_empty());
        assert_eq!(w.echo("talos").await["vizier"]["settings"]["tone"], "calm", "after {version}");
    }
    w.is("1.0.0", |health| health.is_ready()).await;
    w.runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_that_keeps_crashing_costs_agents_only_its_tools() {
    let Some(w) = World::start().await else { return };
    w.install("1.0.0", TOOLS).await;
    w.give("talos", json!({})).await;
    let before = w.starts();
    for crash in 1..=4 {
        let reply = w.run("talos", "echo_crash()").await;
        assert!(reply.contains("Test echo"), "the agent is told which plugin it is: {reply}");
        assert!(w.run("iris", "1 + 1").await.contains('2'), "another agent goes on");
        w.is("1.0.0", |health| health.is_ready()).await;
        assert_eq!(w.starts(), before + crash, "started once for each crash");
    }
    w.echo("talos").await;
    w.runtime.shutdown().await.unwrap();
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_program_is_named_before_anything_runs() {
    use std::os::unix::fs::PermissionsExt;
    // Programs are looked for in the search path, which only a process of its own can change
    // without changing it for the other tests.
    let Ok(bin) = std::env::var("PLUGINS_E2E_BIN").map(PathBuf::from) else {
        let bin = tempfile::tempdir().unwrap();
        let path = std::env::join_paths(
            std::iter::once(bin.path().to_path_buf()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        );
        let alone = ["--exact", "a_missing_program_is_named_before_anything_runs", "--nocapture"];
        let done = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args(alone)
            .env("PATH", path.unwrap())
            .env("PLUGINS_E2E_BIN", bin.path())
            .status();
        assert!(done.await.unwrap().success());
        return;
    };
    let Some(w) = World::start().await else { return };
    let needs = |command: &str, more: &str| {
        format!("{TOOLS}requires: {{ programs: [{{ name: Helper, check: [{command}, --version]{more} }}] }}\n")
    };
    let blocked = w.review(Some(w.package("1.0.0", &needs("no-such-program", ""))), None).await;
    let review = blocked.review.as_ref().unwrap();
    assert_eq!(review.programs[0].state, ProgramState::Missing);
    assert_eq!(review.blocked_by, [Blocker::Programs]);
    let body = plugins::ApproveInstall {
        fingerprint: blocked.fingerprint.clone().unwrap(),
        settings: Default::default(),
        limits: None,
    };
    assert!(plugins::approve(&w.services, &installer(), &blocked.id, body).await.is_err());

    let optional = w.review(Some(w.package("1.0.0", &needs("no-such-program", ", optional: true"))), None).await;
    assert!(optional.review.unwrap().blocked_by.is_empty(), "it can do without");

    // One that is there now and has its version read, which runs it, only after the approval.
    let program = bin.join("vizier-test-helper");
    let asked = w._dir.path().join("asked");
    std::fs::write(&program, format!("#!/bin/sh\necho asked >> {}\necho helper 2.1.0\n", asked.display())).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let review = w.review(Some(w.package("1.0.0", &needs("vizier-test-helper", ", version: '>=2'"))), None).await;
    assert_eq!(review.review.as_ref().unwrap().programs[0].state, ProgramState::Unchecked);
    assert!(!asked.exists() && w.starts() == 0, "nothing was run before the approval");
    assert_eq!(w.approve(&review).await.state, InstallState::Ready);
    assert!(asked.exists());
    w.is("1.0.0", |health| health.is_ready()).await;

    // Taken away after installing: known at its next start, and good again once it is back.
    let away = w._dir.path().join("away");
    std::fs::rename(&program, &away).unwrap();
    plugins::restart(&w.services, &installer(), "echo").await.unwrap();
    w.is("1.0.0", |health| *health == PluginHealth::Unmet { programs: vec!["Helper".into()] }).await;
    std::fs::rename(&away, &program).unwrap();
    plugins::restart(&w.services, &installer(), "echo").await.unwrap();
    w.is("1.0.0", |health| health.is_ready()).await;
    w.runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_shows_what_is_new_and_going_back_needs_no_build() {
    let Some(w) = World::start().await else { return };
    w.install("1.0.0", TOOLS).await;
    w.give("talos", json!({ "tone": "calm", "key": "k-1" })).await;
    w.package("1.1.0", &format!("{TOOLS}permissions: {{ network: [api.example.com] }}\n"));
    let review = w.review(None, Some("echo")).await;
    let changes = serde_json::to_string(&review.review.as_ref().unwrap().changes).unwrap();
    assert!(changes.contains("api.example.com"), "{changes}");
    assert_eq!(w.approve(&review).await.state, InstallState::Ready);
    w.is("1.1.0", |health| health.is_ready()).await;
    w.echo("talos").await;

    let began = std::time::Instant::now();
    plugins::go_back(&w.services, &installer(), "echo").await.unwrap();
    w.is("1.0.0", |health| health.is_ready()).await;
    assert_eq!(w.echo("talos").await["vizier"]["settings"]["tone"], "calm");
    assert!(began.elapsed() < Duration::from_secs(30));

    // One that doesn't start is never switched to.
    let failed = w.update("1.2.0", "tools: { only: [nothing] }\n").await;
    assert_eq!(failed.problem.unwrap().code, "start_failed");
    w.is("1.0.0", |health| health.is_ready()).await;

    // Removed, its agents lose its tools and nothing else; what they set is there when it returns.
    let refused = plugins::remove(&w.services, &installer(), "echo", None).await.unwrap_err();
    let ServiceError::Conflict { data: Some(data), .. } = refused else { panic!("{refused:?}") };
    assert_eq!(data["agents"], 1);
    plugins::remove(&w.services, &installer(), "echo", data["confirm"].as_str()).await.unwrap();
    assert!(!w.has_tool("talos", "echo_echo").await);
    assert!(plugins::get(&w.services, &installer(), "echo").await.is_err());
    w.install("1.0.0", TOOLS).await;
    assert_eq!(w.echo("talos").await["vizier"]["settings"], json!({ "tone": "calm", "key": "k-1" }));
    w.runtime.shutdown().await.unwrap();
}

impl World {
    /// Install the example `name` and give it to talos.
    async fn example(&self, name: &str, settings: Value) {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins").join(name);
        let id = std::fs::read_to_string(path.join("vizier-plugin.yaml")).unwrap();
        let id = id.lines().find_map(|line| line.strip_prefix("id: ")).unwrap().to_string();
        let source = PluginSource::Folder { path: path.canonicalize().unwrap().to_string_lossy().into_owned() };
        let review = self.review(Some(source), None).await;
        let done = self.approve(&review).await;
        assert_eq!(done.state, InstallState::Ready, "{name}: {:?}", done.problem);
        for _ in 0..300 {
            if plugins::get(&self.services, &installer(), &id).await.unwrap().plugin.health.is_ready() {
                let addon = integrations::CreateIntegration { kind: id.clone(), name: id.clone(), settings, enabled: true };
                integrations::create(&self.services, &admin(), "talos", addon).await.unwrap();
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("{name} never gets ready");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_examples_that_add_tools_work_as_they_are() {
    let Some(w) = World::start().await else { return };
    w.example("words", json!({ "left_out": ["the"] })).await;
    let reply = w.run("talos", "print(words_most_used(text='The cat and the cat.', most=1))").await;
    assert!(reply.contains("[{'times': 2, 'word': 'cat'}]"), "{reply}");
    let reply = w.run("talos", "words_most_used(most=0)").await;
    assert!(reply.contains("can't be called like that"), "{reply}");
    if std::process::Command::new("python3").arg("--version").output().is_ok() {
        w.example("server", json!({ "count_blank_lines": false })).await;
        let reply = w.run("talos", "print(word_count_word_count(text='a b\\n\\nc')['lines'])").await;
        assert!(reply.contains('2'), "{reply}");
    }
    w.runtime.shutdown().await.unwrap();
}
