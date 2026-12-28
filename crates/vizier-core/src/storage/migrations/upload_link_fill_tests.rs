use super::*;
use crate::schema::{SessionHistoryContent, VizierAttachmentContent, VizierChannelId, VizierRequest};
use crate::storage::history::HistoryStorage;
use crate::storage::reaction::ReactionStorage;
use crate::storage::session_file::SessionFileStorage;
use crate::storage::sqlite::SqlStorage;
use crate::storage::upload::UploadStorage;
use crate::tests_support::test_store;

fn store() -> SqlStore {
    test_store(|| {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        SqlStorage::init_schema(&conn).unwrap();
        SqlStore::sqlite(conn)
    })
}

fn session(topic: &str) -> VizierSession {
    VizierSession("a".into(), VizierChannelId::HTTP("sam".into(), "c".into()), Some(topic.into()))
}

fn file(id: &str) -> VizierAttachment {
    VizierAttachment { filename: "a.png".into(), content: VizierAttachmentContent::Local(format!("{UPLOAD_URL}{id}")) }
}

async fn say(storage: &SqlStorage, topic: &str, content: SessionHistoryContent) -> String {
    storage.save_session_history(session(topic), content).await.unwrap()
}

async fn sessions(storage: &SqlStorage, id: &str) -> Vec<VizierSession> {
    storage.upload_access(id).await.unwrap().sessions
}

/// Attached, shown in text, kept as a conversation file or as a reply's recording: every older
/// upload is linked, and one an entry written later only names in its text is not.
#[tokio::test]
async fn older_files_are_linked_across_restarts_and_later_text_is_not_trusted() {
    let store = store();
    let storage = SqlStorage::new(store.clone());
    let sent = VizierRequest { attachments: vec![file("attached")], ..Default::default() };
    say(&storage, "t", SessionHistoryContent::Request(sent)).await;
    say(&storage, "t", SessionHistoryContent::AssistantMessage(format!("![x]({UPLOAD_URL}shown) done"))).await;
    let reply = say(&storage, "t", SessionHistoryContent::AssistantMessage("hello".into())).await;
    storage.save_reply_audio(&reply, &file("spoken")).await.unwrap();
    storage.save_session_file(&session("t"), "k.txt", "text/plain", 1, "kept").await.unwrap();
    store.lock().unwrap().execute("DELETE FROM upload_link", []).unwrap();

    begin(&store).unwrap();
    say(&storage, "other", SessionHistoryContent::AssistantMessage(format!("{UPLOAD_URL}shown"))).await;

    // One batch, then as if the process stopped and started again.
    assert!(!fill_batch(&store, 1).unwrap());
    begin(&store).unwrap();
    while !fill_batch(&store, 1).unwrap() {}

    for id in ["attached", "shown", "spoken", "kept"] {
        assert_eq!(sessions(&storage, id).await, [session("t")], "{id}");
    }
    assert!(fill_batch(&store, 1).unwrap(), "it runs once");
}

#[tokio::test]
async fn an_id_in_a_message_links_nothing_and_a_deleted_upload_is_forgotten() {
    let storage = SqlStorage::new(store());
    say(&storage, "t", SessionHistoryContent::AssistantMessage(format!("{UPLOAD_URL}secret"))).await;
    assert!(sessions(&storage, "secret").await.is_empty());

    storage.set_upload_owner("f", "sam").await.unwrap();
    storage.add_session_file(&session("t"), "f.txt", "text/plain", 1, "f").await.unwrap();
    let access = storage.upload_access("f").await.unwrap();
    assert_eq!((access.owner.as_deref(), access.sessions), (Some("sam"), vec![session("t")]));
    storage.forget_upload("f").await.unwrap();
    assert_eq!(storage.upload_access("f").await.unwrap(), Default::default());
}

crate::postgres_tests!(
    older_files_are_linked_across_restarts_and_later_text_is_not_trusted,
    an_id_in_a_message_links_nothing_and_a_deleted_upload_is_forgotten,
);
