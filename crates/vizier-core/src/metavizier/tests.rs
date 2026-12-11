use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

use super::*;
use crate::{
    access::Caller,
    agents::{asker::Asker, tools::ToolContext},
    config::VizierConfig,
    integrations::service::{self as integrations, Actor, IntegrationPatch, NewIntegration},
    metavizier::record::{Done, recorded},
    schema::{
        Preset, RequestSender, Share, VizierChannelId, VizierRequest, VizierRequestContent, VizierSession,
        agent_change::AgentChangeAction,
    },
    service::ServiceError,
    storage::{agent_change::AgentChangeStorage, user::UserStorage},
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
            asker: Asker::from_request(&request),
            interactive: true,
            ..crate::agents::tools::tests_support::context(session)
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
