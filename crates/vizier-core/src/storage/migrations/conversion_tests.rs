//! Rows written the way the previous version wrote them read back the same once converted.

use serde_json::{Value, json};

use super::*;
use crate::storage::sql::Backend;
use crate::{
    schema::{
        AgentConfig, Preset, Requester, Share, ShareGrant, Task, TaskSchedule, Trigger, VizierChannelId,
        VizierSessionDetail, trigger::OverlapPolicy, trigger::TriageConfig,
    },
    storage::{
        agent::AgentStorage, session::SessionStorage, sql::SqlStore, sqlite::SqlStorage,
        task::TaskStorage, trigger::TriggerStorage,
    },
};

/// The last PostgreSQL migration before the tables are rebuilt.
const PREVIOUS_POSTGRES_LAYOUT: i64 = 28;

/// A database as the previous version left it.
fn baseline() -> SqlStore {
    crate::tests_support::test_store_through(PREVIOUS_POSTGRES_LAYOUT, || {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        SqlStorage::init_baseline(&conn).unwrap();
        SqlStore::sqlite(conn)
    })
}

fn convert(store: &SqlStore) -> SqlStorage {
    {
        let conn = store.lock().unwrap();
        match conn.backend() {
            Backend::Sqlite => apply_all(&conn).unwrap(),
            Backend::Postgres => crate::storage::sql::postgres::migrate(&conn).unwrap(),
        }
    }
    SqlStorage::new(store.clone())
}

fn as_json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap()
}

fn agents() -> Vec<(&'static str, AgentConfig)> {
    let mut shared = crate::tests_support::agent_config("pele");
    shared.owner_id = Some("ana".into());
    shared.description = Some("keeps the books".into());
    shared.avatar_url = Some("/files/pele.png".into());
    shared.system_prompt = Some("be brief".into());
    shared.core = Some("an old identity".into());
    let mut custom = Share::new("cy", Preset::Chat);
    custom.grants.insert(ShareGrant::MemoryWrite);
    shared.shared_to = vec![Share::new("sam", Preset::Full), custom, Share::new("dee", Preset::Chat)];
    vec![("pele", shared), ("plain", crate::tests_support::agent_config("plain"))]
}

fn tasks() -> Vec<Task> {
    let task = |slug: &str, schedule, requester| Task {
        slug: slug.into(),
        requester,
        agent_id: "pele".into(),
        title: format!("Task {slug}"),
        instruction: "count the invoices\nand say".into(),
        is_active: slug == "weekly",
        schedule,
        last_executed_at: (slug == "weekly").then(crate::time::now),
        timestamp: crate::time::now(),
    };
    vec![
        task("weekly", TaskSchedule::CronTask("0 9 * * 1".into()), Requester::User("@ana (DiscordId: 1)".into())),
        task("once", TaskSchedule::OneTimeTask(crate::time::now()), Requester::Agent("pele".into())),
    ]
}

fn sessions() -> Vec<VizierSessionDetail> {
    let detail = |channel, topic: Option<&str>, is_thinking| VizierSessionDetail {
        agent_id: "pele".into(),
        channel,
        topic: topic.map(String::from),
        title: "Q4 supplier invoices".into(),
        is_thinking,
    };
    vec![
        detail(VizierChannelId::HTTP("ana".into(), "vizier-webui".into()), Some("q4"), true),
        detail(VizierChannelId::DiscordChanel(42), None, false),
    ]
}

fn trigger() -> Trigger {
    Trigger {
        id: "tr_1".into(),
        agent_id: "pele".into(),
        slug: "new-booking".into(),
        kind: "webhook".into(),
        title: "New booking".into(),
        instruction: "tell me".into(),
        settings: json!({ "secret": "s3cr3t" }),
        requester: Requester::User("ana".into()),
        delivers_to: Some("ana".into()),
        is_active: true,
        awaiting_approval: true,
        needs_attention: Some("the model was removed".into()),
        secret_held: true,
        overlap: OverlapPolicy::Drop,
        hourly_limit: Some(5),
        cooldown_secs: 30,
        triage: Some(TriageConfig {
            criteria: "only urgent".into(),
            provider: Some("dummyplug".into()),
            model: None,
            calls_per_hour: 7,
        }),
        summary_hours: Some(24),
        last_summary_at: Some(crate::time::now()),
        created_at: crate::time::now(),
        last_fired_at: None,
    }
}

fn old_agent(conn: &Connection<'_>, agent_id: &str, data: &str) {
    conn.execute("INSERT INTO agent_config (agent_id, data) VALUES (?1, ?2)", params![agent_id, data])
        .unwrap();
}

fn old_task(conn: &Connection<'_>, id: &str, task: &Task, data: &str) {
    conn.execute(
        "INSERT INTO task (id, agent_id, slug, is_active, data) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, task.agent_id, task.slug, task.is_active as i64, data],
    )
    .unwrap();
}

fn old_session(conn: &Connection<'_>, id: &str, detail: &VizierSessionDetail, data: &str) {
    conn.execute(
        "INSERT INTO session_detail (id, agent_id, channel, topic, data) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, detail.agent_id, detail.channel.to_slug(), detail.topic, data],
    )
    .unwrap();
}

