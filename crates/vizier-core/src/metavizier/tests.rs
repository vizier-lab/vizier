use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

use super::*;
use crate::{
    access::{AgentAction, Caller, allows},
    agents::{
        asker::Asker,
        tools::{
            ToolContext, VizierTool,
            metavizier::{AddIntegration, GetAgent, RequestDeletion, UpdateAgent},
        },
    },
    config::VizierConfig,
    integrations::service::{self as integrations, Actor, IntegrationPatch, NewIntegration},
    metavizier::record::{Done, recorded},
    schema::{
        NotificationFilter, Preset, RequestSender, Share, VizierChannelId, VizierRequest, VizierRequestContent, VizierSession,
        agent_change::AgentChangeAction,
    },
    service::{
        ServiceError,
        agent_patch::{AgentPatch, patch},
        integrations::{self as service, CreateIntegration},
    },
    storage::{agent_change::AgentChangeStorage, notification::NotificationStorage, user::UserStorage},
    tests_support::agent_config,
};

const SYSTEM: Actor<'static> =
    Actor::Person(Caller { user_id: "root", is_system: true, permissions: &[] });

/// `steward` has the addon, is owned by alice and shared with dave. Alice's role has metavizier,
/// dave's has nothing, and neither can see `bobs`.
struct Setup {
    deps: VizierDependencies,
    alice: String,
    dave: String,
    role: String,
    addon: String,
    _dir: tempfile::TempDir,
}

impl Setup {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig { workspace: dir.path().to_string_lossy().to_string(), ..Default::default() };
        let deps = VizierDependencies::new(config).await.unwrap();
        let storage = &deps.storage;
        let role = storage.create_role("maker", vec![perm::METAVIZIER.into()], false).await.unwrap().role_id;
        let plain = storage.create_role("plain", vec![], false).await.unwrap().role_id;
        let alice = storage.create_user("alice", "", &role).await.unwrap().user_id;
        let dave = storage.create_user("dave", "", &plain).await.unwrap().user_id;

        let mut steward = agent_config("Steward");
        steward.owner_id = Some(alice.clone());
        steward.shared_to = vec![Share::new(&dave, Preset::Chat)];
        storage.create_agent("steward", &steward).await.unwrap();
        for (id, owner) in [("research", alice.as_str()), ("bobs", "bob")] {
            let mut config = agent_config(id);
            config.owner_id = Some(owner.into());
            storage.create_agent(id, &config).await.unwrap();
        }
        let new = NewIntegration { kind: ID.into(), name: "Metavizier".into(), settings: json!({}), enabled: true };
        let addon = integrations::create(&deps, &SYSTEM, "steward", &steward, new).await.unwrap().id;
        Self { deps, alice, dave, role, addon, _dir: dir }
    }

    /// A call in a turn `user_id` opened in their own conversation with `steward`.
    fn asked_by(&self, user_id: &str) -> ToolContext {
        let request = VizierRequest {
            sender: Some(RequestSender { user_id: user_id.into(), limited: false }),
            content: VizierRequestContent::Chat("please".into()),
            ..Default::default()
        };
        let session = VizierSession("steward".into(), VizierChannelId::from_web("someone", "web"), Some("t".into()));
        ToolContext {
            handoff: Default::default(),
            asker: Asker::from_request(&request),
            interactive: true,
            ..crate::agents::tools::tests_support::context(session)
        }
    }

    /// Whether a tool does what `user_id` asks of it.
    async fn call<T>(&self, user_id: &str, tool: fn(VizierDependencies) -> T, args: serde_json::Value) -> bool
    where
        T: VizierTool,
        T::Input: serde::de::DeserializeOwned,
    {
        let args = serde_json::from_value(args).unwrap();
        tool(self.deps.clone()).call(args, &self.asked_by(user_id)).await.is_ok()
    }

    async fn clear_integrations(&self, agent_id: &str) {
        for integration in self.deps.storage.list_agent_integrations(agent_id).await.unwrap() {
            integrations::delete(&self.deps, &SYSTEM, &integration.id, None, &|_| true).await.unwrap();
        }
    }

    async fn refusal(&self, ctx: &ToolContext) -> String {
        acting(&self.deps, ctx).await.expect_err("refused").0
    }
}

