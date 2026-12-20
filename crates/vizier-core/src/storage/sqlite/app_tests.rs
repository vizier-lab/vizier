use serde_json::json;

use super::*;
use crate::{
    schema::{NotificationCategory, NotificationDraft, NotificationFilter, NotificationTone},
    storage::{notification::NotificationStorage, sql::SqlStore},
};

fn storage() -> SqlStorage {
    let store = SqlStore::sqlite_in_memory().unwrap();
    {
        let conn = store.lock().unwrap();
        conn.with_rusqlite(|c| {
            c.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
            init_app_schema(c).unwrap();
            crate::storage::sqlite::init_history_schema(c).unwrap();
            crate::storage::sqlite::init_turn_schema(c).unwrap();
            crate::storage::sqlite::init_notification_schema(c).unwrap();
        })
        .unwrap();
    }
    SqlStorage::new(store)
}

fn app(id: &str, owner: &str) -> AppRecord {
    AppRecord {
        id: id.into(),
        owner_user_id: owner.into(),
        name: "Untitled app".into(),
        icon: None,
        description: String::new(),
        current_version: 0,
        latest_version: 0,
        driver_agent_id: Some("archivist".into()),
        last_topic: "topic00001".into(),
        badge: None,
        locked: false,
        locked_at: None,
        db_bytes: 0,
        files_bytes: 0,
        created_at: 10,
        updated_at: 10,
    }
}

fn version(base: Option<u32>) -> NewAppVersion {
    NewAppVersion {
        page_sha256: "abc".into(),
        page_size: 3,
        manifest: json!({"manifest_version": 1}).to_string(),
        base_version: base,
        origin: "driver:archivist".into(),
        from_staged: false,
    }
}

fn named(name: &str) -> AppDetails {
    AppDetails {
        name: Some(name.into()),
        icon: Some("square-check".into()),
        description: None,
    }
}

fn linked(key: &str, href: &str) -> NotificationDraft {
    NotificationDraft {
        event_key: key.into(),
        agent_id: "archivist".into(),
        audience_user_id: None,
        category: NotificationCategory::ChatReply,
        tone: NotificationTone::Default,
        summary: "Replied".into(),
        href: href.into(),
        created_at: crate::time::now(),
        source_session: None,
        source_title: None,
        excerpt: None,
        workspace_id: None,
        author: None,
    }
}

#[tokio::test]
async fn a_removed_app_keeps_its_name_and_its_links_lead_to_the_conversations() {
    let storage = storage();
    // A notification is only kept for an agent that exists.
    storage
        .conn
        .lock()
        .unwrap()
        .execute_batch(
            "CREATE TABLE agent_config (agent_id TEXT PRIMARY KEY, name TEXT);              INSERT INTO agent_config (agent_id) VALUES ('archivist');",
        )
        .unwrap();
    storage.create_app(&app("ap_one", "u1")).await.unwrap();
    storage.update_app_details("ap_one", &named("Habits")).await.unwrap();
    storage
        .insert_notifications(&[
            linked("reply", "/apps/ap_one/t1"),
            linked("the app itself", "/apps/ap_one"),
            // An id that only starts the same way is another app's.
            linked("neighbour", "/apps/ap_onex/t1"),
        ])
        .await
        .unwrap();
    assert!(storage.removed_app("ap_one").await.unwrap().is_none());

    assert!(storage.delete_app("ap_one").await.unwrap());

    let removed = storage.removed_app("ap_one").await.unwrap().unwrap();
    assert_eq!((removed.owner_user_id.as_str(), removed.name.as_str()), ("u1", "Habits"));
    let mut links: Vec<String> = storage
        .list_notifications("u1", &["archivist".into()], NotificationFilter::All, None, 10)
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.href)
        .collect();
    links.sort();
    assert_eq!(links, ["/apps/ap_onex/t1", "/archivist/chat/t1?channel=app__ap_one"]);
}

#[tokio::test]
async fn an_empty_icon_takes_the_icon_away() {
    let storage = storage();
    storage.create_app(&app("ap_one", "u1")).await.unwrap();
    storage.update_app_details("ap_one", &named("Habits")).await.unwrap();
    let icon = |value: Option<&str>| AppDetails {
        icon: value.map(str::to_string),
        ..Default::default()
    };

    storage.update_app_details("ap_one", &icon(None)).await.unwrap();
    assert_eq!(storage.get_app("ap_one").await.unwrap().unwrap().icon.as_deref(), Some("square-check"));
    storage.update_app_details("ap_one", &icon(Some(""))).await.unwrap();
    assert_eq!(storage.get_app("ap_one").await.unwrap().unwrap().icon, None);
}

