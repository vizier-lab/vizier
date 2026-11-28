//! Agent apps end to end through the real routers (`specs/071-agent-apps`, quickstart §0-§3d):
//! a runtime with apps on, driven by its owner through the desktop dispatcher and by others over
//! the network router. The agent side is covered by `vizier-core/tests/dummyplug_e2e.rs`.

use std::time::Duration;

use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    apps::{
        Change,
        events::AppEvent,
        manifest::{Manifest, Migration},
    },
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, VizierChannelId, VizierSession},
    storage::{
        agent::AgentStorage,
        app::{AppDetails, AppStorage},
        ui_page::UiPageStorage,
        user::UserStorage,
    },
};
use vizier_http::{auth::AuthService, embedded::Dispatcher};

fn agent(name: &str, owner: &str) -> AgentConfig {
    serde_json::from_value(json!({
        "name": name, "owner_id": owner, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap()
}

struct Person {
    id: String,
    jwt: String,
}

struct World {
    _dir: tempfile::TempDir,
    runtime: VizierRuntime,
    ana: Person,
    rio: Person,
}

async fn world(apps: bool) -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "apps-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions {
        config,
        apps,
        ..Default::default()
    })
    .await
    .unwrap();
    let deps = runtime.deps();
    let auth = AuthService::new(deps.config.channels.http.as_ref().unwrap());
    let role = deps
        .storage
        .create_role("person", vec!["owned_agents:view".into()], false)
        .await
        .unwrap();
    let mut people = vec![];
    for name in ["ana", "rio"] {
        let user = deps.storage.create_user(name, "", &role.role_id).await.unwrap();
        let jwt = auth
            .generate_token(&user.user_id, name, role.permissions.clone())
            .unwrap();
        people.push(Person { id: user.user_id, jwt });
    }
    let rio = people.pop().unwrap();
    let ana = people.pop().unwrap();
    for (id, name, owner) in [
        ("archivist", "Archivist", &ana.id),
        ("scout", "Scout", &ana.id),
        ("other", "Other", &rio.id),
    ] {
        deps.storage.create_agent(id, &agent(name, owner)).await.unwrap();
    }
    World { _dir: dir, runtime, ana, rio }
}

fn request(method: &str, path: &str, body: Option<&Value>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(format!("/api/v1{path}"));
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    builder
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap()
}

async fn read(res: axum::http::Response<Body>) -> (u16, Value) {
    let status = res.status().as_u16();
    let bytes = axum::body::to_bytes(res.into_body(), 8 << 20).await.unwrap();
    let value = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
    (status, value)
}

impl World {
    /// As Ana, through the desktop dispatcher (the app window).
    async fn ana(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let dispatcher = Dispatcher::new(&self.runtime, self.ana.id.clone());
        read(dispatcher.dispatch(request(method, path, body.as_ref())).await).await
    }

    /// Over the network (web access), as the holder of `jwt`.
    async fn network(&self, jwt: &str, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let http = self.runtime.deps().config.channels.http.clone().unwrap();
        let mut req = request(method, path, body.as_ref());
        req.headers_mut()
            .insert("authorization", format!("Bearer {jwt}").parse().unwrap());
        read(vizier_http::router(&self.runtime, &http).oneshot(req).await.unwrap()).await
    }

    /// A draft of Ana's driven by Archivist, saved once with a `habit` table.
    async fn habits(&self) -> String {
        let apps = self.runtime.deps().apps.clone().unwrap();
        let app = apps.create_draft(&self.ana.id, Some("archivist")).await.unwrap();
        let mut manifest = Manifest::draft();
        manifest.name = "Habits".into();
        manifest.migrations = vec![Migration {
            seq: 1,
            sql: "CREATE TABLE habit (id INTEGER PRIMARY KEY, name TEXT NOT NULL)".into(),
        }];
        let saved = apps
            .save(
                &app.id,
                Change {
                    expected_current: 0,
                    page: "<h1>Habits</h1>".into(),
                    manifest,
                    details: AppDetails {
                        name: Some("Habits".into()),
                        icon: Some("square-check".into()),
                        description: None,
                    },
                    origin: "driver:archivist".into(),
                    refuse_if_locked: true,
                },
            )
            .await
            .unwrap();
        assert!(matches!(saved, vizier_core::apps::Saved::Added { version: 1, .. }), "{saved:?}");
        app.id
    }