#[tokio::test]
async fn it_acts_as_the_person_asking_with_their_own_access() {
    let setup = Setup::new().await;
    let acting = acting(&setup.deps, &setup.asked_by(&setup.alice)).await.unwrap();
    assert_eq!(acting.who.user_id, setup.alice);
    assert_eq!(acting.who.method, AuthMethod::OnBehalf { agent_id: "steward".into() });
    assert_eq!(acting.who.permissions, [perm::METAVIZIER]);
    assert_eq!((acting.agent_id.as_str(), acting.agent_name.as_str()), ("steward", "Agent Steward"));
}

#[tokio::test]
async fn each_thing_missing_is_refused_by_name() {
    let setup = Setup::new().await;

    let nobody = ToolContext { asker: Asker::default(), ..setup.asked_by(&setup.alice) };
    assert!(setup.refusal(&nobody).await.contains("when a person asks for it directly"));
    assert!(setup.refusal(&setup.asked_by(&setup.dave)).await.contains("doesn't include metavizier"));
    assert!(setup.refusal(&setup.asked_by("no-such-user")).await.contains("who is asking"));
}

/// A turn keeps its tools, so each call has to notice what was taken away since the last one.
#[tokio::test]
async fn what_is_taken_away_during_a_turn_applies_to_its_next_call() {
    let setup = Setup::new().await;
    let storage = &setup.deps.storage;
    let ctx = setup.asked_by(&setup.alice);
    acting(&setup.deps, &ctx).await.unwrap();

    storage.update_role(&setup.role, "maker", vec![]).await.unwrap();
    assert!(setup.refusal(&ctx).await.contains("doesn't include metavizier"));
    storage.update_role(&setup.role, "maker", vec![perm::METAVIZIER.into()]).await.unwrap();

    let turned = |enabled| IntegrationPatch { enabled: Some(enabled), ..Default::default() };
    integrations::update(&setup.deps, &SYSTEM, &setup.addon, turned(false), &|_| true).await.unwrap();
    assert!(setup.refusal(&ctx).await.contains("turned off"));
    integrations::update(&setup.deps, &SYSTEM, &setup.addon, turned(true), &|_| true).await.unwrap();

    let mut steward = storage.get_agent("steward").await.unwrap().unwrap();
    steward.owner_id = Some("bob".into());
    storage.update_agent("steward", &steward).await.unwrap();
    assert!(setup.refusal(&ctx).await.contains("can no longer use this agent"));
}

#[tokio::test]
async fn a_target_is_never_itself_and_an_unseen_one_reads_as_missing() {
    let setup = Setup::new().await;
    let acting = acting(&setup.deps, &setup.asked_by(&setup.alice)).await.unwrap();

    assert_eq!(target(&setup.deps, &acting, "research").await.unwrap().name, "Agent research");
    let refused = |id: &'static str| {
        let (deps, acting) = (&setup.deps, &acting);
        async move { target(deps, acting, id).await.expect_err("refused").0 }
    };
    assert!(refused("steward").await.contains("cannot manage itself"));
    assert_eq!(refused("bobs").await, "no agent 'bobs'");
    assert_eq!(refused("nothing").await, "no agent 'nothing'");
}

fn done() -> Done {
    Done {
        agent_id: "research".into(),
        agent_name: "research".into(),
        owner_id: Some("bob".into()),
        action: AgentChangeAction::Edited,
        target: None,
        fields: vec!["model".into()],
    }
}

#[tokio::test]
async fn a_change_is_recorded_with_who_asked_and_which_agent_did_it() {
    let setup = Setup::new().await;
    let acting = acting(&setup.deps, &setup.asked_by(&setup.alice)).await.unwrap();

    let (result, warning) = recorded(&setup.deps, &acting, async { Ok((7, done())) }).await.unwrap();
    assert_eq!((result, warning), (7, None));
    let failed = async { Err::<((), Done), _>(ServiceError::invalid("no")) };
    assert_eq!(recorded(&setup.deps, &acting, failed).await.unwrap_err().0, "no");

    let rows = setup.deps.storage.list_agent_changes(&setup.alice, false, None, None, 10).await.unwrap();
    assert_eq!(rows.len(), 1, "a change that failed leaves no row");
    let row = &rows[0];
    assert_eq!((row.asked_by_name.as_str(), row.via_agent_name.as_str()), ("alice", "Agent Steward"));
    assert_eq!((row.owner_id.as_deref(), row.fields.as_slice()), (Some("bob"), ["model".to_string()].as_slice()));
}