#[tokio::test]
async fn an_app_is_created_and_read_back_for_its_owner_only() {
    let storage = storage();
    storage.create_app(&app("ap_one", "u1")).await.unwrap();
    storage.create_app(&app("ap_two", "u2")).await.unwrap();

    let mine = storage.list_apps_for_owner("u1").await.unwrap();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0], app("ap_one", "u1"));
    assert!(storage.get_app("ap_none").await.unwrap().is_none());
    assert_eq!(storage.list_apps_for_driver("archivist").await.unwrap().len(), 2);
}

#[tokio::test]
async fn versions_append_only_on_top_of_the_latest_one() {
    let storage = storage();
    storage.create_app(&app("ap_one", "u1")).await.unwrap();

    let first = storage
        .add_app_version("ap_one", 0, &version(None), &named("Habits"), true)
        .await
        .unwrap();
    assert_eq!(first, AppVersionOutcome::Added(1));
    let stored = storage.get_app("ap_one").await.unwrap().unwrap();
    assert_eq!((stored.current_version, stored.latest_version), (1, 1));
    assert_eq!(stored.name, "Habits");
    assert_eq!(stored.icon.as_deref(), Some("square-check"));

    let stale = storage
        .add_app_version("ap_one", 0, &version(Some(0)), &AppDetails::default(), true)
        .await
        .unwrap();
    assert_eq!(stale, AppVersionOutcome::Stale { current: 1, latest: 1 });

    let second = storage
        .add_app_version("ap_one", 1, &version(Some(1)), &AppDetails::default(), true)
        .await
        .unwrap();
    assert_eq!(second, AppVersionOutcome::Added(2));
    assert_eq!(storage.get_app("ap_one").await.unwrap().unwrap().name, "Habits");

    // Rolling back moves the running version only; the next one still builds on the latest.
    assert!(storage.set_app_current_version("ap_one", 1).await.unwrap());
    assert!(!storage.set_app_current_version("ap_one", 9).await.unwrap());
    let behind = storage
        .add_app_version("ap_one", 1, &version(Some(1)), &AppDetails::default(), true)
        .await
        .unwrap();
    assert_eq!(behind, AppVersionOutcome::Stale { current: 1, latest: 2 });
    let third = storage
        .add_app_version("ap_one", 2, &version(Some(2)), &AppDetails::default(), true)
        .await
        .unwrap();
    assert_eq!(third, AppVersionOutcome::Added(3));

    let listed: Vec<u32> = storage
        .list_app_versions("ap_one", Some(3), 10)
        .await
        .unwrap()
        .iter()
        .map(|v| v.version)
        .collect();
    assert_eq!(listed, vec![2, 1]);

    storage
        .set_app_verification("ap_one", 3, &json!({"state": "clean"}))
        .await
        .unwrap();
    storage.set_app_history_uid("ap_one", 3, "h1").await.unwrap();
    let read = storage.get_app_version("ap_one", 3).await.unwrap().unwrap();
    assert_eq!(read.verification, json!({"state": "clean"}));
    assert_eq!(read.history_uid.as_deref(), Some("h1"));
}

#[tokio::test]
async fn a_draft_cannot_be_locked_and_a_locked_app_refuses_a_save() {
    let storage = storage();
    storage.create_app(&app("ap_one", "u1")).await.unwrap();
    assert_eq!(storage.set_app_lock("ap_one", true).await.unwrap(), AppLockOutcome::Draft);
    assert_eq!(storage.set_app_lock("ap_none", true).await.unwrap(), AppLockOutcome::NotFound);

    storage
        .add_app_version("ap_one", 0, &version(None), &named("Habits"), true)
        .await
        .unwrap();
    assert_eq!(storage.set_app_lock("ap_one", true).await.unwrap(), AppLockOutcome::Done);
    let locked = storage.get_app("ap_one").await.unwrap().unwrap();
    assert!(locked.locked && locked.locked_at.is_some());

    let refused = storage
        .add_app_version("ap_one", 1, &version(Some(1)), &AppDetails::default(), true)
        .await
        .unwrap();
    assert_eq!(refused, AppVersionOutcome::Locked);

    // The owner's own saves ignore the lock.
    let owner = storage
        .add_app_version("ap_one", 1, &version(Some(1)), &AppDetails::default(), false)
        .await
        .unwrap();
    assert_eq!(owner, AppVersionOutcome::Added(2));

    storage.set_app_lock("ap_one", false).await.unwrap();
    let unlocked = storage.get_app("ap_one").await.unwrap().unwrap();
    assert!(!unlocked.locked && unlocked.locked_at.is_none());
}

