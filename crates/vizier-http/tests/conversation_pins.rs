//! Pinned conversations over the real router: a pin is one person's, it comes back on a fresh
//! read, and a conversation the person can't list can't be pinned.

use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, SessionHistoryContent, VizierChannelId, VizierSession},
    storage::{agent::AgentStorage, history::HistoryStorage, user::UserStorage},
};
use vizier_http::auth::AuthService;

async fn send(router: &axum::Router, method: &str, path: &str, token: &str, body: Option<Value>) -> (u16, Value) {
    let req = Request::builder()
        .method(method)
        .uri(format!("/api/v1{path}"))
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let res = router.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// Each listed conversation as `channel` (or `channel#topic` for a WebUI chat) and whether it is pinned.
fn channels(page: &Value) -> Vec<(String, bool)> {
    let mut all: Vec<(String, bool)> = page["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            let channel = i["channel"].as_str().unwrap();
            let name = if channel.starts_with("http__") {
                format!("{channel}#{}", i["latest_topic"].as_str().unwrap())
            } else {
                channel.to_string()
            };
            (name, i["pinned"].as_bool().unwrap_or(false))
        })
        .collect();
    all.sort();
    all
}

#[tokio::test]
async fn a_pin_is_one_persons_and_only_on_what_they_can_list() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "pin-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let storage = runtime.deps().storage.clone();
    let http_cfg = runtime.deps().config.channels.http.clone().unwrap();
    let auth = AuthService::new(&http_cfg);
    let router = vizier_http::router(&runtime, &http_cfg);

    // Both may run every agent, so both see its Discord chat; each sees only their own WebUI chats.
    let role = storage.create_role("admin", vec!["agents:manage_all".into()], false).await.unwrap();
    let ana = storage.create_user("ana", "", &role.role_id).await.unwrap();
    let bo = storage.create_user("bo", "", &role.role_id).await.unwrap();
    let ana_token = auth.generate_token(&ana.user_id, "ana", role.permissions.clone()).unwrap();
    let bo_token = auth.generate_token(&bo.user_id, "bo", role.permissions.clone()).unwrap();

    let agent: AgentConfig = serde_json::from_value(json!({
        "name": "Helper", "owner_id": ana.user_id, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1s", "heartbeat_interval": "1m"
    }))
    .unwrap();
    storage.create_agent("helper", &agent).await.unwrap();
    // Every WebUI chat of one person is a topic of the same channel: a and b here.
    for (channel, topic) in [
        (VizierChannelId::DiscordChanel(1), "t1"),
        (VizierChannelId::HTTP("ana".into(), "vizier-webui".into()), "a"),
        (VizierChannelId::HTTP("ana".into(), "vizier-webui".into()), "b"),
    ] {
        let session = VizierSession("helper".into(), channel, Some(topic.into()));
        storage
            .save_session_history(session, SessionHistoryContent::AssistantMessage("hello".into()))
            .await
            .unwrap();
    }
    let list = "/agents/helper/conversations";
    let pinned = "/agents/helper/conversations?pinned=true";
    let pin = "/agents/helper/conversations/pin";

    let (status, page) = send(&router, "GET", list, &ana_token, None).await;
    assert_eq!(status, 200, "{page}");
    assert!(channels(&page).iter().all(|(_, p)| !p), "nothing is pinned yet: {page}");

    // Ana pins the Discord chat: her list marks it, her pinned list holds only it.
    let (status, body) = send(&router, "PUT", pin, &ana_token, Some(json!({"channel": "discord__1", "pinned": true}))).await;
    assert_eq!(status, 204, "{body}");
    let (_, page) = send(&router, "GET", list, &ana_token, None).await;
    assert!(channels(&page).contains(&("discord__1".into(), true)), "{page}");
    let (_, page) = send(&router, "GET", pinned, &ana_token, None).await;
    assert_eq!(channels(&page), vec![("discord__1".to_string(), true)], "{page}");
    assert_eq!(page["data"]["total"], 1, "{page}");

    // Bo sees the same chat, unpinned, and has nothing pinned.
    let (_, page) = send(&router, "GET", list, &bo_token, None).await;
    assert!(channels(&page).contains(&("discord__1".into(), false)), "{page}");
    let (_, page) = send(&router, "GET", pinned, &bo_token, None).await;
    assert!(channels(&page).is_empty(), "{page}");

    // Ana's WebUI chats are hers: Bo can't pin one.
    let web = "http__ana__vizier-webui";
    let (status, _) = send(&router, "PUT", pin, &bo_token, Some(json!({"channel": web, "topic": "b", "pinned": true}))).await;
    assert_eq!(status, 404);
    // A WebUI chat is named by its topic too: the channel alone would mean all of them.
    let (status, _) = send(&router, "PUT", pin, &ana_token, Some(json!({"channel": web, "pinned": true}))).await;
    assert_eq!(status, 400);

    // Pinning b pins b only, though a shares its channel.
    let (status, _) = send(&router, "PUT", pin, &ana_token, Some(json!({"channel": web, "topic": "b", "pinned": true}))).await;
    assert_eq!(status, 204);
    let (_, page) = send(&router, "GET", list, &ana_token, None).await;
    assert_eq!(
        channels(&page),
        vec![("discord__1".to_string(), true), (format!("{web}#a"), false), (format!("{web}#b"), true)],
        "{page}"
    );

    // Unpinning leaves the rest pinned.
    send(&router, "PUT", pin, &ana_token, Some(json!({"channel": "discord__1", "pinned": false}))).await;
    let (_, page) = send(&router, "GET", pinned, &ana_token, None).await;
    assert_eq!(channels(&page), vec![(format!("{web}#b"), true)], "{page}");

    runtime.shutdown().await.unwrap();
}