#[tokio::test]
async fn the_owner_is_told_unless_they_asked_themselves() {
    let setup = Setup::new().await;
    let acting = acting(&setup.deps, &setup.asked_by(&setup.alice)).await.unwrap();
    let told = |who: &str| {
        let (storage, who) = (setup.deps.storage.clone(), who.to_string());
        async move {
            let rows = storage.list_notifications(&who, &[], NotificationFilter::All, &[], None, 10).await.unwrap();
            rows.into_iter().map(|row| row.text).collect::<Vec<_>>()
        }
    };

    let own = Done { owner_id: Some(setup.alice.clone()), ..done() };
    recorded(&setup.deps, &acting, async { Ok(((), own)) }).await.unwrap();
    assert!(told(&setup.alice).await.is_empty());

    // Told although the agent is gone.
    let gone = Done { agent_id: "ledger".into(), agent_name: "Ledger".into(), action: AgentChangeAction::Deleted, ..done() };
    recorded(&setup.deps, &acting, async { Ok(((), gone)) }).await.unwrap();
    assert_eq!(told("bob").await, ["alice deleted Ledger through Agent Steward."]);
    assert!(told(&setup.alice).await.is_empty());
}

/// Asking an agent gets a person exactly what their own click would, whoever they are.
#[tokio::test]
async fn asking_through_the_agent_reaches_no_further_than_the_person() {
    let setup = Setup::new().await;
    let storage = &setup.deps.storage;
    let services = Services::new(setup.deps.clone());
    let mut research = storage.get_agent("research").await.unwrap().unwrap();
    let mut steward = storage.get_agent("steward").await.unwrap().unwrap();
    let mut people = vec![];
    for (name, preset) in [
        ("owner", None),
        ("chat", Some(Preset::Chat)),
        ("collaborator", Some(Preset::Collaborator)),
        ("full", Some(Preset::Full)),
        ("stranger", None),
        ("root", None),
    ] {
        let role = storage.create_role(name, vec![], name == "root").await.unwrap().role_id;
        let user = storage.create_user(name, "", &role).await.unwrap().user_id;
        steward.shared_to.push(Share::new(&user, Preset::Chat));
        if let Some(preset) = preset {
            research.shared_to.push(Share::new(&user, preset));
        } else if name == "owner" {
            research.owner_id = Some(user.clone());
        }
        people.push((name, role, user));
    }
    storage.update_agent("steward", &steward).await.unwrap();
    storage.update_agent("research", &research).await.unwrap();

    let reach: [&[&str]; 3] = [&[], &[perm::VIEW_ALL], &[perm::MANAGE_ALL]];
    let limits: [&[&str]; 4] = [&[], &[perm::INTEGRATIONS], &[perm::SHELL], &[perm::INTEGRATIONS, perm::SHELL]];
    let (mut allowed, mut refused) = (0, 0);
    for (name, role, user) in &people {
        for (reach, limits) in reach.iter().flat_map(|reach| limits.iter().map(move |limits| (reach, limits))) {
            let permissions: Vec<String> =
                [perm::METAVIZIER].iter().chain(*reach).chain(*limits).map(|p| p.to_string()).collect();
            storage.update_role(role, name, permissions.clone()).await.unwrap();
            let direct = services.resolve(user, AuthMethod::Jwt).await.unwrap();
            let agent = json!({ "agent_id": "research" });

            let mut checks = vec![];
            let itself = allows(&direct, &research, AgentAction::ViewConfig);
            checks.push(("read", itself, setup.call(user, GetAgent::new, agent.clone()).await));
            let itself = patch(&services, &direct, "research", AgentPatch::default()).await.is_ok();
            let changes = json!({ "agent_id": "research", "changes": {} });
            checks.push(("change", itself, setup.call(user, UpdateAgent::new, changes).await));
            let itself = allows(&direct, &research, AgentAction::Delete);
            let ids = json!({ "agent_ids": ["research"] });
            checks.push(("delete", itself, setup.call(user, RequestDeletion::new, ids).await));
            for (kind, settings) in [("brave_search", json!({ "api_key": "x" })), ("shell", json!({}))] {
                let new = CreateIntegration { kind: kind.into(), name: kind.into(), settings: settings.clone(), enabled: true };
                let itself = service::create(&services, &direct, "research", new).await;
                setup.clear_integrations("research").await;
                let add = json!({ "agent_id": "research", "kind": kind, "name": kind, "settings": settings });
                checks.push((kind, itself.is_ok(), setup.call(user, AddIntegration::new, add).await));
                setup.clear_integrations("research").await;
            }
            for (what, itself, through_the_agent) in checks {
                assert_eq!(through_the_agent, itself, "{name} with {permissions:?}: {what}");
                if itself { allowed += 1 } else { refused += 1 }
            }
        }
    }
    assert!(allowed > 50 && refused > 50, "the table covers both answers: {allowed}, {refused}");
}