    async fn usage_rows(&self) -> i64 {
        let conn = self.runtime.deps().sql.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM usage_event", (), |row| row.get(0))
            .unwrap()
    }
}

/// SC-009: a host that did not turn apps on has no app surfaces.
#[tokio::test]
async fn without_apps_there_is_nothing_of_them() {
    let w = world(false).await;
    let (status, body) = w.ana("GET", "/utils/capabilities", None).await;
    assert_eq!((status, body["data"]["apps"].as_bool()), (200, Some(false)), "{body}");
    for (method, path) in [
        ("GET", "/apps"),
        ("POST", "/apps"),
        ("GET", "/apps/ap_x"),
        ("POST", "/apps/ap_x/db/query"),
    ] {
        let (status, body) = w.ana(method, path, Some(json!({}))).await;
        assert_eq!(status, 404, "{method} {path}: {body}");
        let (status, _) = w.network(&w.ana.jwt, method, path, Some(json!({}))).await;
        assert_eq!(status, 404, "network {method} {path}");
    }
    let (tx, _rx) = flume::unbounded();
    let dispatcher = Dispatcher::new(&w.runtime, w.ana.id.clone());
    assert!(
        dispatcher.open_topic("archivist", "app__ap_x", "t1", tx).await.is_err(),
        "no app conversations"
    );
}

