use super::*;
use crate::schema::{VizierChannelId, VizierSession};
use crate::storage::history::HistoryStorage;
use crate::storage::sqlite::SqlStorage;
use crate::tests_support::test_store;

fn store() -> SqlStore {
    test_store(|| {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        SqlStorage::init_schema(&conn).unwrap();
        SqlStore::sqlite(conn)
    })
}

fn session() -> VizierSession {
    VizierSession("a".into(), VizierChannelId::HTTP("sam".into(), "c".into()), Some("t".into()))
}

/// Entries as they were saved before there was a `text` column.
async fn old_entries(storage: &SqlStorage, texts: &[&str]) {
    for text in texts {
        storage
            .save_session_history(
                session(),
                crate::schema::SessionHistoryContent::AssistantMessage(text.to_string()),
            )
            .await
            .unwrap();
    }
    storage
        .conn
        .lock()
        .unwrap()
        .execute("UPDATE session_history SET text = NULL, author = NULL", [])
        .unwrap();
}

async fn found(storage: &SqlStorage, word: &str) -> u64 {
    storage
        .count_text_matches(&["a".into()], &[word.into()])
        .await
        .unwrap()
        .iter()
        .map(|m| m.count)
        .sum()
}

#[tokio::test]
async fn old_entries_become_searchable_across_restarts() {
    let store = store();
    let storage = SqlStorage::new(store.clone());
    old_entries(&storage, &["invoice one", "invoice two", "invoice three"]).await;
    assert_eq!(found(&storage, "invoice").await, 0);
    assert!(pending(&store).unwrap());

    // One batch, then as if the process stopped and started again.
    assert!(!fill_batch(&store, 2).unwrap());
    assert_eq!(found(&storage, "invoice").await, 2);
    while !fill_batch(&store, 2).unwrap() {}

    assert_eq!(found(&storage, "invoice").await, 3);
    assert!(!pending(&store).unwrap());
    assert!(fill_batch(&store, 2).unwrap());
    assert_eq!(found(&storage, "invoice").await, 3);
}

crate::postgres_tests!(old_entries_become_searchable_across_restarts);
