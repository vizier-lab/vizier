use serde_json::{Value, json};

use super::*;
use crate::apps::frame::AppFrames;

struct Fixture {
    _dir: tempfile::TempDir,
    store: AppStore,
    frames: AppFrames,
    agents: Agents,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = AppStore::open(dir.path(), "acct").unwrap();
    Fixture {
        _dir: dir,
        store,
        frames: AppFrames::default(),
        agents: vec![("scout".into(), "Scout".into())],
    }
}

impl Fixture {
    fn call(&self, method: &str, path: &str, body: Value) -> (u16, Value, Option<Changed>) {
        let routes = Routes {
            store: &self.store,
            frames: &self.frames,
            agents: Some(&self.agents),
        };
        let body = if body.is_null() { vec![] } else { body.to_string().into_bytes() };
        let answer = routes.handle(method, path, &body);
        (answer.reply.status, answer.reply.body["data"].clone(), answer.changed)
    }
}

#[test]
fn a_page_becomes_an_app_and_is_used() {
    let f = fixture();
    let (status, app, changed) = f.call(
        "POST",
        "/apps/from-page",
        json!({ "agent_id": "scout", "html": "<p>hi</p>", "name": "Habits", "state": {"n": 1} }),
    );
    assert_eq!((status, app["current_version"].clone()), (200, json!(1)), "{app}");
    assert_eq!(app["driver"]["name"], "Scout");
    assert_eq!(changed.unwrap().what, "created");
    let id = app["id"].as_str().unwrap().to_string();

    let (status, out, _) = f.call("POST", &format!("/apps/{id}/db/query"), json!({ "sql": "select 1" }));
    assert_eq!((status, out["rows"].clone()), (200, json!([[1]])));
    let (status, ticket, _) = f.call("GET", &format!("/apps/{id}/frame-ticket"), Value::Null);
    assert_eq!(status, 200);
    assert!(ticket["path"].as_str().unwrap().starts_with("/ui-frames/ap_"));
    let (_, versions, _) = f.call("GET", &format!("/apps/{id}/versions"), Value::Null);
    assert_eq!(versions.as_array().unwrap().len(), 1);

    let (status, app, _) = f.call("PATCH", &format!("/apps/{id}"), json!({ "last_topic": "t1", "locked": true }));
    assert_eq!(status, 200);
    assert_eq!(app["conversations"]["topics"], json!([{ "agent_id": "scout", "topic_id": "t1" }]));
    assert_eq!(app["locked"], true);

    let (status, _, _) = f.call("DELETE", &format!("/apps/{id}"), Value::Null);
    assert_eq!(status, 200);
    assert_eq!(f.call("GET", &format!("/apps/{id}"), Value::Null).0, 404);
    assert_eq!(f.call("GET", &format!("/apps/{id}/removed"), Value::Null).1["name"], "Habits");
}

#[test]
fn files_are_kept_and_read_back() {
    let f = fixture();
    let (_, app, _) = f.call("POST", "/apps", json!({ "name": "Notes" }));
    let id = app["id"].as_str().unwrap().to_string();
    assert_eq!(app["driver"]["agent_id"], "scout");
    let (status, file, _) = f.call("POST", &format!("/apps/{id}/files"), json!({ "name": "a.txt", "content": "aGk=" }));
    assert_eq!(status, 200, "{file}");
    let fid = file["id"].as_str().unwrap();
    let (_, read, _) = f.call("GET", &format!("/apps/{id}/files/{fid}"), Value::Null);
    assert_eq!(read["content"], "aGk=");
}

#[test]
fn refusals_say_why() {
    let f = fixture();
    assert_eq!(f.call("POST", "/apps", json!({ "name": "x".repeat(61) })).0, 400);
    assert_eq!(f.call("POST", "/apps", json!({ "name": "A", "driver": "nobody" })).0, 404);
    assert_eq!(f.call("GET", "/apps/ap_missing", Value::Null).0, 404);
    assert_eq!(f.call("GET", "/apps/ap_x/schedules", Value::Null).0, 404);
    let (_, app, _) = f.call("POST", "/apps", json!({ "name": "A" }));
    let id = app["id"].as_str().unwrap();
    assert_eq!(f.call("PATCH", &format!("/apps/{id}"), json!({ "locked": true })).0, 422);
}

#[test]
fn only_apps_paths_are_taken() {
    for path in ["/apps", "/apps/ap_1", "/apps?x=1"] {
        assert!(is_apps_path(path), "{path}");
    }
    for path in ["/appsx", "/agents", "/api/apps"] {
        assert!(!is_apps_path(path), "{path}");
    }
}

#[test]
fn a_saved_app_says_what_an_export_holds_and_a_draft_does_not() {
    let f = fixture();
    let (_, draft, _) = f.call("POST", "/apps", json!({ "name": "Draft" }));
    let draft = draft["id"].as_str().unwrap();
    assert_eq!(f.call("GET", &format!("/apps/{draft}/export/summary"), Value::Null).0, 422);

    let (_, app, _) = f.call("POST", "/apps/from-page", json!({ "agent_id": "scout", "html": "<p>hi</p>", "name": "My habits" }));
    let id = app["id"].as_str().unwrap();
    let (status, summary, _) = f.call("GET", &format!("/apps/{id}/export/summary"), Value::Null);
    assert_eq!((status, summary["filename"].clone()), (200, json!("my-habits.vzapp")), "{summary}");
    assert_eq!(summary["bytes_without_data"], 9);
}