#[tokio::test]
async fn deleting_an_app_removes_everything_recorded_about_it() {
    let storage = storage();
    storage.create_app(&app("ap_one", "u1")).await.unwrap();
    storage
        .add_app_version("ap_one", 0, &version(None), &named("Habits"), true)
        .await
        .unwrap();
    assert!(storage.delete_app("ap_one").await.unwrap());
    assert!(!storage.delete_app("ap_one").await.unwrap());
    assert!(storage.get_app("ap_one").await.unwrap().is_none());
    assert!(storage.get_app_version("ap_one", 1).await.unwrap().is_none());
}

#[tokio::test]
async fn a_schedule_keeps_its_state_and_runs_one_at_a_time() {
    let storage = storage();
    storage.create_app(&app("ap_one", "u1")).await.unwrap();
    let schedule = AppScheduleRecord {
        app_id: "ap_one".into(),
        name: "tick".into(),
        cron: "* * * * *".into(),
        kind: AppScheduleKind::Run,
        target: "stamp".into(),
        topic: None,
        episode: None,
        last_run_at: None,
        created_at: 1,
    };
    storage.replace_app_schedules("ap_one", std::slice::from_ref(&schedule)).await.unwrap();
    storage
        .set_app_schedule_state("ap_one", "tick", Some("e1"), 5)
        .await
        .unwrap();
    storage.replace_app_schedules("ap_one", std::slice::from_ref(&schedule)).await.unwrap();
    let kept = storage.list_app_schedules("ap_one").await.unwrap();
    assert_eq!(kept[0].episode.as_deref(), Some("e1"));
    assert_eq!(kept[0].last_run_at, Some(5));

    let run = |id: &str| AppScheduleRun {
        id: id.into(),
        app_id: "ap_one".into(),
        schedule: "tick".into(),
        driver_agent_id: None,
        started_at: 1,
        finished_at: None,
        state: AppRunState::Running,
        reason: None,
    };
    assert!(storage.start_app_run(&run("r1")).await.unwrap());
    assert!(!storage.start_app_run(&run("r2")).await.unwrap());
    assert_eq!(storage.interrupt_app_runs(9).await.unwrap(), 1);
    assert!(storage.start_app_run(&run("r3")).await.unwrap());
    storage.finish_app_run("r3", AppRunState::Ok, None, 10).await.unwrap();
    let runs = storage.list_app_runs("ap_one", "tick", 10).await.unwrap();
    assert_eq!(runs.len(), 2);
    assert!(runs.iter().any(|r| r.reason.as_deref() == Some("interrupted")));
}

#[tokio::test]
async fn the_agents_a_person_chatted_with_come_most_recent_first() {
    let storage = storage();
    {
        let conn = storage.conn.lock().unwrap();
        for (uid, agent, channel, at) in [
            ("a", "old", "http__ada__vizier-webui", 1),
            ("b", "new", "app__ada__ap_one", 3),
            ("c", "other", "http__adam__vizier-webui", 9),
            ("d", "mid", "http__ada__x", 2),
            ("e", "platform", "discord__1", 10),
        ] {
            conn.execute(
                "INSERT INTO session_history (uid, agent_id, channel, timestamp, content_type, data) \
                 VALUES (?1, ?2, ?3, ?4, 'Request', '{}')",
                params![uid, agent, channel, at],
            )
            .unwrap();
        }
    }
    assert_eq!(
        storage.agents_by_last_chat("ada").await.unwrap(),
        vec!["new", "mid", "old"]
    );
}