#[tokio::test]
async fn a_new_app_is_a_draft_that_is_discarded_unused() {
    let w = world(true).await;
    let (_, body) = w.ana("GET", "/utils/capabilities", None).await;
    assert_eq!(body["data"]["apps"], true);

    let (status, body) = w.ana("POST", "/apps", Some(json!({ "driver": "archivist" }))).await;
    assert_eq!(status, 201, "{body}");
    let app = &body["data"];
    assert_eq!(app["current_version"], 0);
    assert_eq!(app["draft"], true);
    assert_eq!(app["name"], "Untitled app");
    assert_eq!(app["driver"]["agent_id"], "archivist");
    assert_eq!(app["status"], "ready");
    let id = app["id"].as_str().unwrap().to_string();
    assert_eq!(app["conversations"]["channel_id"], format!("app__{id}"));
    assert!(!app["conversations"]["last_topic"].as_str().unwrap().is_empty());

    let (status, body) = w.ana("PATCH", &format!("/apps/{id}"), Some(json!({ "locked": true }))).await;
    assert_eq!((status, body["code"].as_str()), (422, Some("draft_cannot_lock")), "{body}");

    let (status, body) = w.ana("DELETE", &format!("/apps/{id}?if_draft_unused=1"), None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(w.ana("GET", &format!("/apps/{id}"), None).await.0, 404);

    // A draft someone wrote to is kept.
    let (_, body) = w.ana("POST", "/apps", Some(json!({}))).await;
    let id = body["data"]["id"].as_str().unwrap().to_string();
    let driver = body["data"]["driver"]["agent_id"].as_str().unwrap().to_string();
    assert!(["archivist", "scout"].contains(&driver.as_str()), "one of Ana's agents: {driver}");
    let session = VizierSession(
        driver,
        VizierChannelId::App("ana".into(), id.clone()),
        Some(body["data"]["conversations"]["last_topic"].as_str().unwrap().into()),
    );
    save_request(&w, &session).await;
    let (status, body) = w.ana("DELETE", &format!("/apps/{id}?if_draft_unused=1"), None).await;
    assert_eq!((status, body["code"].as_str()), (409, Some("draft_in_use")), "{body}");

    // Another person's agent cannot be its driver.
    let (status, _) = w.ana("POST", "/apps", Some(json!({ "driver": "other" }))).await;
    assert!(status == 403 || status == 404, "{status}");
}

async fn save_request(w: &World, session: &VizierSession) {
    use vizier_core::storage::history::HistoryStorage;
    let request: vizier_core::schema::VizierRequest = serde_json::from_value(json!({
        "timestamp": "2026-11-28T10:00:00Z",
        "user": "ana",
        "content": { "chat": "hello" },
        "metadata": {}
    }))
    .unwrap();
    w.runtime
        .deps()
        .storage
        .save_session_history(
            session.clone(),
            vizier_core::schema::SessionHistoryContent::Request(request),
        )
        .await
        .unwrap();
}

/// FR-034: a removed app's conversations stay with their agent, named after it, and every open
/// view of the app is told.
#[tokio::test]
async fn a_removed_apps_conversations_stay_with_their_agent() {
    let w = world(true).await;
    let id = w.habits().await;
    let session = VizierSession(
        "archivist".into(),
        VizierChannelId::App("ana".into(), id.clone()),
        Some("t1".into()),
    );
    save_request(&w, &session).await;
    // An app that is still here was not removed.
    assert_eq!(w.ana("GET", &format!("/apps/{id}/removed"), None).await.0, 404);
    let listed = "/agents/archivist/conversations?channel=app";
    let (_, body) = w.ana("GET", listed, None).await;
    let row = &body["data"]["items"][0];
    assert_eq!((row["place"].as_str(), row["removed"].as_bool()), (Some("App: Habits"), None), "{body}");

    let dispatcher = Dispatcher::new(&w.runtime, w.ana.id.clone());
    let (tx, rx) = flume::unbounded();
    let mut topic = dispatcher
        .open_topic("archivist", &format!("app__{id}"), "t1", tx)
        .await
        .expect("the owner opens the app conversation");
    tokio::spawn(topic.outbound().expect("outbound half").run());

    let (status, body) = w
        .ana("PATCH", &format!("/apps/{id}"), Some(json!({ "name": "Routines", "icon": "" })))
        .await;
    assert_eq!((status, &body["data"]["icon"]), (200, &Value::Null), "{body}");
    assert_eq!(next_app_frame(&rx, "app_changed").await["app_id"], json!(id));

    let (status, body) = w.ana("DELETE", &format!("/apps/{id}"), None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(next_app_frame(&rx, "app_removed").await["app_id"], json!(id));

    let (_, body) = w.ana("GET", listed, None).await;
    let row = &body["data"]["items"][0];
    assert_eq!(
        (row["place"].as_str(), row["removed"].as_bool()),
        (Some("App: Routines (removed)"), Some(true)),
        "{body}"
    );
    // Its owner may ask what it was called; nobody else learns of it.
    let was = format!("/apps/{id}/removed");
    let (status, body) = w.ana("GET", &was, None).await;
    assert_eq!((status, body["data"]["name"].as_str()), (200, Some("Routines")), "{body}");
    assert_eq!(w.network(&w.rio.jwt, "GET", &was, None).await.0, 404);
    let (status, body) = w
        .ana("GET", &format!("/agents/archivist/channel/app__{id}/topic/t1/history"), None)
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"].as_array().unwrap().len(), 1, "the conversation is still there");

    // A reply that arrives there now leads to the agent's chat.
    w.runtime
        .deps()
        .notifications
        .chat_replied(&session, "h-reply", vizier_core::time::now())
        .await;
    let (_, body) = w.ana("GET", "/notifications", None).await;
    let row = &body["data"]["items"][0];
    assert_eq!(
        row["href"],
        json!(format!("/archivist/chat/t1?channel=app__{id}")),
        "{body}"
    );
    assert!(
        row["title"].as_str().unwrap().starts_with("Routines (removed) · "),
        "{body}"
    );
}

/// The next frame of `kind` on an app's socket, past the others.
async fn next_app_frame(rx: &flume::Receiver<Value>, kind: &str) -> Value {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), rx.recv_async())
            .await
            .unwrap_or_else(|_| panic!("no {kind} frame in time"))
            .expect("the socket is open");
        if let Some(body) = frame.get(kind) {
            return body.clone();
        }
    }
}

