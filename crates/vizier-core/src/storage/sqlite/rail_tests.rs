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
async fn a_section_left_out_is_kept() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    storage.update_rail(&alice, Some(vec![tile("shen"), tile("nancy")]), None).await.unwrap();
    let after = storage.update_rail(&alice, None, Some(vec![tile("notes")])).await.unwrap();
    assert_eq!(after.agents, vec![tile("shen"), tile("nancy")]);
    assert_eq!(after.apps, vec![tile("notes")]);
    assert_eq!(storage.get_rail(&alice).await.unwrap(), Some(after));
}

#[tokio::test]
async fn an_update_replaces_it_does_not_append() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    storage.update_rail(&alice, Some(vec![tile("a"), tile("b")]), None).await.unwrap();
    let after = storage.update_rail(&alice, Some(vec![tile("b")]), None).await.unwrap();
    assert_eq!(after.agents, vec![tile("b")]);
}

#[tokio::test]
async fn an_empty_list_empties_the_section() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    storage.update_rail(&alice, Some(vec![tile("a")]), Some(vec![tile("x")])).await.unwrap();
    let after = storage.update_rail(&alice, Some(vec![]), None).await.unwrap();
    assert!(after.agents.is_empty());
    assert_eq!(after.apps, vec![tile("x")]);
}

#[tokio::test]
async fn a_folder_round_trips() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    let agents = vec![tile("nancy"), folder("f_1", &["orion", "vesta"])];
    storage.update_rail(&alice, Some(agents.clone()), None).await.unwrap();
    assert_eq!(storage.get_rail(&alice).await.unwrap().unwrap().agents, agents);
}

#[tokio::test]
async fn people_have_their_own() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    let bob = user(&storage, "bob").await;
    storage.update_rail(&alice, Some(vec![tile("a")]), None).await.unwrap();
    assert_eq!(storage.get_rail(&bob).await.unwrap(), None);
}

#[tokio::test]
async fn deleting_the_person_deletes_the_row() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    storage.update_rail(&alice, Some(vec![tile("a")]), None).await.unwrap();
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
