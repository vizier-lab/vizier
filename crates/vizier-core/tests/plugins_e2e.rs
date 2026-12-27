//! What an administrator sets up for many agents at once, end to end: through the services a
//! person's page calls, and through agents that then work with it.

mod common;

use std::time::Duration;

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
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{
        AgentCommand, AgentCommandResult, IntegrationFamily, VizierChannelId, VizierSession,
        policy::{Availability, ConnectionPolicy, HeldSetting, Hold, PolicySubject},
        provider::{ProviderCredentials, ProviderEntry},
    },
    service::{ServiceError, Services, global_secrets, install_integrations as install, integrations},
    storage::{integration::IntegrationStorage, provider::ProviderStorage, user::Role},
};

const KEY: &str = "BSA-shared-key-7731";
const KEY_NAME: &str = "BRAVE_SHARED";

fn person(id: &str, permissions: &[&str]) -> Principal {
    let permissions: Vec<String> = permissions.iter().map(|p| p.to_string()).collect();
    let role = Role {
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