#[tokio::test]
async fn an_app_is_its_owners_alone() {
    let w = world(true).await;
    let id = w.habits().await;
    for (method, path, body) in [
        ("GET", format!("/apps/{id}"), None),
        ("PATCH", format!("/apps/{id}"), Some(json!({ "name": "Mine" }))),
        ("DELETE", format!("/apps/{id}"), None),
        ("GET", format!("/apps/{id}/versions"), None),
        ("POST", format!("/apps/{id}/current"), Some(json!({ "version": 1 }))),
        ("GET", format!("/apps/{id}/frame-ticket"), None),
        ("POST", format!("/apps/{id}/db/query"), Some(json!({ "sql": "select 1" }))),
    ] {
        let (status, answer) = w.network(&w.rio.jwt, method, &path, body.clone()).await;
        assert_eq!(status, 404, "{method} {path}: {answer}");
    }
    let (_, body) = w.network(&w.rio.jwt, "GET", "/apps", None).await;
    assert_eq!(body["data"], json!([]));
    let (_, body) = w.ana("GET", "/apps", None).await;
    assert_eq!(body["data"].as_array().unwrap().len(), 1);

    // Nor can Rio open its conversation under an agent of their own.
    let (status, _) = w
        .network(
            &w.rio.jwt,
            "GET",
            &format!("/agents/other/channel/app__{id}/topic/t1/history"),
            None,
        )
        .await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn the_page_reads_and_writes_its_data_without_a_model() {
    let w = world(true).await;
    let id = w.habits().await;
    let path = format!("/apps/{id}/db/query");
    let mut events = w.runtime.deps().transport.subscribe_app_events();
    let usage = w.usage_rows().await;

    let (status, body) = w
        .ana(
            "POST",
            &path,
            Some(json!({ "sql": "INSERT INTO habit(name) VALUES (?)", "params": ["Read"], "mode": "write" })),
        )
        .await;
    assert_eq!((status, body["data"]["changes"].as_i64()), (200, Some(1)), "{body}");
    // The setup's own save may still be on its way through the bus.
    let event = loop {
        let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
            .await
            .unwrap()
            .unwrap();
        if !matches!(event, AppEvent::VersionSaved { .. }) {
            break event;
        }
    };
    assert_eq!(
        event,
        AppEvent::DataChanged { app_id: id.clone(), tables: vec!["habit".into()] }
    );
    assert_eq!(w.usage_rows().await, usage, "no model call");

    let (_, body) = w.ana("POST", &path, Some(json!({ "sql": "SELECT name FROM habit" }))).await;
    assert_eq!(body["data"]["rows"], json!([["Read"]]));
    assert!(body["data"].get("changes").is_none(), "{body}");
    // The migration table can be read, never written.
    let (_, body) = w
        .ana("POST", &path, Some(json!({ "sql": "SELECT seq FROM _vizier_migrations" })))
        .await;
    assert_eq!(body["data"]["rows"], json!([[1]]));

    for (sql, mode, code) in [
        ("DROP TABLE habit", "write", "refused"),
        ("INSERT INTO _vizier_migrations VALUES (2, 1, 'x', 0)", "write", "refused"),
        ("ATTACH DATABASE 'x' AS y", "write", "refused"),
        ("DELETE FROM habit", "read", "refused"),
        ("SELECT * FROM nothing", "read", "error"),
        (
            "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM c) SELECT x FROM c",
            "read",
            "too_large",
        ),
        (
            "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM c) SELECT count(*) FROM c",
            "read",
            "timeout",
        ),
    ] {
        let (status, body) = w.ana("POST", &path, Some(json!({ "sql": sql, "mode": mode }))).await;
        assert_eq!((status, body["code"].as_str()), (422, Some(code)), "{sql}: {body}");
    }
    let (_, body) = w.ana("POST", &path, Some(json!({ "sql": "SELECT count(*) FROM habit" }))).await;
    assert_eq!(body["data"]["rows"], json!([[1]]));
}

#[tokio::test]
async fn an_open_app_hears_about_its_data_versions_and_lock() {
    let w = world(true).await;
    let id = w.habits().await;
    let dispatcher = Dispatcher::new(&w.runtime, w.ana.id.clone());
    let (tx, rx) = flume::unbounded();
    let mut topic = dispatcher
        .open_topic("archivist", &format!("app__{id}"), "t1", tx)
        .await
        .expect("the owner opens the app conversation");
    tokio::spawn(topic.outbound().expect("outbound half").run());
    let apps = w.runtime.deps().apps.clone().unwrap();
    let session = VizierSession(
        "archivist".into(),
        VizierChannelId::App("ana".into(), id.clone()),
        Some("t1".into()),
    );
    assert!(apps.is_open(&session), "a tab watches the conversation");

    w.ana(
        "POST",
        &format!("/apps/{id}/db/query"),
        Some(json!({ "sql": "INSERT INTO habit(name) VALUES ('x')", "mode": "write" })),
    )
    .await;
    let (status, body) = w.ana("PATCH", &format!("/apps/{id}"), Some(json!({ "locked": true }))).await;
    assert_eq!(status, 200, "{body}");
    // Rolling back works while locked, and is told to the tab.
    let (status, body) = w
        .ana("POST", &format!("/apps/{id}/current"), Some(json!({ "version": 1 })))
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["locked"], true);

    let mut seen = vec![];
    while seen.len() < 3 {
        let frame = tokio::time::timeout(Duration::from_secs(5), rx.recv_async())
            .await
            .expect("a frame in time")
            .unwrap();
        if let Some(key) = frame.as_object().and_then(|o| o.keys().next()).cloned()
            && key.starts_with("app_")
            // The setup's own save may still be on its way through the bus.
            && !(seen.is_empty() && key == "app_version_saved")
        {
            seen.push((key, frame));
        }
    }
    let keys: Vec<&str> = seen.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["app_data_changed", "app_lock", "app_version_saved"]);
    assert_eq!(seen[0].1["app_data_changed"]["tables"], json!(["habit"]));

    topic.close();
    drop(topic);
    assert!(!apps.is_open(&session), "the closed tab no longer watches");
}

