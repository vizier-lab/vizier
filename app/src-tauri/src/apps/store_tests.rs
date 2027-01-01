use serde_json::json;

use super::*;
use crate::apps::{
    manifest::{ManifestPatch, Migration},
    staged::{Staged, StagedSave},
};

fn store(dir: &tempfile::TempDir) -> AppStore {
    AppStore::open(dir.path(), "acct1").unwrap()
}

/// Stage a page and, with it, new migrations.
fn stage(store: &AppStore, app_id: &str, page: &str, migrations: &[&str]) -> Staged {
    let app = store.get(app_id).unwrap().unwrap();
    let mut staged = store.stage_base(&app).unwrap();
    staged.page_sha256 = Some(store.put_blob(app_id, page.as_bytes()).unwrap());
    let patch: ManifestPatch = serde_json::from_value(json!({ "migrations": { "append": migrations } })).unwrap();
    staged.manifest = staged.manifest.patched(&patch, &store.applied_migrations(&app).unwrap());
    store.put_staged(app_id, &staged).unwrap();
    staged
}

#[test]
fn saving_makes_versions_and_rolling_back_keeps_the_data() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let app = store.create("Habits", None, Some("scout")).unwrap();
    stage(&store, &app.id, "<h1>one</h1>", &["create table habit(name)"]);
    assert_eq!(
        store.save_staged(&app.id, None).unwrap(),
        StagedSave::Done(Saved::Added { version: 1, migrations: vec![1] })
    );
    assert!(store.staged(&app.id).unwrap().is_none());

    stage(&store, &app.id, "<h1>two</h1>", &[]);
    store.save_staged(&app.id, None).unwrap();
    assert!(store.run_version(&app.id, 1).unwrap());
    let record = store.get(&app.id).unwrap().unwrap();
    assert_eq!((record.current_version, record.latest_version), (1, 2));
    assert_eq!(store.database(&app.id).unwrap().tables().unwrap().len(), 1);
    let first = store.version(&app.id, 1).unwrap().unwrap();
    assert_eq!(store.blob(&app.id, &first.page_sha256).unwrap().unwrap(), b"<h1>one</h1>");
}

#[test]
fn a_failed_migration_saves_nothing_and_stays_staged() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let app = store.create("Habits", None, None).unwrap();
    stage(&store, &app.id, "<p></p>", &["create table a(x)", "not sql"]);
    let saved = store.save_staged(&app.id, None).unwrap();
    assert!(matches!(saved, StagedSave::Done(Saved::MigrationFailed(_))), "{saved:?}");
    assert!(store.staged(&app.id).unwrap().is_some());
    assert!(store.version(&app.id, 1).unwrap().is_none());
    assert!(store.database(&app.id).unwrap().tables().unwrap().is_empty());
}

#[test]
fn a_locked_or_stale_app_refuses_the_save() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let app = store.create("Habits", None, None).unwrap();
    let staged = stage(&store, &app.id, "<p></p>", &[]);
    store.update(&app.id, |a| a.locked = true).unwrap();
    assert_eq!(store.save_staged(&app.id, None).unwrap(), StagedSave::Done(Saved::Locked));

    store.update(&app.id, |a| a.locked = false).unwrap();
    let change = Change {
        expected_latest: 3,
        page_sha256: staged.page_sha256.unwrap(),
        manifest: staged.manifest,
        refuse_if_locked: true,
        summary: None,
    };
    assert_eq!(store.save(&app.id, change).unwrap(), Saved::Stale { current: 0, latest: 0 });
}

#[test]
fn a_draft_needs_a_page_and_a_staged_change() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let app = store.create("Habits", None, None).unwrap();
    assert_eq!(store.save_staged(&app.id, None).unwrap(), StagedSave::NothingStaged);
    let staged = store.stage_base(&app).unwrap();
    store.put_staged(&app.id, &staged).unwrap();
    assert_eq!(store.save_staged(&app.id, None).unwrap(), StagedSave::NoPage);
    assert_eq!(staged.manifest.migrations, Vec::<Migration>::new());
}

#[test]
fn kept_files_are_read_back_and_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let app = store.create("Habits", None, None).unwrap();
    let file = store.keep_file(&app.id, "a.txt", "text/plain", b"hi", "upload").unwrap().unwrap();
    assert_eq!(store.file_bytes(&app.id, &file.id).unwrap().unwrap(), b"hi");
    assert!(store.delete_file(&app.id, &file.id).unwrap());
    assert!(store.file_bytes(&app.id, &file.id).unwrap().is_none());
}

#[test]
fn an_account_sees_only_its_own_apps_and_removal_takes_them() {
    let dir = tempfile::tempdir().unwrap();
    let mine = store(&dir);
    let theirs = AppStore::open(dir.path(), "acct2").unwrap();
    let app = mine.create("Habits", None, None).unwrap();
    assert!(theirs.get(&app.id).unwrap().is_none());
    assert!(theirs.list().unwrap().is_empty());
    assert_eq!(mine.list().unwrap().len(), 1);

    remove_account(dir.path(), "acct1").unwrap();
    assert!(mine.list().unwrap().is_empty());
    remove_account(dir.path(), "acct1").unwrap();
}

#[test]
fn no_id_reaches_outside_the_account() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    for bad in ["", "ap_../x", "ap_a/b", "pg_abc", "..", "ap_a.b"] {
        assert!(store.get(bad).unwrap().is_none(), "{bad:?}");
        assert!(store.database(bad).is_err(), "{bad:?}");
    }
    assert!(AppStore::open(dir.path(), "../x").is_err());
}

#[test]
fn a_record_that_does_not_say_who_named_it_is_protected() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let app = store.create("", None, None).unwrap();
    assert_eq!((app.name.as_str(), app.name_by_person, app.icon_by_person), ("Untitled app", false, false));

    let mut old = serde_json::to_value(&app).unwrap();
    for field in ["picture", "name_by_person", "icon_by_person"] {
        old.as_object_mut().unwrap().remove(field);
    }
    let read: AppRecord = serde_json::from_value(old).unwrap();
    assert!(read.name_by_person && read.icon_by_person && read.picture.is_none());
}
