use super::SqlStorage;
use crate::schema::{
    SessionHistoryContent, VizierChannelId, VizierRequest, VizierRequestContent,
    VizierSession,
};
use crate::storage::history::HistoryStorage;
use crate::storage::reaction::{ReactionStorage, Reactor};
use crate::storage::session::SessionStorage;
use crate::storage::sql::SqlStore;
use crate::tests_support::test_store;

fn storage() -> SqlStorage {
    SqlStorage::new(test_store(|| {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        SqlStorage::init_schema(&conn).unwrap();
        SqlStore::sqlite(conn)
    }))
}

fn session(agent: &str, topic: &str) -> VizierSession {
    VizierSession(agent.into(), VizierChannelId::HTTP("sam".into(), "c".into()), Some(topic.into()))
}

fn request(content: VizierRequestContent) -> SessionHistoryContent {
    SessionHistoryContent::Request(VizierRequest { content, ..Default::default() })
}

async fn save(storage: &SqlStorage, agent: &str, topic: &str, content: SessionHistoryContent) -> String {
    storage.save_session_history(session(agent, topic), content).await.unwrap()
}

async fn count(storage: &SqlStorage, words: &[&str]) -> u64 {
    let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    storage
        .count_text_matches(&["a".into()], &words)
        .await
        .unwrap()
        .iter()
        .map(|m| m.count)
        .sum()
}

#[tokio::test]
async fn messages_are_found_by_the_start_of_every_word() {
    let storage = storage();
    save(&storage, "a", "t", request(VizierRequestContent::Chat("the Hartmann invoices".into()))).await;
    save(&storage, "a", "t", SessionHistoryContent::AssistantMessage("checked one invoice".into())).await;
    save(&storage, "b", "t", SessionHistoryContent::AssistantMessage("invoice elsewhere".into())).await;

    assert_eq!(count(&storage, &["invo"]).await, 2);
    assert_eq!(count(&storage, &["invoice", "hart"]).await, 1);
    assert_eq!(count(&storage, &["voice"]).await, 0);
    // Query syntax is only ever text.
    assert_eq!(count(&storage, &["\"invoice", "OR"]).await, 0);

    let sessions = storage.count_text_matches(&["a".into()], &["invoice".into()]).await.unwrap();
    let matches = storage.text_matches(&sessions, &["invoice".into()], 10).await.unwrap();
    assert_eq!(matches.len(), 2);
    assert_eq!(matches[0].text, "checked one invoice");
    assert_eq!(matches[1].author, crate::schema::TextAuthor::Person);
}

#[tokio::test]
async fn tool_output_and_scheduled_prompts_are_not_found() {
    let storage = storage();
    save(&storage, "a", "t", SessionHistoryContent::ToolResult { call_id: "1".into(), content: "invoice".into() }).await;
    save(&storage, "a", "t", request(VizierRequestContent::Unattended("invoice run".into()))).await;
    save(&storage, "a", "t", request(VizierRequestContent::Command("/invoice".into()))).await;
    assert_eq!(count(&storage, &["invoice"]).await, 0);
}

#[tokio::test]
async fn deleting_a_conversation_removes_its_matches_and_a_reaction_changes_nothing() {
    let storage = storage();
    let uid = save(&storage, "a", "keep", SessionHistoryContent::AssistantMessage("invoice kept".into())).await;
    save(&storage, "a", "drop", SessionHistoryContent::AssistantMessage("invoice gone".into())).await;

    storage
        .add_reaction(&uid, &Reactor { kind: Default::default(), id: "sam".into(), name: None }, "+")
        .await
        .unwrap();
    assert_eq!(count(&storage, &["invoice"]).await, 2);

    storage
        .delete_session("a".into(), session("a", "drop").1, "drop".into())
        .await
        .unwrap();
    assert_eq!(count(&storage, &["invoice"]).await, 1);
}

crate::postgres_tests!(
    messages_are_found_by_the_start_of_every_word,
    tool_output_and_scheduled_prompts_are_not_found,
    deleting_a_conversation_removes_its_matches_and_a_reaction_changes_nothing,
);
