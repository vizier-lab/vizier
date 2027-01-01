use serde_json::{Value, json};

use super::*;
use crate::apps::store::AppStore;

struct Fixture {
    _dir: tempfile::TempDir,
    store: AppStore,
    id: String,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = AppStore::open(dir.path(), "acct").unwrap();
    let id = store.create("Habits", None, Some("scout")).unwrap().id;
    Fixture { _dir: dir, store, id }
}

impl Fixture {
    fn run(&self, name: &str, args: Value, fetched: Option<(Upload, Vec<u8>)>) -> Reply {
        let ctx = Ctx {
            store: &self.store,
            app_id: &self.id,
            uploads: &[],
            fetched,
        };
        call(name, args, ctx).unwrap()
    }

    fn value(&self, name: &str, args: Value) -> Value {
        self.run(name, args, None).value
    }
}

#[test]
fn a_change_is_staged_saved_and_read_back() {
    let f = fixture();
    assert_eq!(f.value("save", json!({}))["status"], "nothing_staged");
    let staged = f.value("write", json!({ "path": "index.html", "content": "<p>one</p>" }));
    assert_eq!(staged["status"], "staged", "{staged}");
    f.value("migrate", json!({ "sql": "CREATE TABLE habit (name TEXT)" }));
    f.value("write", json!({ "path": "src/main.js", "content": "export const a = 1;" }));
    let saved = f.value("save", json!({}));
    assert_eq!((saved["status"].clone(), saved["version"].clone()), (json!("saved"), json!(1)), "{saved}");

    let written = f.value("query", json!({ "sql": "INSERT INTO habit VALUES (?)", "params": ["run"], "mode": "write" }));
    assert_eq!(written["changes"], 1, "{written}");

    let patched = f.value("patch", json!({ "path": "index.html", "edits": [{ "find": "one", "replace": "two" }] }));
    assert_eq!(patched["staged"]["files"]["changed"], json!(["index.html"]), "{patched}");
    assert_eq!(f.value("read", json!({ "path": "index.html" }))["content"], "<p>two</p>");
    assert_eq!(f.value("read", json!({ "version": 1, "path": "index.html" }))["content"], "<p>one</p>");
    let diff = f.value("read", json!({ "diff_from": 1 }));
    assert!(diff["diff"].as_str().unwrap().contains("+<p>two</p>"), "{diff}");
    assert_eq!(f.value("discard", json!({}))["status"], "discarded");
}

#[test]
fn a_locked_app_offers_and_runs_only_what_changes_nothing_of_it() {
    let f = fixture();
    let names = |locked| -> Vec<String> {
        declarations(locked)
            .iter()
            .map(|d| d["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(false).len(), 21);
    assert_eq!(names(true), ["guide", "read", "discard", "query", "files"]);
    f.store.update(&f.id, |app| app.locked = true).unwrap();
    assert_eq!(f.value("write", json!({ "path": "index.html", "content": "x" }))["status"], "locked");
    assert_eq!(f.value("read", json!({}))["status"], "ok");
}

#[test]
fn refusals_are_results() {
    let f = fixture();
    assert_eq!(f.value("write", json!({ "path": "../x", "content": "" }))["status"], "invalid");
    assert_eq!(f.value("write", json!({}))["status"], "invalid");
    assert_eq!(f.value("nope", json!({}))["status"], "invalid");
    assert_eq!(f.value("promote", json!({ "path": "a.png", "file": "a.png" }))["status"], "invalid");
}

#[test]
fn files_move_between_the_conversation_and_the_app() {
    let f = fixture();
    let upload = Upload {
        id: "u1".into(),
        name: "a.txt".into(),
        size: 2,
        media_type: "text/plain".into(),
    };
    assert_eq!(wants("files", &json!({ "action": "keep", "id": "a.txt" })), Some("a.txt".into()));
    let kept = f.run("files", json!({ "action": "keep", "id": "a.txt" }), Some((upload, b"hi".to_vec())));
    assert_eq!(kept.value["status"], "ok", "{:?}", kept.value);
    let shared = f.run("files", json!({ "action": "share", "id": "a.txt" }), None);
    assert_eq!(shared.files[0].bytes, b"hi");
}

#[test]
fn every_declaration_fits_the_protocol() {
    let tools: Vec<vizier_core::agents::client::declare::ClientToolDeclaration> = declarations(false)
        .into_iter()
        .map(|d| serde_json::from_value(d).unwrap())
        .collect();
    let categories = [vizier_core::agents::client::declare::ClientCategoryDeclaration {
        name: CATEGORY.into(),
        description: Some(CATEGORY_DESCRIPTION.into()),
    }];
    vizier_core::agents::client::declare::validate(&tools, &categories).unwrap();
}

#[test]
fn an_unnamed_draft_takes_the_drivers_name_until_the_person_chooses_one() {
    let mut f = fixture();
    f.id = f.store.create("", None, Some("scout")).unwrap().id;
    let named = f.run("details", json!({ "name": "Recipes", "icon": "book" }), None);
    assert_eq!(named.value["status"], "applied", "{}", named.value);
    assert_eq!(named.changed, Some("details"));
    let app = f.store.get(&f.id).unwrap().unwrap();
    assert_eq!((app.name.as_str(), app.icon.as_deref()), ("Recipes", Some("book")));

    f.store
        .update(&f.id, |app| {
            app.name = "Mine".into();
            app.name_by_person = true;
        })
        .unwrap();
    let kept = f.value("details", json!({ "name": "Theirs" }));
    assert_eq!((kept["status"].clone(), kept["kept"].clone()), (json!("kept"), json!(["name"])), "{kept}");
    assert_eq!(f.store.get(&f.id).unwrap().unwrap().name, "Mine");

    let asked = f.value("details", json!({ "name": "Asked", "asked_by_person": true }));
    assert_eq!(asked["status"], "applied", "{asked}");
    let app = f.store.get(&f.id).unwrap().unwrap();
    assert!(app.name == "Asked" && app.name_by_person);
}

#[test]
fn a_saved_app_stages_its_new_name() {
    let mut f = fixture();
    f.id = f.store.create("", None, Some("scout")).unwrap().id;
    f.value("write", json!({ "path": "index.html", "content": "<p>one</p>" }));
    f.value("save", json!({}));
    let staged = f.value("details", json!({ "name": "Later" }));
    assert_eq!(staged["status"], "staged", "{staged}");
    assert_eq!(f.store.get(&f.id).unwrap().unwrap().name, "Untitled app");
    f.value("save", json!({}));
    assert_eq!(f.store.get(&f.id).unwrap().unwrap().name, "Later");
}

#[test]
fn a_version_keeps_one_line_about_what_changed() {
    let f = fixture();
    f.value("write", json!({ "path": "index.html", "content": "<p>one</p>" }));
    f.value("save", json!({ "summary": "  Add the\nfirst page  " }));
    f.value("write", json!({ "path": "index.html", "content": "<p>two</p>" }));
    f.value("save", json!({}));
    let line = |n| f.store.version(&f.id, n).unwrap().unwrap().summary;
    assert_eq!(line(1).as_deref(), Some("Add the first page"));
    assert_eq!(line(2), None);
    f.value("write", json!({ "path": "index.html", "content": "<p>three</p>" }));
    f.value("save", json!({ "summary": "x".repeat(500) }));
    assert_eq!(line(3).unwrap().chars().count(), 120);
}
