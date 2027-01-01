use std::io::{Cursor, Read, Write};

use serde_json::json;
use std::sync::atomic::AtomicBool;

use super::*;
use crate::apps::store::Change;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really a picture";

fn store(dir: &tempfile::TempDir, account: &str) -> AppStore {
    AppStore::open(dir.path(), account).unwrap()
}

fn save(store: &AppStore, app_id: &str, expected_latest: u32, page: &str, migrations: &[&str]) {
    let mut manifest = Manifest::draft();
    manifest.name = "Expense tracker".into();
    manifest.migrations = migrations
        .iter()
        .enumerate()
        .map(|(i, sql)| serde_json::from_value(json!({ "seq": i + 1, "sql": sql })).unwrap())
        .collect();
    let page_sha256 = store.put_blob(app_id, page.as_bytes()).unwrap();
    let change = Change {
        expected_latest,
        page_sha256,
        manifest,
        refuse_if_locked: false,
        summary: None,
    };
    store.save(app_id, change).unwrap();
}

/// An app with a table, a row, saved state, a kept file and a picture.
fn full(store: &AppStore) -> String {
    let id = store
        .create("Expense tracker", Some("wallet"), Some("scout"))
        .unwrap()
        .id;
    save(
        store,
        &id,
        0,
        "<h1>spent</h1>",
        &["create table spent(id integer primary key, what text)"],
    );
    let database = store.database(&id).unwrap();
    database
        .query(
            "insert into spent(what) values ('rice')",
            &[],
            super::super::database::QueryMode::Write,
            PAGE_QUERY,
        )
        .unwrap();
    database.save_state(&json!({ "month": 12 }), None).unwrap();
    store
        .keep_file(&id, "receipt.txt", "text/plain", b"paid", "upload")
        .unwrap()
        .unwrap();
    let picture = store.put_blob(&id, PNG).unwrap();
    store.update(&id, |a| a.picture = Some(picture)).unwrap();
    id
}

fn exported(dir: &tempfile::TempDir, with_data: bool) -> PathBuf {
    let mine = store(dir, "mine");
    let id = full(&mine);
    let to = dir.path().join(format!("{with_data}.vzapp"));
    mine.export(&id, with_data, &to, &AtomicBool::new(false)).unwrap();
    to
}

#[test]
fn without_data_the_app_arrives_empty() {
    let dir = tempfile::tempdir().unwrap();
    let file = exported(&dir, false);
    let preview = inspect(&file).unwrap();
    assert_eq!((preview.name.as_str(), preview.data), ("Expense tracker", None));
    assert!(preview.picture.unwrap().starts_with("data:image/png;base64,"));

    let theirs = store(&dir, "theirs");
    let app = theirs.add_from(&file, Some("pele")).unwrap();
    assert_eq!(
        (app.current_version, app.driver.as_deref(), app.locked, app.topics.len()),
        (1, Some("pele"), false, 0)
    );
    let database = theirs.database(&app.id).unwrap();
    assert_eq!(database.tables().unwrap()[0].rows, 0);
    assert_eq!(database.state().unwrap().value, None);
    assert!(database.files().unwrap().is_empty());
}

#[test]
fn with_data_the_rows_state_and_files_are_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let file = exported(&dir, true);
    assert_eq!(inspect(&file).unwrap().data.map(|d| (d.rows, d.files)), Some((1, 1)));

    let theirs = store(&dir, "theirs");
    let app = theirs.add_from(&file, None).unwrap();
    let database = theirs.database(&app.id).unwrap();
    assert_eq!(database.tables().unwrap()[0].rows, 1);
    assert_eq!(database.state().unwrap().value, Some(json!({ "month": 12 })));
    let kept = database.files().unwrap();
    assert_eq!(theirs.file_bytes(&app.id, &kept[0].id).unwrap().unwrap(), b"paid");

    // A second time gives a second app, and the copy can go on being saved.
    let again = theirs.add_from(&file, None).unwrap();
    assert_ne!(again.id, app.id);
    assert_eq!(theirs.list().unwrap().len(), 2);
    save(
        &theirs,
        &app.id,
        1,
        "<h1>2</h1>",
        &[
            "create table spent(id integer primary key, what text)",
            "create table more(a)",
        ],
    );
    assert_eq!(theirs.get(&app.id).unwrap().unwrap().latest_version, 2);
}

#[test]
fn only_the_running_version_goes_with_the_migrations_the_data_has_run() {
    let dir = tempfile::tempdir().unwrap();
    let mine = store(&dir, "mine");
    let id = full(&mine);
    save(
        &mine,
        &id,
        1,
        "<h1>second</h1>",
        &[
            "create table spent(id integer primary key, what text)",
            "create table more(a)",
        ],
    );
    mine.run_version(&id, 1).unwrap();
    let file = dir.path().join("a.vzapp");
    mine.export(&id, true, &file, &AtomicBool::new(false)).unwrap();

    let theirs = store(&dir, "theirs");
    let app = theirs.add_from(&file, None).unwrap();
    let version = theirs.version(&app.id, 1).unwrap().unwrap();
    assert_eq!(
        theirs.blob(&app.id, &version.page_sha256).unwrap().unwrap(),
        b"<h1>spent</h1>"
    );
    assert_eq!(version.manifest.migrations.len(), 2);
    assert_eq!(theirs.database(&app.id).unwrap().tables().unwrap().len(), 2);
}