#[tokio::test]
async fn switching_the_driver_moves_notification_links_with_the_conversations() {
    let storage = storage();
    storage
        .conn
        .lock()
        .unwrap()
        .execute_batch(
            "CREATE TABLE agent_config (agent_id TEXT PRIMARY KEY, name TEXT); \
             INSERT INTO agent_config (agent_id) VALUES ('archivist'); \
             INSERT INTO agent_config (agent_id) VALUES ('scout');",
        )
        .unwrap();
    storage.create_app(&app("ap_one", "u1")).await.unwrap();
    let scouts = NotificationDraft {
        agent_id: "scout".into(),
        ..linked("scout's", "/apps/ap_one/s1")
    };
    storage
        .insert_notifications(&[
            linked("reply", "/apps/ap_one/t1"),
            linked("the app itself", "/apps/ap_one"),
            scouts,
        ])
        .await
        .unwrap();
    let links = || async {
        let mut links: Vec<String> = storage
            .list_notifications(
                "u1",
                &["archivist".into(), "scout".into()],
                NotificationFilter::All,
                None,
                10,
            )
            .await
            .unwrap()
            .into_iter()
            .map(|row| row.href)
            .collect();
        links.sort();
        links
    };

    assert!(storage.switch_app_driver("ap_one", Some("scout"), "fresh00001").await.unwrap());
    let app_now = storage.get_app("ap_one").await.unwrap().unwrap();
    assert_eq!(
        (app_now.driver_agent_id.as_deref(), app_now.last_topic.as_str()),
        (Some("scout"), "fresh00001")
    );
    assert_eq!(
        links().await,
        ["/apps/ap_one", "/apps/ap_one/s1", "/archivist/chat/t1?channel=app__ap_one"]
    );

    // Back again: the first driver's links lead beside the app once more.
    assert!(storage.switch_app_driver("ap_one", Some("archivist"), "fresh00002").await.unwrap());
    assert_eq!(
        links().await,
        ["/apps/ap_one", "/apps/ap_one/t1", "/scout/chat/s1?channel=app__ap_one"]
    );
    assert!(!storage.switch_app_driver("ap_none", None, "t").await.unwrap());
}

fn staged(app_id: &str, base: u32) -> StagedRecord {
    StagedRecord {
        app_id: app_id.into(),
        base_version: base,
        page_sha256: Some("def".into()),
        manifest: json!({"manifest_version": 1}).to_string(),
        details: "{}".into(),
        updated_at: 20,
    }
}

#[tokio::test]
async fn a_staged_change_is_kept_until_a_version_is_added() {
    let storage = storage();
    storage.create_app(&app("ap_one", "u1")).await.unwrap();
    assert!(storage.get_staged("ap_one").await.unwrap().is_none());

    storage.put_staged(&staged("ap_one", 0)).await.unwrap();
    storage.put_staged(&StagedRecord { updated_at: 30, ..staged("ap_one", 0) }).await.unwrap();
    assert_eq!(storage.get_staged("ap_one").await.unwrap().unwrap().updated_at, 30);

    // A stale save adds nothing, so the staged change stays.
    storage.add_app_version("ap_one", 0, &version(None), &AppDetails::default(), true).await.unwrap();
    storage.put_staged(&staged("ap_one", 0)).await.unwrap();
    let stale = storage
        .add_app_version("ap_one", 0, &version(Some(0)), &AppDetails::default(), true)
        .await
        .unwrap();
    assert!(matches!(stale, AppVersionOutcome::Stale { .. }));
    assert!(storage.get_staged("ap_one").await.unwrap().is_some());

    // A version that is not the staged change leaves it, so its save is refused as stale.
    let other = storage
        .add_app_version("ap_one", 1, &version(Some(1)), &AppDetails::default(), false)
        .await
        .unwrap();
    assert_eq!(other, AppVersionOutcome::Added(2));
    assert!(storage.get_staged("ap_one").await.unwrap().is_some());

    let saved = NewAppVersion { from_staged: true, ..version(Some(2)) };
    let added = storage
        .add_app_version("ap_one", 2, &saved, &AppDetails::default(), true)
        .await
        .unwrap();
    assert_eq!(added, AppVersionOutcome::Added(3));
    assert!(storage.get_staged("ap_one").await.unwrap().is_none());

    storage.put_staged(&staged("ap_one", 3)).await.unwrap();
    assert!(storage.clear_staged("ap_one").await.unwrap());
    assert!(!storage.clear_staged("ap_one").await.unwrap());

    storage.put_staged(&staged("ap_one", 3)).await.unwrap();
    assert!(storage.delete_app("ap_one").await.unwrap());
    assert!(storage.get_staged("ap_one").await.unwrap().is_none());
}