#[tokio::test]
async fn the_owner_sees_versions_and_opens_a_frame_of_one() {
    let w = world(true).await;
    let id = w.habits().await;
    let (_, body) = w.ana("GET", &format!("/apps/{id}/versions"), None).await;
    assert_eq!(body["data"][0]["version"], 1);
    assert_eq!(body["data"][0]["current"], true);

    let (status, body) = w.ana("GET", &format!("/apps/{id}/frame-ticket"), None).await;
    assert_eq!(status, 200, "{body}");
    let path = body["data"]["path"].as_str().unwrap().to_string();
    let (status, frame) = w.network("", "GET", &path, None).await;
    assert_eq!(status, 200);
    let frame = frame.as_str().unwrap();
    assert!(frame.contains(&format!("\"pageId\":\"{id}\"")), "{frame}");
    assert!(frame.contains("\"abilities\""), "app frames say what they may do");
    assert!(frame.contains("<h1>Habits</h1>"));
    assert_eq!(
        w.ana("GET", &format!("/apps/{id}/frame-ticket?version=9"), None).await.0,
        404
    );
    // A forged ticket opens nothing.
    assert_eq!(w.network("", "GET", &format!("{path}x"), None).await.0, 404);
}

#[tokio::test]
async fn a_page_from_a_conversation_becomes_an_app() {
    let w = world(true).await;
    let deps = w.runtime.deps();
    let session = VizierSession(
        "archivist".into(),
        VizierChannelId::from_web("ana", "vizier-webui"),
        Some("t1".into()),
    );
    let page = deps
        .ui_pages
        .create(&session, "Budget", "<h1>Budget</h1>")
        .await
        .unwrap();
    deps.storage
        .save_ui_page_state(&page.id, &json!({ "spent": 3 }), None)
        .await
        .unwrap();
    let from = json!({
        "agent_id": "archivist", "channel_id": "vizier-webui", "topic_id": "t1",
        "page_id": page.id, "version": 1
    });

    let (status, _) = w.network(&w.rio.jwt, "POST", "/apps/from-page", Some(from.clone())).await;
    assert!(status == 403 || status == 404, "not Rio's conversation: {status}");

    let (status, body) = w.ana("POST", "/apps/from-page", Some(from)).await;
    assert_eq!(status, 201, "{body}");
    let app = &body["data"];
    assert_eq!(app["name"], "Budget");
    assert_eq!(app["current_version"], 1);
    assert_eq!(app["driver"]["agent_id"], "archivist");
    let id = app["id"].as_str().unwrap().to_string();
    let apps = deps.apps.clone().unwrap();
    assert_eq!(apps.page(&id, 1).await.unwrap().as_deref(), Some("<h1>Budget</h1>"));
    assert_eq!(apps.state(&id).await.unwrap().value, Some(json!({ "spent": 3 })));

    // Deleting the conversation's pages leaves the app.
    deps.ui_pages.delete_session(&session).await;
    assert_eq!(apps.page(&id, 1).await.unwrap().as_deref(), Some("<h1>Budget</h1>"));
    assert_eq!(deps.storage.get_app(&id).await.unwrap().unwrap().current_version, 1);
}