#[test]
fn a_draft_is_not_exported() {
    let dir = tempfile::tempdir().unwrap();
    let mine = store(&dir, "mine");
    let id = mine.create("Empty", None, None).unwrap().id;
    let to = dir.path().join("a.vzapp");
    assert!(matches!(
        mine.export(&id, false, &to, &AtomicBool::new(false)),
        Err(BundleError::Refused(_))
    ));
    assert!(!to.exists());
}

type Entries = Vec<(String, Vec<u8>)>;

/// The file with its entries changed by `change`.
fn altered(file: &Path, change: impl FnOnce(&mut Entries)) -> PathBuf {
    let mut zip = ZipArchive::new(fs::File::open(file).unwrap()).unwrap();
    let mut entries: Entries = (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut bytes = vec![];
            entry.read_to_end(&mut bytes).unwrap();
            (entry.name().unwrap().into_owned(), bytes)
        })
        .collect();
    change(&mut entries);
    let mut writer = ZipWriter::new(Cursor::new(vec![]));
    for (name, bytes) in entries {
        writer.start_file(name, SimpleFileOptions::default()).unwrap();
        writer.write_all(&bytes).unwrap();
    }
    let to = file.with_extension("altered");
    fs::write(&to, writer.finish().unwrap().into_inner()).unwrap();
    to
}

fn header(entries: &mut Entries, change: impl FnOnce(&mut Value)) {
    let (_, bytes) = entries.iter_mut().find(|(name, _)| name == HEADER).unwrap();
    let mut value: Value = serde_json::from_slice(bytes).unwrap();
    change(&mut value);
    *bytes = serde_json::to_vec(&value).unwrap();
}

/// Run `sql` on the database inside the file.
fn meddle(entries: &mut Entries, sql: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.sqlite");
    let (_, bytes) = entries.iter_mut().find(|(name, _)| name == DATABASE).unwrap();
    fs::write(&path, &bytes).unwrap();
    rusqlite::Connection::open(&path).unwrap().execute_batch(sql).unwrap();
    *bytes = fs::read(&path).unwrap();
}

#[test]
fn a_file_that_breaks_a_rule_adds_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = exported(&dir, true);
    let theirs = store(&dir, "theirs");
    let account = theirs.root().to_path_buf();
    fs::create_dir_all(&account).unwrap();

    type Change = Box<dyn FnOnce(&mut Entries)>;
    let cases: Vec<(&str, Change)> = vec![
        (
            "tables are not",
            Box::new(|e| meddle(e, "create trigger t after insert on spent begin delete from spent; end")),
        ),
        (
            "tables are not",
            Box::new(|e| meddle(e, "create view v as select * from spent")),
        ),
        ("tables are not", Box::new(|e| meddle(e, "create table extra(a)"))),
        (
            "kept files do not match",
            Box::new(|e| meddle(e, "delete from _vizier_files")),
        ),
        (
            "damaged",
            Box::new(|e| {
                e.iter_mut()
                    .filter(|(n, _)| n.starts_with("blobs/"))
                    .for_each(|(_, b)| b.push(b' '))
            }),
        ),
        ("damaged", Box::new(|e| e.retain(|(n, _)| !n.starts_with("blobs/")))),
        ("doesn't", Box::new(|e| e.push(("notes.txt".into(), vec![1])))),
        ("doesn't", Box::new(|e| e.push(("../x".into(), vec![1])))),
        ("doesn't", Box::new(|e| e.push(("files/../x".into(), vec![1])))),
        (
            "newer than this one",
            Box::new(|e| header(e, |h| h["format"] = json!(2))),
        ),
        (
            "newer than this one",
            Box::new(|e| header(e, |h| h["manifest"]["manifest_version"] = json!(2))),
        ),
        ("needs a name", Box::new(|e| header(e, |h| h["name"] = json!(" ")))),
        (
            "the page is larger",
            Box::new(|e| {
                let big = vec![b'a'; MAX_VERSION_BYTES + 1];
                let sha = digest(&big);
                let mut old = String::new();
                header(e, |h| {
                    old = h["page_sha256"].as_str().unwrap().into();
                    h["page_sha256"] = json!(sha);
                });
                e.retain(|(n, _)| !n.ends_with(&old));
                e.push((format!("blobs/{sha}"), big));
            }),
        ),
        ("isn't an app file", Box::new(|e| e.retain(|(n, _)| n != HEADER))),
    ];
    for (says, change) in cases {
        let bad = altered(&file, change);
        match theirs.add_from(&bad, None) {
            Err(BundleError::Refused(why)) => assert!(why.contains(says), "expected {says:?}, got {why:?}"),
            other => panic!("expected {says:?}, got {other:?}"),
        }
        assert_eq!(
            fs::read_dir(&account).unwrap().count(),
            0,
            "{says} left something behind"
        );
    }

    fs::write(&file, b"not a zip").unwrap();
    assert!(matches!(inspect(&file), Err(BundleError::Refused(_))));
}

#[test]
fn a_half_built_import_is_cleared_when_the_store_opens() {
    let dir = tempfile::tempdir().unwrap();
    let left = dir.path().join("apps").join("theirs").join(format!("{BUILDING}abc"));
    fs::create_dir_all(&left).unwrap();
    store(&dir, "theirs");
    assert!(!left.exists());
}

#[test]
fn a_file_is_named_after_the_app() {
    assert_eq!(filename("Expense tracker"), "expense-tracker.vzapp");
    assert_eq!(filename("  ??  "), "app.vzapp");
}

#[test]
fn a_cancelled_export_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mine = store(&dir, "mine");
    let id = full(&mine);
    let out = tempfile::tempdir().unwrap();
    let to = out.path().join("a.vzapp");
    assert!(mine.export(&id, true, &to, &AtomicBool::new(true)).is_err());
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 0);
}
