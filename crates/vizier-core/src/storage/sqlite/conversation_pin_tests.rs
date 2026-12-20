//! The storage rules of pins: one person's, idempotent, gone with the person.

use super::*;
use crate::storage::{sql::{SqlStore, params}, user::UserStorage};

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

#[tokio::test]
async fn a_pin_is_only_its_persons_and_its_agents() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    let bob = user(&storage, "bob").await;
    storage.set_conversation_pin(&alice, "shen", "discord__1", true).await.unwrap();
    assert_eq!(storage.pinned_conversations(&alice, "shen").await.unwrap(), vec!["discord__1"]);
    assert!(storage.pinned_conversations(&bob, "shen").await.unwrap().is_empty());
    assert!(storage.pinned_conversations(&alice, "nancy").await.unwrap().is_empty());
}

#[tokio::test]
async fn pinning_twice_and_unpinning_what_isnt_pinned_change_nothing() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    storage.set_conversation_pin(&alice, "shen", "c", true).await.unwrap();
    storage.set_conversation_pin(&alice, "shen", "c", true).await.unwrap();
    assert_eq!(storage.pinned_conversations(&alice, "shen").await.unwrap().len(), 1);
    storage.set_conversation_pin(&alice, "shen", "c", false).await.unwrap();
    storage.set_conversation_pin(&alice, "shen", "c", false).await.unwrap();
    assert!(storage.pinned_conversations(&alice, "shen").await.unwrap().is_empty());
}

#[tokio::test]
async fn pins_go_with_the_person() {
    let storage = setup();
    let alice = user(&storage, "alice").await;
    storage.set_conversation_pin(&alice, "shen", "c", true).await.unwrap();
    {
        let conn = storage.conn.lock().unwrap();
        conn.execute("DELETE FROM \"user\" WHERE user_id = ?1", params![alice]).unwrap();
    }
    assert!(storage.pinned_conversations(&alice, "shen").await.unwrap().is_empty());
}