#[test]
fn an_app_made_without_a_name_belongs_to_the_driver_until_the_person_names_it() {
    let f = fixture();
    let (status, app, _) = f.call("POST", "/apps", json!({ "name": "" }));
    assert_eq!((status, app["name"].clone()), (200, json!("Untitled app")), "{app}");
    let id = app["id"].as_str().unwrap().to_string();
    assert!(!f.store.get(&id).unwrap().unwrap().name_by_person);

    let mut staged = f.store.stage_base(&f.store.get(&id).unwrap().unwrap()).unwrap();
    staged.details.name = Some("Suggested".into());
    f.store.put_staged(&id, &staged).unwrap();
    assert_eq!(f.call("PATCH", &format!("/apps/{id}"), json!({ "name": "Mine" })).0, 200);
    let app = f.store.get(&id).unwrap().unwrap();
    assert!(app.name_by_person && !app.icon_by_person);
    assert_eq!(f.store.staged(&id).unwrap().unwrap().details.name, None);
}

#[test]
fn a_picture_takes_the_icons_place_and_an_icon_takes_it_back() {
    use base64::Engine as _;
    let f = fixture();
    let (_, app, _) = f.call("POST", "/apps", json!({ "name": "Recipes", "icon": "book" }));
    let path = format!("/apps/{}", app["id"].as_str().unwrap());
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);

    let (status, app, _) = f.call("PATCH", &path, json!({ "picture": encode(b"\x89PNG\r\n\x1a\nrest") }));
    assert_eq!((status, app["icon"].clone()), (200, Value::Null), "{app}");
    assert!(app["picture"].as_str().unwrap().starts_with("data:image/png;base64,"));
    let (_, list, _) = f.call("GET", "/apps", Value::Null);
    assert_eq!(list[0]["picture"], app["picture"]);

    assert_eq!(f.call("PATCH", &path, json!({ "picture": encode(b"GIF89a") })).0, 400);
    let mut big = b"\x89PNG\r\n\x1a\n".to_vec();
    big.resize(1024 * 1024 + 1, 0);
    assert_eq!(f.call("PATCH", &path, json!({ "picture": encode(&big) })).0, 422);

    let (_, app, _) = f.call("PATCH", &path, json!({ "icon": "" }));
    assert_eq!((app["icon"].clone(), app["picture"].clone()), (Value::Null, Value::Null));

    let (status, app, _) = f.call(
        "POST",
        "/apps/from-page",
        json!({ "agent_id": "scout", "html": "<p></p>", "name": "P", "picture": encode(b"\x89PNG\r\n\x1a\n") }),
    );
    assert_eq!(status, 200, "{app}");
    assert!(app["picture"].is_string());
}

#[test]
fn a_duplicate_is_a_second_app_that_shares_nothing() {
    let f = fixture();
    let (_, app, _) = f.call(
        "POST",
        "/apps/from-page",
        json!({ "agent_id": "scout", "html": "<p>v1</p>", "name": "Habits" }),
    );
    let id = app["id"].as_str().unwrap().to_string();
    let database = f.store.database(&id).unwrap();
    database.save_state(&json!({ "n": 1 }), None).unwrap();
    f.call("POST", &format!("/apps/{id}/files"), json!({ "name": "a.txt", "content": "aGk=" }));
    f.call("PATCH", &format!("/apps/{id}"), json!({ "locked": true }));

    let (status, copy, changed) = f.call("POST", &format!("/apps/{id}/duplicate"), json!({ "name": "Habits copy", "data": true }));
    assert_eq!(status, 200, "{copy}");
    assert_eq!(changed.unwrap().what, "created");
    let copy_id = copy["id"].as_str().unwrap().to_string();
    assert_ne!(copy_id, id);
    assert_eq!((copy["name"].clone(), copy["locked"].clone()), (json!("Habits copy"), json!(false)));
    assert_eq!(copy["driver"]["agent_id"], "scout");
    assert_eq!(f.store.database(&copy_id).unwrap().files().unwrap().len(), 1);

    let (_, empty, _) = f.call("POST", &format!("/apps/{id}/duplicate"), json!({ "name": "Empty", "data": false }));
    let empty_id = empty["id"].as_str().unwrap();
    assert!(f.store.database(empty_id).unwrap().files().unwrap().is_empty());

    f.call("DELETE", &format!("/apps/{id}"), Value::Null);
    assert_eq!(f.store.database(&copy_id).unwrap().files().unwrap().len(), 1);

    let (_, draft, _) = f.call("POST", "/apps", json!({ "name": "Draft" }));
    let draft = draft["id"].as_str().unwrap();
    assert_eq!(f.call("POST", &format!("/apps/{draft}/duplicate"), json!({ "name": "x", "data": true })).0, 422);
}
