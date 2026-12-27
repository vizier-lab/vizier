//! The agent host, tested on its own.
//!
//! The host is built from a bus handle, a storage handle and the list of agents it is told
//! to hold. No gateway is running here, and no other role: the host answers for the agents
//! it holds and refuses the ones it does not.

use vizier_core::agents::AgentHost;
use vizier_core::agents_client::{
    AgentUnavailable, AgentUnavailableReason, AgentsClient, LocalAgentsClient, availability,
};
use vizier_core::config::VizierConfig;
use vizier_core::dependencies::VizierDependencies;
use vizier_core::schema::{AgentCommand, AgentHealthStatus, AgentRunState};

/// An agent's configuration, built the way the engine's own tests build one.
fn config(name: &str) -> vizier_core::schema::AgentConfig {
    serde_json::from_value(serde_json::json!({
        "name": name, "owner_id": null, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap()
}

/// The dependencies, with one stored agent.
async fn deps_with(agent_id: &str) -> (VizierDependencies, tempfile::TempDir) {
    use vizier_core::storage::agent::AgentStorage;
    let dir = tempfile::tempdir().unwrap();
    let config = VizierConfig {
        workspace: dir.path().to_string_lossy().to_string(),
        ..Default::default()
    };
    let deps = VizierDependencies::new(config).await.unwrap();
    deps.storage.create_agent(agent_id, &config_for(agent_id)).await.unwrap();
    (deps, dir)
}

/// The configuration for `agent_id`.
fn config_for(agent_id: &str) -> vizier_core::schema::AgentConfig {
    config(agent_id)
}

/// The host holds the agent it was told to hold, and answers for it.
#[tokio::test]
async fn the_host_answers_for_the_agent_it_holds() {
    let (deps, _dir) = deps_with("alpha").await;
    let mut host = AgentHost::new(deps.clone(), vec!["alpha".into()]).await.unwrap();
    let running = tokio::spawn(async move { host.run().await });

    // The seam reaches the agent over the bus, exactly as it would in the server.
    let client = LocalAgentsClient::new(deps.transport.clone());
    let health = client.health("alpha").await.expect("the host answers");
    // The answer is about the agent the host holds. Its run state is the supervisor's:
    // this test has no provider, so the agent is still building.
    assert_eq!(health.agent_id, "alpha");
    assert_ne!(health.state, AgentRunState::Stopped, "{health:?}");

    running.abort();
}

/// The host refuses an agent it does not hold: it never builds the agent on the spot.
#[tokio::test]
async fn the_host_refuses_an_agent_it_does_not_hold() {
    use vizier_core::storage::agent::AgentStorage;
    let (deps, _dir) = deps_with("alpha").await;
    // "ghost" was never stored, and the host was never told to hold it.
    let mut host = AgentHost::new(deps.clone(), vec!["alpha".into()]).await.unwrap();
    let running = tokio::spawn(async move { host.run().await });

    let client = LocalAgentsClient::new(deps.transport.clone());
    let error = client
        .health("ghost")
        .await
        .expect_err("an agent the host does not hold is unavailable");
    let failure = AgentUnavailable::parse(&error.0).expect("an availability failure");
    assert_eq!(failure.reason, AgentUnavailableReason::NoOwner);
    assert_eq!(failure.agent_id, "ghost");

    // And it was not built on the spot: nothing was stored for it.
    assert!(
        deps.storage.get_agent("ghost").await.unwrap().is_none(),
        "the host never built the agent it does not hold"
    );

    running.abort();
}

/// The host publishes the health view of the agents it holds, so a gateway can read it.
#[tokio::test]
async fn the_host_publishes_the_health_view_of_the_agent_it_holds() {
    let (deps, _dir) = deps_with("alpha").await;
    let mut host = AgentHost::new(deps.clone(), vec!["alpha".into()]).await.unwrap();
    let running = tokio::spawn(async move { host.run().await });

    // The view is published on take; give the write its turn.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let view = vizier_core::agents::views::read_health(&deps, "alpha")
        .await
        .expect("the host published the health view");
    assert_eq!(view.agent_id, "alpha");

    running.abort();
}

/// The two availability reasons are told apart by the bus's own failures.
#[test]
fn the_two_reasons_are_told_apart() {
    let no_owner = availability("alpha", vizier_schema::BusError::NoResponders);
    let owner_lost = availability("alpha", vizier_schema::BusError::Timeout);
    let no_owner = AgentUnavailable::parse(&no_owner.0).expect("a reason");
    let owner_lost = AgentUnavailable::parse(&owner_lost.0).expect("a reason");
    assert_eq!(no_owner.reason, AgentUnavailableReason::NoOwner);
    assert_eq!(owner_lost.reason, AgentUnavailableReason::OwnerLost);
}

/// A command about an agent the host does not hold is not answered at all.
#[tokio::test]
async fn a_command_for_an_agent_the_host_does_not_hold_is_not_answered() {
    let (deps, _dir) = deps_with("alpha").await;
    let mut host = AgentHost::new(deps.clone(), vec!["alpha".into()]).await.unwrap();
    let running = tokio::spawn(async move { host.run().await });

    // The bus finds nobody subscribed to the ghost's subject: the host subscribed only for
    // the agent it holds.
    let (tx, rx) = tokio::sync::oneshot::channel();
    let error = deps
        .transport
        .send_agent_command_to(
            "ghost",
            AgentCommand::AgentHealth { agent_id: "ghost".into(), resp: tx },
            std::time::Duration::from_secs(5),
        )
        .await
        .expect_err("nobody is subscribed to a ghost's command subject");
    assert!(
        error.to_string().contains("no responders"),
        "{error}"
    );
    // The slot was never filled.
    assert!(rx.await.is_err());

    running.abort();
}

/// Creating an agent adds no addon to it: what it can use is chosen from its Addons page, not
/// seeded by creation. The enrolled Office addon is one
/// another agent already holds, so the create is the only thing that could add one.
#[cfg(feature = "addon-documents")]
#[tokio::test]
async fn a_created_agent_gets_no_addon_of_its_own() {
    use vizier_core::schema::{EventAction, EventDraft, Integration, IntegrationFamily, Requester};
    use vizier_core::storage::integration::IntegrationStorage;

    let (deps, _dir) = deps_with("alpha").await;
    deps.storage
        .save_integration(
            &Integration {
                id: "office-1".into(),
                kind: "office".into(),
                family: IntegrationFamily::Addon,
                name: "Office".into(),
                settings: serde_json::json!({}),
                enabled: true,
                creator: Some(Requester::User("p".into())),
                agents: vec![],
                created_at: vizier_core::time::now(),
                updated_at: vizier_core::time::now(),
                global: false,
                secret_values: Default::default(),
            },
            Some("alpha"),
            &[EventDraft::new(Requester::User("p".into()), EventAction::Created)],
        )
        .await
        .unwrap();

    let mut host = AgentHost::new(deps.clone(), vec!["alpha".into()]).await.unwrap();
    let running = tokio::spawn(async move { host.run().await });

    let client = LocalAgentsClient::new(deps.transport.clone());
    client
        .create("beta", config_for("beta"))
        .await
        .expect("the host creates the agent");

    let added = deps.storage.list_agent_integrations("beta").await.unwrap();
    assert!(added.is_empty(), "a new agent starts with no addons: {added:?}");
    // The other agent's addon is untouched by the create.
    let kept = deps.storage.list_agent_integrations("alpha").await.unwrap();
    assert_eq!(kept.len(), 1, "{kept:?}");

    running.abort();
}

/// The health the host answers with is the agent's own.
#[tokio::test]
async fn the_health_the_host_answers_carries_that_agents_id() {
    let (deps, _dir) = deps_with("alpha").await;
    let mut host = AgentHost::new(deps.clone(), vec!["alpha".into()]).await.unwrap();
    let running = tokio::spawn(async move { host.run().await });

    let client = LocalAgentsClient::new(deps.transport.clone());
    let health: AgentHealthStatus = client.health("alpha").await.unwrap();
    assert_eq!(health.agent_id, "alpha");
    // The host holds the agent, so it answers with a state for it rather than refusing.
    assert!(matches!(
        health.state,
        AgentRunState::Starting | AgentRunState::Running | AgentRunState::Failed
    ));

    running.abort();
}

/// A host releases an agent a newer owner has claimed:
/// its next fenced write is refused, the agent's channel is unregistered and its instance
/// stops, so a requester finds no owner here.
#[tokio::test]
async fn ownership_lost_releases_agent() {
    use vizier_core::schema::{SessionHistoryContent, VizierChannelId, VizierRequest, VizierSession};
    use vizier_core::storage::fence::{FenceStorage, Scope, is_ownership_lost};
    use vizier_core::storage::history::HistoryStorage;
    use vizier_core::storage::sqlite::SqlStorage;

    let dir = tempfile::tempdir().unwrap();
    let config = VizierConfig {
        workspace: dir.path().to_string_lossy().to_string(),
        ..Default::default()
    };
    let deps = VizierDependencies::new(config.clone()).await.unwrap();
    {
        use vizier_core::storage::agent::AgentStorage;
        deps.storage.create_agent("alpha", &config_for("alpha")).await.unwrap();
    }
    let mut host = AgentHost::new(deps.clone(), vec!["alpha".into()]).await.unwrap();
    let running = tokio::spawn(async move { host.run().await });

    // Another node of the same database claims the agent.
    let other = SqlStorage::new(vizier_core::storage::open_store(&config).unwrap());
    other.claim(&Scope::Agent("alpha".into()), "other", None).await.unwrap();

    // The host's next fenced write is refused.
    let session = VizierSession("alpha".into(), VizierChannelId::HTTP("u".into(), "t".into()), None);
    let err = deps
        .storage
        .save_session_history(
            session,
            SessionHistoryContent::Request(VizierRequest::default()),
        )
        .await
        .expect_err("a former owner's write is refused");
    assert!(is_ownership_lost(&err), "{err:#}");

    // The host lets the agent go: nobody here answers for it any more.
    let client = LocalAgentsClient::new(deps.transport.clone());
    let mut released = false;
    for _ in 0..50 {
        if let Err(error) = client.health("alpha").await {
            // While the release is under way the answer may be a timeout (owner lost); it ends
            // as no owner at all.
            let failure = AgentUnavailable::parse(&error.0).expect("an availability failure");
            if failure.reason == AgentUnavailableReason::NoOwner {
                released = true;
                break;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(released, "the agent was never released");
    running.abort();
}

/// An agent with dummyplug speech, or without either half.
fn speaking(agent_id: &str, stt: bool, tts: bool) -> vizier_core::schema::AgentConfig {
    let mut config = serde_json::to_value(config(agent_id)).unwrap();
    config["tools"]["stt"] = serde_json::json!({ "enabled": stt, "settings": { "provider": "dummyplug" } });
    config["tools"]["tts"] = serde_json::json!({ "enabled": tts, "settings": { "provider": "dummyplug" } });
    serde_json::from_value(config).unwrap()
}

/// Wait until the agent answers for its speech, whatever the answer is.
async fn hears(client: &LocalAgentsClient, call: &vizier_core::schema::VizierSession, recording: &vizier_core::schema::VizierAttachment) -> vizier_core::Result<String> {
    for _ in 0..200 {
        match client.transcribe(&call.0, call, recording).await {
            Err(e) if e.0.contains("still starting") => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
            answer => return answer,
        }
    }
    panic!("the agent never started");
}

/// The agent hears a stored recording and speaks, each recorded once in the call's conversation.
#[tokio::test]
async fn an_agent_hears_and_speaks_for_a_call() {
    use vizier_core::schema::{VizierAttachment, VizierAttachmentContent, VizierChannelId, VizierSession};
    use vizier_core::storage::agent::AgentStorage;
    use vizier_core::storage::usage::{UsageQuery, UsageStorage};

    let (deps, _dir) = deps_with("deaf").await;
    deps.storage.create_agent("alpha", &speaking("alpha", true, true)).await.unwrap();
    let mut host = AgentHost::new(deps.clone(), vec!["alpha".into(), "deaf".into()]).await.unwrap();
    let running = tokio::spawn(async move { host.run().await });
    let client = LocalAgentsClient::new(deps.transport.clone()).with_blobs(deps.blobs.clone());
    let call = |agent: &str| VizierSession(agent.into(), VizierChannelId::from_web("olive", "web"), Some("t-1".into()));
    let stored = deps.file_manager.upload("u-1.wav", b"RIFF".to_vec()).await.unwrap();
    let recording = VizierAttachment { filename: "u-1.wav".into(), content: VizierAttachmentContent::Local(stored.url) };

    assert_eq!(hears(&client, &call("alpha"), &recording).await.unwrap(), "dummyplug transcript");
    let pcm = client.speak("alpha", &call("alpha"), "hello").await.unwrap();
    assert_eq!(pcm.len(), 3200, "100 ms of PCM16 at 16 kHz, without the WAV header");

    let missing = VizierAttachment { filename: "x.wav".into(), content: VizierAttachmentContent::Local("/files/none/x.wav".into()) };
    let failed = client.transcribe("alpha", &call("alpha"), &missing).await.unwrap_err();
    assert!(vizier_core::agents_client::refusal(&failed.0).is_none(), "a failure, not a refusal: {failed}");

    let query = UsageQuery {
        agent_id: "alpha".into(),
        start: vizier_core::time::now() - chrono::Duration::hours(1),
        end: vizier_core::time::now() + chrono::Duration::hours(1),
        activity: None,
        kind: None,
        conversation: Some((call("alpha").1.to_slug(), Some("t-1".into()))),
    };
    let mut rows = deps.storage.conversation_usage(&query, 10).await.unwrap();
    for _ in 0..40 {
        if rows.total >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        rows = deps.storage.conversation_usage(&query, 10).await.unwrap();
    }
    assert_eq!(rows.total, 2, "one transcription and one speech: {rows:?}");

    // An agent with neither says which one it lacks.
    let refused = |e: vizier_core::error::VizierError| vizier_core::agents_client::refusal(&e.0);
    let heard = hears(&client, &call("deaf"), &recording).await.unwrap_err();
    assert_eq!(refused(heard).as_deref(), Some("no_recognizer"));
    let said = client.speak("deaf", &call("deaf"), "hello").await.unwrap_err();
    assert_eq!(refused(said).as_deref(), Some("no_voice"));
    running.abort();
}