fn old_trigger(conn: &Connection<'_>, trigger: &Trigger, data: &str) {
    conn.execute(
        "INSERT INTO agent_trigger (id, agent_id, slug, kind, is_active, settings, data, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            trigger.id,
            trigger.agent_id,
            trigger.slug,
            trigger.kind,
            trigger.accepts_events() as i64,
            trigger.settings.to_string(),
            data,
            trigger.created_at.timestamp_millis()
        ],
    )
    .unwrap();
}

#[tokio::test]
async fn converted_rows_read_back_as_they_were_written() {
    let store = baseline();
    let (agents, tasks, sessions, trigger) = (agents(), tasks(), sessions(), trigger());
    {
        let conn = store.lock().unwrap();
        for (agent_id, config) in &agents {
            old_agent(&conn, agent_id, &serde_json::to_string(config).unwrap());
        }
        for task in &tasks {
            let id = format!("{}/{}", task.agent_id, task.slug);
            old_task(&conn, &id, task, &serde_json::to_string(task).unwrap());
        }
        for (i, detail) in sessions.iter().enumerate() {
            old_session(&conn, &format!("s{i}"), detail, &serde_json::to_string(detail).unwrap());
        }
        // A share from before shares carried grants is a bare user id.
        let mut bare = as_json(&crate::tests_support::agent_config("bare"));
        bare["shared_to"] = json!(["sam"]);
        old_agent(&conn, "bare", &bare.to_string());
        let mut stored = trigger.clone();
        stored.settings = Value::Null;
        old_trigger(&conn, &trigger, &serde_json::to_string(&stored).unwrap());
    }

    let storage = convert(&store);
    for (agent_id, config) in &agents {
        let read = storage.get_agent(agent_id).await.unwrap().unwrap();
        assert_eq!(as_json(&read), as_json(config), "{agent_id}");
    }
    for task in &tasks {
        let read = storage.get_task("pele".into(), task.slug.clone()).await.unwrap().unwrap();
        assert_eq!(as_json(&read), as_json(task), "{}", task.slug);
    }
    let mut read = storage.get_session_list("pele".into(), None).await.unwrap();
    read.sort_by_key(|d| d.topic.is_none());
    assert_eq!(as_json(&read), as_json(&sessions));
    assert_eq!(storage.thinking_agents().await.unwrap().len(), 1);
    // The settings were stored plain here; the trigger reads them back with everything else.
    let read = storage.get_trigger("pele", "new-booking").await.unwrap().unwrap();
    assert_eq!(as_json(&read), as_json(&trigger));
    // It awaits approval, so nothing watches it yet, but its summary still goes out.
    assert!(storage.accepting_triggers("webhook").await.unwrap().is_empty());
    assert_eq!(storage.summarising_triggers().await.unwrap().len(), 1);

    let visible = |who: &'static str| {
        let storage = &storage;
        async move {
            let mut ids: Vec<String> =
                storage.agents_visible_to(who, false).await.unwrap().into_iter().map(|(id, _)| id).collect();
            ids.sort();
            ids
        }
    };
    let bare = storage.get_agent("bare").await.unwrap().unwrap();
    assert_eq!(bare.shared_to, [Share::new("sam", Preset::Chat)]);
    assert_eq!(visible("sam").await, ["bare", "pele"]);
    assert_eq!(visible("dee").await, ["pele"]);
    assert_eq!(visible("nobody").await, Vec::<String>::new());

    storage.delete_agent("pele").await.unwrap();
    let conn = store.lock().unwrap();
    let shares: i64 = conn.query_row("SELECT COUNT(*) FROM agent_share WHERE agent_id = 'pele'", [], |r| r.get(0)).unwrap();
    assert_eq!(shares, 0);
}

#[tokio::test]
async fn an_unreadable_row_is_kept_aside_and_the_rest_converted() {
    let store = baseline();
    let (agents, tasks, sessions, trigger) = (agents(), tasks(), sessions(), trigger());
    {
        let conn = store.lock().unwrap();
        old_agent(&conn, "broken", "{not json");
        old_agent(&conn, agents[1].0, &serde_json::to_string(&agents[1].1).unwrap());
        old_task(&conn, "pele/broken", &tasks[1], "{not json");
        old_task(&conn, "pele/weekly", &tasks[0], &serde_json::to_string(&tasks[0]).unwrap());
        old_session(&conn, "broken", &sessions[0], "[]");
        old_trigger(&conn, &trigger, "{}");
    }

    let storage = convert(&store);
    assert_eq!(storage.list_agents().await.unwrap().len(), 1);
    assert_eq!(storage.get_task_list(None, None).await.unwrap().len(), 1);
    assert!(storage.get_session_list("pele".into(), None).await.unwrap().is_empty());
    assert!(storage.list_triggers(None).await.unwrap().is_empty());

    let conn = store.lock().unwrap();
    let kept: Vec<String> = conn
        .query_all("SELECT source_table || ':' || row_key FROM storage_quarantine ORDER BY 1", ())
        .unwrap()
        .iter()
        .map(|row| row.get(0).unwrap())
        .collect();
    assert_eq!(
        kept,
        ["agent_config:broken", "agent_trigger:tr_1", "session_detail:broken", "task:pele/broken"]
    );
}

crate::postgres_tests!(
    converted_rows_read_back_as_they_were_written,
    an_unreadable_row_is_kept_aside_and_the_rest_converted,
);
