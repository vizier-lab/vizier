//! The storage rules of the rail arrangement: one document per person, sections replaced
//! separately, gone with the person.

use super::*;
use crate::storage::{sql::SqlStore, user::UserStorage};

fn setup() -> SqlStorage {
    let store = crate::tests_support::test_store(|| {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        SqlStorage::init_schema(&conn).unwrap();
        SqlStore::sqlite(conn)
    });
    SqlStorage::new(store)
}

async fn user(storage: &SqlStorage, username: &str) -> String {
    storage.create_user(username, "hash", "role").await.unwrap().user_id
}

fn tile(id: &str) -> RailEntry {
    RailEntry::Tile { id: id.into() }
}

fn folder(id: &str, tiles: &[&str]) -> RailEntry {
    RailEntry::Folder { id: id.into(), tiles: tiles.iter().map(|t| t.to_string()).collect() }
}

#[tokio::test]
async fn nothing_saved_reads_none() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    assert_eq!(storage.get_rail(&alice).await.unwrap(), None);
}

#[tokio::test]
async fn an_update_replaces_it_does_not_append() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    storage.update_rail(&alice, vec![tile("a"), tile("b")]).await.unwrap();
    let after = storage.update_rail(&alice, vec![tile("b")]).await.unwrap();
    assert_eq!(after.agents, vec![tile("b")]);
    assert_eq!(storage.get_rail(&alice).await.unwrap(), Some(after));
}

#[tokio::test]
async fn apps_saved_by_an_earlier_version_are_left_alone() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    {
        let conn = storage.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO rail_arrangement (user_id, body, updated_at) VALUES (?1, ?2, ?3)",
            params![alice, r#"{"agents":[],"apps":[{"type":"tile","id":"notes"}]}"#, crate::time::stored_now()],
        )
        .unwrap();
    }
    let after = storage.update_rail(&alice, vec![tile("a")]).await.unwrap();
    assert_eq!(after.apps, vec![tile("notes")]);
}

#[tokio::test]
async fn an_empty_list_empties_the_section() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    storage.update_rail(&alice, vec![tile("a")]).await.unwrap();
    assert!(storage.update_rail(&alice, vec![]).await.unwrap().agents.is_empty());
}

#[tokio::test]
async fn a_folder_round_trips() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    let agents = vec![tile("nancy"), folder("f_1", &["orion", "vesta"])];
    storage.update_rail(&alice, agents.clone()).await.unwrap();
    assert_eq!(storage.get_rail(&alice).await.unwrap().unwrap().agents, agents);
}

#[tokio::test]
async fn people_have_their_own() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    let bob = user(&storage, "bob").await;
    storage.update_rail(&alice, vec![tile("a")]).await.unwrap();
    assert_eq!(storage.get_rail(&bob).await.unwrap(), None);
}

#[tokio::test]
async fn deleting_the_person_deletes_the_row() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    storage.update_rail(&alice, vec![tile("a")]).await.unwrap();
    {
        let conn = storage.conn.lock().unwrap();
        conn.execute("DELETE FROM \"user\" WHERE user_id = ?1", params![alice]).unwrap();
    }
    let conn = storage.conn.lock().unwrap();
    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM rail_arrangement", params![], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 0);
}
