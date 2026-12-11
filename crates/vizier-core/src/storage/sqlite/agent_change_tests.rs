//! Who a recorded change is shown to, its order, and that it outlives the agent.

use super::*;
use crate::storage::{agent::AgentStorage, sql::SqlStore};

fn setup() -> SqlStorage {
    let store = crate::tests_support::test_store(|| {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        SqlStorage::init_schema(&conn).unwrap();
        SqlStore::sqlite(conn)
    });
    SqlStorage::new(store)
}

/// Owned by `owner`, asked for by `asker`, `second` seconds in.
fn change(id: &str, owner: Option<&str>, asker: &str, second: i64) -> AgentChange {
    AgentChange {
        id: id.into(),
        agent_id: "research".into(),
        agent_name: "Research".into(),
        owner_id: owner.map(String::from),
        asked_by: asker.into(),
        asked_by_name: asker.to_uppercase(),
        via_agent_id: "steward".into(),
        via_agent_name: "Steward".into(),
        session: "http__x".into(),
        action: AgentChangeAction::IntegrationEdited,
        target: Some("Files".into()),
        fields: vec!["name".into(), "env".into()],
        at: crate::time::from_secs_opt(1_800_000_000 + second, 0).unwrap(),
    }
}

async fn ids(storage: &SqlStorage, viewer: &str, all: bool) -> Vec<String> {
    let rows = storage.list_agent_changes(viewer, all, None, None, 50).await.unwrap();
    rows.into_iter().map(|row| row.id).collect()
}

#[tokio::test]
async fn a_change_reads_back_whole_for_every_action() {
    let storage = setup();
    for (n, action) in AgentChangeAction::ALL.into_iter().enumerate() {
        let saved = AgentChange { action, ..change(&format!("c{n}"), None, "ana", n as i64) };
        storage.record_agent_change(&saved).await.unwrap();
        let read = storage.list_agent_changes("ana", false, None, None, 1).await.unwrap();
        assert_eq!(read, [saved]);
    }
}

#[tokio::test]
async fn it_is_shown_to_its_owner_to_who_asked_and_to_those_who_see_all() {
    let storage = setup();
    storage.record_agent_change(&change("1", Some("ben"), "ana", 1)).await.unwrap();
    storage.record_agent_change(&change("2", None, "ana", 2)).await.unwrap();

    assert_eq!(ids(&storage, "ana", false).await, ["2", "1"], "newest first");
    assert_eq!(ids(&storage, "ben", false).await, ["1"]);
    assert_eq!(ids(&storage, "steward", false).await, Vec::<String>::new());
    assert_eq!(ids(&storage, "zed", false).await, Vec::<String>::new());
    assert_eq!(ids(&storage, "zed", true).await, ["2", "1"]);
}

#[tokio::test]
async fn one_agents_changes_can_be_listed_alone() {
    let storage = setup();
    storage.record_agent_change(&change("1", None, "ana", 1)).await.unwrap();
    let other = AgentChange { agent_id: "ledger".into(), ..change("2", None, "ana", 2) };
    storage.record_agent_change(&other).await.unwrap();

    let rows = storage.list_agent_changes("ana", false, Some("ledger"), None, 50).await.unwrap();
    assert_eq!(rows, [other]);
}

#[tokio::test]
async fn paging_skips_and_repeats_nothing_even_in_the_same_moment() {
    let storage = setup();
    for (id, second) in [("a", 1), ("b", 5), ("c", 5), ("d", 5), ("e", 9)] {
        storage.record_agent_change(&change(id, None, "ana", second)).await.unwrap();
    }
    let mut read = vec![];
    let mut before = None;
    loop {
        let page = storage.list_agent_changes("ana", false, None, before.clone(), 2).await.unwrap();
        let Some(last) = page.last() else { break };
        before = Some((last.at, last.id.clone()));
        read.extend(page.into_iter().map(|row| row.id));
    }
    assert_eq!(read, ["e", "d", "c", "b", "a"]);
}

#[tokio::test]
async fn deleting_the_agent_keeps_its_record() {
    let storage = setup();
    storage.create_agent("research", &crate::tests_support::agent_config("Research")).await.unwrap();
    storage.record_agent_change(&change("1", Some("ben"), "ana", 1)).await.unwrap();

    storage.delete_agent("research").await.unwrap();

    assert_eq!(ids(&storage, "ben", false).await, ["1"]);
}