/// A tool call cut off at its time limit drops what it was waiting for.
#[tokio::test]
async fn a_change_whose_call_was_cut_off_still_finishes_and_is_recorded() {
    let setup = Setup::new().await;
    let acting = acting(&setup.deps, &setup.asked_by(&setup.alice)).await.unwrap();
    let go = Arc::new(tokio::sync::Notify::new());

    let release = go.clone();
    let slow = recorded(&setup.deps, &acting, async move {
        release.notified().await;
        Ok(((), done()))
    });
    assert!(tokio::time::timeout(Duration::from_millis(50), slow).await.is_err(), "the call was cut off");

    go.notify_one();
    for _ in 0..100 {
        let rows = setup.deps.storage.list_agent_changes(&setup.alice, false, None, None, 10).await.unwrap();
        if rows.len() == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the change was lost with the call");
}

#[tokio::test]
async fn install_integrations_stop_it_for_every_agent_during_a_turn() {
    let setup = Setup::new().await;
    let ctx = setup.asked_by(&setup.alice);
    acting(&setup.deps, &ctx).await.unwrap();
    crate::integrations::install::set_kind_on(&setup.deps, &SYSTEM, ID, false).await.unwrap();
    assert!(setup.refusal(&ctx).await.contains("turned off"));
    crate::integrations::install::set_kind_on(&setup.deps, &SYSTEM, ID, true).await.unwrap();
    acting(&setup.deps, &ctx).await.unwrap();
}

/// What an administrator decided holds for a person's words as it does for their clicks.
#[tokio::test]
async fn what_an_administrator_required_or_locked_is_refused_through_the_agent() {
    use crate::{
        agents::tools::metavizier::{ChangeIntegration, ConnectAgentGlobalServer, RemoveIntegration},
        integrations::install,
        schema::policy::{Availability, ConnectionPolicy, HeldSetting, Hold, PolicySubject},
    };
    let setup = Setup::new().await;
    setup.deps.storage.update_role(&setup.role, "maker", vec![perm::METAVIZIER.into(), perm::INTEGRATIONS.into()]).await.unwrap();
    let services = Services::new(setup.deps.clone());
    let alice = services.resolve(&setup.alice, AuthMethod::Jwt).await.unwrap();
    let mut ids = vec![];
    for (kind, settings) in [("http", json!({})), ("brave_search", json!({ "api_key": "x" }))] {
        let new = CreateIntegration { kind: kind.into(), name: kind.into(), settings, enabled: true };
        ids.push(service::create(&services, &alice, "research", new).await.unwrap().integration.id);
    }
    let server = install::NewServer {
        name: "wiki".into(),
        description: String::new(),
        settings: json!({ "transport": "http", "uri": "http://127.0.0.1:9/mcp" }),
        enabled: true,
    };
    let server = install::create_server(&setup.deps, &SYSTEM, server).await.unwrap();
    for subject in [PolicySubject::addon("http"), PolicySubject::server(&server.id)] {
        let mut policy = ConnectionPolicy::new(subject);
        policy.all.availability = Availability::Required;
        install::set_policy(&setup.deps, &SYSTEM, policy).await.unwrap();
    }
    let mut locked = ConnectionPolicy::new(PolicySubject::addon("brave_search"));
    locked.all.settings.insert("safesearch".into(), HeldSetting { hold: Hold::Locked, value: json!(true) });
    install::set_policy(&setup.deps, &SYSTEM, locked).await.unwrap();

    let on = |id: &str, more: serde_json::Value| {
        let mut args = json!({ "agent_id": "research", "id": id });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        args
    };
    let who = &setup.alice;
    assert!(!setup.call(who, RemoveIntegration::new, on(&ids[0], json!({}))).await);
    assert!(!setup.call(who, ChangeIntegration::new, on(&ids[0], json!({ "enabled": false }))).await);
    assert!(!setup.call(who, ChangeIntegration::new, on(&ids[1], json!({ "settings": { "safesearch": false } }))).await);
    let disconnect = json!({ "agent_id": "research", "name": "wiki", "connected": false });
    assert!(!setup.call(who, ConnectAgentGlobalServer::new, disconnect).await);
    // The rest is still theirs to change.
    assert!(setup.call(who, ChangeIntegration::new, on(&ids[1], json!({ "settings": { "api_key": "y" } }))).await);
    assert!(setup.call(who, RemoveIntegration::new, on(&ids[1], json!({}))).await);
}
