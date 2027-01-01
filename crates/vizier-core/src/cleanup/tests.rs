use chrono::Duration;

use super::schedule::{self, Schedule};
use super::*;
use crate::config::VizierConfig;
use crate::schema::{
    AgentConfig, SessionHistoryContent, VizierChannelId, VizierRequest, VizierRequestContent, VizierSession,
};
use crate::storage::agent::AgentStorage;
use crate::storage::history::HistoryStorage;
use crate::storage::learning::LearningStorage;
use crate::storage::reaction::ReactionStorage;
use crate::storage::sql::params;
use crate::storage::task_run::TaskRunStorage;
use crate::storage::turn::TurnStorage;

const DAY_MS: i64 = 24 * 3600 * 1000;

async fn setup() -> (VizierDependencies, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let config = VizierConfig { workspace: dir.path().to_string_lossy().to_string(), ..Default::default() };
    (VizierDependencies::new(config).await.unwrap(), dir)
}

fn agent_config(learns: bool) -> AgentConfig {
    AgentConfig {
        name: "Agent".into(),
        owner_id: None,
        shared_to: vec![],
        system_prompt: None,
        description: None,
        provider: crate::config::provider::ProviderId::DUMMYPLUG,
        model: "dummyplug".into(),
        thinking_depth: 1,
        checkpoint_threshold: 0.8,
        tools: Default::default(),
        silent_read_initiative_chance: 0.0,
        max_tokens: None,
        context_window: None,
        include_documents: None,
        prompt_timeout: Default::default(),
        documents: vec![],
        heartbeat_interval: Default::default(),
        core: None,
        reflection_enabled: Some(learns),
        dream_enabled: false,
        dream_schedule: None,
        effort: None,
        activities: Default::default(),
        avatar_url: None,
        profile: None,
        embedding: None,
        indexer: None,
        chunking: Default::default(),
        limits: Default::default(),
        auto_context: Default::default(),
        completion_retry: Default::default(),
    }
}

async fn agent(deps: &VizierDependencies, learns: bool) {
    deps.storage.create_agent("a", &agent_config(learns)).await.unwrap();
}

fn web(topic: &str) -> VizierSession {
    VizierSession("a".into(), VizierChannelId::HTTP("ana".into(), "vizier-webui".into()), Some(topic.into()))
}

fn telegram() -> VizierSession {
    VizierSession("a".into(), VizierChannelId::TelegramChannel(7), None)
}

/// A message `days_ago` old in `session`.
async fn say(deps: &VizierDependencies, session: &VizierSession, days_ago: i64) -> String {
    let uid = deps
        .storage
        .save_session_history(
            session.clone(),
            SessionHistoryContent::Request(VizierRequest {
                content: VizierRequestContent::Chat("hello".into()),
                ..Default::default()
            }),
        )
        .await
        .unwrap();
    let at = crate::time::now().timestamp_millis() - days_ago * DAY_MS;
    deps.sql
        .lock()
        .unwrap()
        .execute("UPDATE session_history SET timestamp = ?1 WHERE uid = ?2", params![at, uid])
        .unwrap();
    uid
}

async fn messages(deps: &VizierDependencies, session: &VizierSession) -> usize {
    deps.storage.count_history_before(session, i64::MAX, None).await.unwrap()
}

async fn file(deps: &VizierDependencies, session: &VizierSession, name: &str) -> String {
    let record = deps.file_manager.upload(name, b"bytes".to_vec()).await.unwrap();
    deps.storage
        .save_session_file(session, name, "text/plain", record.size, &record.id)
        .await
        .unwrap();
    record.id
}

/// Backdate a conversation file, as if it had arrived `days_ago`.
fn age_file(deps: &VizierDependencies, session: &VizierSession, name: &str, days_ago: i64) {
    let id = format!("{}/{}", session.to_slug(), name);
    let conn = deps.sql.lock().unwrap();
    let data: String = conn
        .query_row("SELECT data FROM session_file WHERE id = ?1", params![id], |row| row.get(0))
        .unwrap();
    let mut record: crate::schema::SessionFileRecord = serde_json::from_str(&data).unwrap();
    record.added_at -= Duration::days(days_ago);
    conn.execute(
        "UPDATE session_file SET data = ?1 WHERE id = ?2",
        params![serde_json::to_string(&record).unwrap(), id],
    )
    .unwrap();
}

async fn run_now(deps: &VizierDependencies, settings: CleanupSettings) -> CleanupRun {
    run_at(deps, settings, CleanupTrigger::Automatic, None, crate::time::now(), RUN_BUDGET).await.0
}

fn conversations(days: u16) -> CleanupSettings {
    CleanupSettings { conversations: Some(days), files: None }
}

fn files(days: u16) -> CleanupSettings {
    CleanupSettings { conversations: None, files: Some(days) }
}

fn skipped(run: &CleanupRun, reason: SkipReason) -> usize {
    run.skipped.iter().filter(|s| s.reason == reason).map(|s| s.count).sum()
}

fn at(days: i64) -> Timestamp {
    use chrono::TimeZone;
    chrono::Local.timestamp_opt(1_800_000_000, 0).single().unwrap() + Duration::days(days)
}

// --- the schedule ----------------------------------------------------------------------------

#[test]
fn turning_a_cleanup_on_runs_it_one_period_later() {
    let s = schedule::reconciled(Schedule::default(), conversations(30), at(0));
    assert_eq!(s.next_runs().conversations, Some(at(30)));
    assert!(schedule::due(&s, at(29)).is_empty());
    assert_eq!(schedule::due(&s, at(30)), vec![CleanupKind::Conversations]);
    assert_eq!(s.next_runs().files, None);
}

#[test]
fn the_same_settings_keep_the_countdown() {
    let s = schedule::reconciled(Schedule::default(), conversations(30), at(0));
    assert_eq!(schedule::reconciled(s.clone(), conversations(30), at(12)), s);
}

#[test]
fn a_changed_period_counts_from_the_change() {
    let s = schedule::reconciled(Schedule::default(), conversations(30), at(0));
    let s = schedule::reconciled(s, conversations(7), at(10));
    assert_eq!(s.next_runs().conversations, Some(at(17)));
}

#[test]
fn turning_a_cleanup_off_drops_its_countdown() {
    let both = CleanupSettings { conversations: Some(30), files: Some(5) };
    let s = schedule::reconciled(Schedule::default(), both, at(0));
    let s = schedule::reconciled(s, files(5), at(1));
    assert!(s.conversations.is_none());
    assert_eq!(s.next_runs().files, Some(at(5)));
}

#[test]
fn missed_periods_make_one_run() {
    let s = schedule::reconciled(Schedule::default(), conversations(30), at(0));
    assert_eq!(schedule::due(&s, at(100)), vec![CleanupKind::Conversations]);
}

#[tokio::test]
async fn the_countdown_survives_a_restart_and_moves_after_a_run() {
    let (deps, _dir) = setup().await;
    let first = schedule::reconcile(&deps.storage, conversations(30), at(0)).await.unwrap();
    // A restart with the same config file.
    let again = schedule::reconcile(&deps.storage, conversations(30), at(3)).await.unwrap();
    assert_eq!(again, first);
    // A changed value at start.
    let changed = schedule::reconcile(&deps.storage, conversations(10), at(4)).await.unwrap();
    assert_eq!(changed.next_runs().conversations, Some(at(14)));
    schedule::advance(&deps.storage, CleanupKind::Conversations, at(20)).await.unwrap();
    let moved = schedule::load_schedule(&deps.storage).await.unwrap();
    assert_eq!(moved.next_runs().conversations, Some(at(30)));
}

// --- conversations ---------------------------------------------------------------------------

#[tokio::test]
async fn cleanup_off_deletes_nothing() {
    let (deps, _dir) = setup().await;
    agent(&deps, false).await;
    say(&deps, &web("old"), 4000).await;
    let run = run_now(&deps, CleanupSettings::default()).await;
    assert_eq!(run.conversations_deleted, 0);
    assert_eq!(messages(&deps, &web("old")).await, 1);
    assert!(matches!(
        serve(&deps, CleanupCommand { trigger: CleanupTrigger::Cli, started_by: None, settings: None }).await,
        CleanupReply::NothingToClean
    ));
}

#[tokio::test]
async fn a_quiet_chat_goes_with_its_files_and_a_recent_one_stays() {
    let (deps, _dir) = setup().await;
    agent(&deps, false).await;
    say(&deps, &web("old"), 31).await;
    let upload = file(&deps, &web("old"), "notes.txt").await;
    say(&deps, &web("recent"), 10).await;

    let run = run_now(&deps, conversations(30)).await;

    assert_eq!(run.conversations_deleted, 1);
    assert_eq!(run.files_removed, 1);
    assert!(run.complete);
    assert_eq!(messages(&deps, &web("old")).await, 0);
    assert_eq!(messages(&deps, &web("recent")).await, 1);
    assert!(!deps.file_manager.exists(&upload).await);
    assert_eq!(last_run(&deps).await, None, "a run is recorded by whoever started it");
}

#[tokio::test]
async fn a_chat_with_a_turn_going_is_skipped() {
    let (deps, _dir) = setup().await;
    agent(&deps, false).await;
    say(&deps, &web("busy"), 40).await;
    deps.storage.accept_turn(&web("busy"), &VizierRequest::default()).await.unwrap();

    let run = run_now(&deps, conversations(30)).await;

    assert_eq!(run.conversations_deleted, 0);
    assert_eq!(skipped(&run, SkipReason::TurnActive), 1);
    assert_eq!(messages(&deps, &web("busy")).await, 1);
}

#[tokio::test]
async fn a_chat_the_agent_has_yet_to_learn_from_is_kept_until_it_has() {
    let (deps, _dir) = setup().await;
    agent(&deps, true).await;
    say(&deps, &web("unread"), 40).await;
    deps.storage.learning_make_due(&web("unread"), crate::time::now()).await.unwrap();

    let run = run_now(&deps, conversations(30)).await;

    assert_eq!(skipped(&run, SkipReason::LearningPending), 1);
    assert_eq!(messages(&deps, &web("unread")).await, 1);
}

#[tokio::test]
async fn without_learning_the_same_chat_goes() {
    let (deps, _dir) = setup().await;
    agent(&deps, false).await;
    say(&deps, &web("unread"), 40).await;
    deps.storage.learning_make_due(&web("unread"), crate::time::now()).await.unwrap();

    let run = run_now(&deps, conversations(30)).await;

    assert_eq!(run.conversations_deleted, 1);
}

#[tokio::test]
async fn an_old_task_run_goes_with_its_conversation() {
    let (deps, _dir) = setup().await;
    agent(&deps, false).await;
    let ran_at = crate::time::now() - Duration::days(40);
    let session = VizierSession("a".into(), VizierChannelId::Task("daily".into(), ran_at), None);
    deps.storage
        .open_task_run("a".into(), "daily".into(), ran_at, session.to_slug())
        .await
        .unwrap();
    say(&deps, &session, 40).await;

    let run = run_now(&deps, conversations(30)).await;

    assert_eq!(run.conversations_deleted, 1);
    let left: i64 = deps
        .sql
        .lock()
        .unwrap()
        .query_row("SELECT COUNT(*) FROM task_run WHERE agent_id = 'a'", params![], |row| row.get(0))
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn memory_and_artifacts_are_never_touched() {
    let (deps, _dir) = setup().await;
    agent(&deps, false).await;
    say(&deps, &web("old"), 400).await;
    let counts = |deps: &VizierDependencies| {
        let conn = deps.sql.lock().unwrap();
        ["memory_node", "artifact", "usage_event", "learning_entry"]
            .map(|table| {
                conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), params![], |row| row.get::<_, i64>(0))
                    .unwrap_or(-1)
            })
    };
    let before = counts(&deps);
    run_now(&deps, CleanupSettings { conversations: Some(1), files: Some(1) }).await;
    assert_eq!(counts(&deps), before);
}

// --- channels that keep going ----------------------------------------------------------------

#[tokio::test]
async fn a_channel_loses_its_old_messages_and_keeps_going() {
    let (deps, _dir) = setup().await;
    agent(&deps, false).await;
    say(&deps, &telegram(), 50).await;
    say(&deps, &telegram(), 40).await;
    say(&deps, &telegram(), 2).await;
    let old = file(&deps, &telegram(), "old.png").await;
    age_file(&deps, &telegram(), "old.png", 45);
    let new = file(&deps, &telegram(), "new.png").await;

    let run = run_now(&deps, conversations(30)).await;

    assert_eq!(run.conversations_deleted, 0);
    assert_eq!(run.messages_trimmed, 2);
    assert_eq!(messages(&deps, &telegram()).await, 1);
    assert!(!deps.file_manager.exists(&old).await);
    assert!(deps.file_manager.exists(&new).await);
}

#[tokio::test]
async fn a_channel_keeps_what_the_agent_has_yet_to_learn_from() {
    let (deps, _dir) = setup().await;
    agent(&deps, true).await;
    say(&deps, &telegram(), 50).await;
    say(&deps, &telegram(), 40).await;
    // Nothing learned yet.
    deps.storage.learning_make_due(&telegram(), crate::time::now()).await.unwrap();

    let run = run_now(&deps, conversations(30)).await;

    assert_eq!(run.messages_trimmed, 0);
    assert_eq!(messages(&deps, &telegram()).await, 2);
}

// --- previews and runs on request ------------------------------------------------------------

#[tokio::test]
async fn a_preview_counts_what_the_run_then_removes_and_removes_nothing() {
    let (deps, _dir) = setup().await;
    agent(&deps, false).await;
    say(&deps, &web("one"), 40).await;
    file(&deps, &web("one"), "a.txt").await;
    say(&deps, &web("two"), 35).await;
    say(&deps, &web("kept"), 1).await;
    say(&deps, &telegram(), 50).await;
    say(&deps, &telegram(), 1).await;
    let settings = CleanupSettings { conversations: Some(30), files: Some(30) };

    let preview = preview_at(&deps, settings, crate::time::now()).await;
    assert_eq!(preview_at(&deps, settings, crate::time::now()).await, preview, "a preview removes nothing");
    let run = run_now(&deps, settings).await;

    assert_eq!(preview.conversations_to_delete, 2);
    assert_eq!(run.conversations_deleted, preview.conversations_to_delete);
    assert_eq!(run.messages_trimmed, preview.messages_to_trim);
    assert_eq!(run.files_removed, preview.files_to_remove);
    assert_eq!(run.bytes_freed, preview.bytes_to_free);
}

#[tokio::test]
async fn a_run_now_uses_the_given_periods_and_leaves_the_countdown() {
    let (deps, _dir) = setup().await;
    agent(&deps, false).await;
    say(&deps, &web("old"), 40).await;
    let reply = serve(
        &deps,
        CleanupCommand { trigger: CleanupTrigger::Webui, started_by: Some("ana".into()), settings: Some(conversations(30)) },
    )
    .await;
    let CleanupReply::Done(run) = reply else { panic!("{reply:?}") };
    assert_eq!(run.conversations_deleted, 1);
    assert_eq!(run.started_by.as_deref(), Some("ana"));
    assert_eq!(last_run(&deps).await.map(|r| r.trigger), Some(CleanupTrigger::Webui));
    assert_eq!(schedule::load_schedule(&deps.storage).await.unwrap(), Schedule::default());
}

#[tokio::test]
async fn a_second_run_is_told_one_is_going() {
    let (deps, _dir) = setup().await;
    let _held = deps.cleanup_lock.try_take().unwrap();
    let reply = serve(
        &deps,
        CleanupCommand { trigger: CleanupTrigger::Cli, started_by: None, settings: Some(conversations(30)) },
    )
    .await;
    assert!(matches!(reply, CleanupReply::InProgress));
}

// --- files -----------------------------------------------------------------------------------

#[tokio::test]
async fn a_quiet_chat_keeps_its_messages_and_loses_its_files() {
    let (deps, _dir) = setup().await;
    agent(&deps, false).await;
    say(&deps, &web("old"), 3).await;
    let mine = file(&deps, &web("old"), "mine.txt").await;
    let shared = file(&deps, &web("old"), "shared.txt").await;
    // The same upload kept by a recent chat.
    say(&deps, &web("recent"), 0).await;
    deps.storage
        .save_session_file(&web("recent"), "shared.txt", "text/plain", 5, &shared)
        .await
        .unwrap();

    let run = run_now(&deps, files(1)).await;

    assert_eq!(run.conversations_files_cleared, 1);
    assert_eq!(run.conversations_deleted, 0);
    assert_eq!(messages(&deps, &web("old")).await, 1);
    assert!(deps.storage.list_session_files(&web("old")).await.unwrap().is_empty());
    assert!(!deps.file_manager.exists(&mine).await);
    assert!(deps.file_manager.exists(&shared).await);
}

/// Set an upload's objects' modification time to `days_ago`.
fn age_upload(dir: &std::path::Path, file_id: &str, days_ago: u64) {
    fn find(dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n == name) && path.parent().is_some_and(|p| p.ends_with("uploads")) {
                    return Some(path);
                }
                if let Some(found) = find(&path, name) {
                    return Some(found);
                }
            }
        }
        None
    }
    let folder = find(dir, file_id).unwrap();
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(days_ago * 24 * 3600);
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        std::fs::File::options().write(true).open(entry.path()).unwrap().set_modified(then).unwrap();
    }
}

#[tokio::test]
async fn an_upload_nothing_uses_goes_after_a_day() {
    let (deps, dir) = setup().await;
    let old = deps.file_manager.upload("left.txt", b"x".to_vec()).await.unwrap().id;
    age_upload(dir.path(), &old, 2);
    let fresh = deps.file_manager.upload("new.txt", b"x".to_vec()).await.unwrap().id;
    let kept = file(&deps, &web("t"), "kept.txt").await;
    age_upload(dir.path(), &kept, 2);

    let run = run_now(&deps, files(30)).await;

    assert_eq!(run.files_removed, 1);
    assert!(!deps.file_manager.exists(&old).await);
    assert!(deps.file_manager.exists(&fresh).await);
    assert!(deps.file_manager.exists(&kept).await);
}

#[tokio::test]
async fn speech_left_behind_goes_after_a_day_with_every_cleanup_off() {
    use crate::storage::blob::BlobKey;
    let (deps, _dir) = setup().await;
    let speech = BlobKey::new("speech/left").unwrap();
    deps.blobs.put(&speech, vec![0; 4].into()).await.unwrap();
    let upload = deps.file_manager.upload("voice.wav", b"x".to_vec()).await.unwrap().id;

    super::purge_speech(&deps, crate::time::now()).await;
    assert!(deps.blobs.get(&speech).await.unwrap().is_some(), "a call may still be reading it");

    super::purge_speech(&deps, crate::time::now() + Duration::hours(25)).await;
    assert!(deps.blobs.get(&speech).await.unwrap().is_none());
    assert!(deps.file_manager.exists(&upload).await);
}

#[tokio::test]
async fn an_upload_a_message_points_at_is_kept() {
    let (deps, dir) = setup().await;
    let upload = deps.file_manager.upload("voice.wav", b"x".to_vec()).await.unwrap();
    age_upload(dir.path(), &upload.id, 2);
    let uid = say(&deps, &web("t"), 0).await;
    deps.storage
        .save_reply_audio(
            &uid,
            &crate::schema::VizierAttachment {
                filename: "voice.wav".into(),
                content: crate::schema::VizierAttachmentContent::Local(upload.url.clone()),
            },
        )
        .await
        .unwrap();

    run_now(&deps, files(30)).await;

    assert!(deps.file_manager.exists(&upload.id).await);
}

#[tokio::test]
async fn a_profile_photo_is_kept() {
    use crate::storage::user::{ProfilePatch, UserStorage};
    let (deps, dir) = setup().await;
    let photo = deps.file_manager.upload("me.png", b"x".to_vec()).await.unwrap();
    age_upload(dir.path(), &photo.id, 2);
    let role = deps.storage.create_role("r", vec![], false).await.unwrap();
    let user = deps.storage.create_user("rin", "", &role.role_id).await.unwrap();
    let patch = ProfilePatch { photo: Some(Some(photo.id.clone())), ..Default::default() };
    deps.storage.change_user_profile(&user.user_id, patch).await.unwrap();

    run_now(&deps, files(30)).await;
    assert!(deps.file_manager.exists(&photo.id).await);

    deps.storage.delete_user(&user.user_id).await.unwrap();
    run_now(&deps, files(30)).await;
    assert!(!deps.file_manager.exists(&photo.id).await, "nobody has it any more");
}

#[test]
fn a_stored_attachment_names_its_upload() {
    use crate::storage::sqlite::cleanup::upload_id;
    let local = |url: &str| crate::schema::VizierAttachment {
        filename: "f".into(),
        content: crate::schema::VizierAttachmentContent::Local(url.into()),
    };
    assert_eq!(upload_id(&local("/api/v1/files/abc")).as_deref(), Some("abc"));
    assert_eq!(upload_id(&local("/elsewhere/abc")), None);
}

/// Every column that can keep an upload's id. A new one has to be added to
/// `is_upload_referenced`, or cleanup would remove uploads it still needs.
#[tokio::test]
async fn every_place_that_keeps_an_upload_is_checked() {
    let (deps, _dir) = setup().await;
    let conn = deps.sql.lock().unwrap();
    let mut stmt = conn
        .prepare("SELECT m.name, p.name FROM sqlite_master m JOIN pragma_table_info(m.name) p WHERE m.type = 'table'")
        .unwrap();
    let columns: Vec<(String, String)> = stmt
        .query_map(params![], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<std::result::Result<_, _>>()
        .unwrap();
    let keeps_uploads: Vec<String> = columns
        .iter()
        .filter(|(_, column)| column.contains("file_id") || column.contains("attachment") || column.contains("avatar") || column == "upload")
        .map(|(table, column)| format!("{table}.{column}"))
        .collect();
    // Checked by `is_upload_referenced`, or shown to hold no upload id.
    let known = [
        "reply_audio.attachment",
        "agent_config.avatar_url",
        // Who may read an upload. They go with it and are no use of it.
        "upload_owner.file_id",
        "upload_link.file_id",
        // A count, not an id.
        "memory_node.attachment_count",
        // Artifacts copy the bytes when they are made.
        "artifact.file_id",
        "artifact_revision.file_id",
    ];
    assert!(keeps_uploads.iter().any(|c| c == "reply_audio.attachment"), "{keeps_uploads:?}");
    for column in &keeps_uploads {
        assert!(known.contains(&column.as_str()), "{column} may keep an upload's id: add it to is_upload_referenced");
    }
}

// --- `vizier cleanup` ------------------------------------------------------------------------

#[tokio::test]
async fn the_command_socket_previews_and_runs_with_the_configured_periods() {
    use crate::schema::CommandResponse;
    use crate::schema::cleanup::CleanupAnswer;
    let dir = tempfile::tempdir().unwrap();
    let config = VizierConfig {
        workspace: dir.path().to_string_lossy().to_string(),
        cleanup: serde_yaml::from_str("{conversations: {after_days: 30}}").unwrap(),
        ..Default::default()
    };
    let deps = VizierDependencies::new(config).await.unwrap();
    agent(&deps, false).await;
    say(&deps, &web("old"), 40).await;

    let answer = |response: CommandResponse| match response {
        CommandResponse::Ok(json) => serde_json::from_str::<CleanupAnswer>(&json).unwrap(),
        CommandResponse::Error(e) => panic!("{e}"),
    };
    let CleanupAnswer::Preview(preview) = answer(answer_command(&deps, true).await) else { panic!() };
    assert_eq!(preview.conversations_to_delete, 1);
    assert_eq!(messages(&deps, &web("old")).await, 1);

    // No scheduler yet: nobody to run it.
    assert!(matches!(answer_command(&deps, false).await, CommandResponse::Error(_)));

    // The scheduler's side of the bus.
    let mut requests = deps.transport.serve_cleanup_commands().await.unwrap();
    let scheduler = deps.clone();
    tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let reply = serve(&scheduler, request.command.clone()).await;
            request.answer(&reply).await;
        }
    });
    let CleanupAnswer::Run(run) = answer(answer_command(&deps, false).await) else { panic!() };
    assert_eq!(run.trigger, CleanupTrigger::Cli);
    assert_eq!(run.conversations_deleted, preview.conversations_to_delete);
    assert_eq!(messages(&deps, &web("old")).await, 0);
}

// --- Settings ---------------------------------------------------------------------------------

fn person(permissions: &[&str]) -> crate::auth::Principal {
    crate::auth::Principal {
        user_id: "ana".into(),
        username: "ana".into(),
        role: crate::storage::user::Role {
            role_id: "r".into(),
            name: "role".into(),
            permissions: vec![],
            is_system: false,
            created_at: crate::time::now(),
            models: None,
        },
        permissions: permissions.iter().map(|p| p.to_string()).collect(),
        method: crate::auth::AuthMethod::Jwt,
    }
}

#[tokio::test]
async fn the_desktop_saves_its_periods_and_starts_the_countdown() {
    use crate::service::{ServiceError, Services, cleanup as service};
    let (mut deps, _dir) = setup().await;
    deps.cleanup_source = CleanupSource::Stored;
    let s = Services::new(deps.clone());
    let owner = person(&[crate::access::perm::SETTINGS_CLEANUP]);

    let status = service::put(&s, &owner, files(1)).await.unwrap();
    assert_eq!(status.settings, files(1));
    let next = status.next_runs.files.unwrap();
    assert!(next > crate::time::now() + Duration::hours(23));
    assert_eq!(effective_settings(&deps).await.unwrap(), files(1));

    let status = service::put(&s, &owner, files(7)).await.unwrap();
    assert!(status.next_runs.files.unwrap() > next, "a new period counts from now");

    assert!(matches!(service::put(&s, &owner, files(0)).await, Err(ServiceError::Invalid { .. })));
    assert!(matches!(service::put(&s, &owner, files(3651)).await, Err(ServiceError::Invalid { .. })));
    assert!(matches!(
        service::get(&s, &person(&[])).await,
        Err(ServiceError::MissingPermission { .. })
    ));
}

#[tokio::test]
async fn a_server_refuses_saving_what_its_config_file_sets() {
    use crate::service::{ServiceError, Services, cleanup as service};
    let (deps, _dir) = setup().await;
    let s = Services::new(deps.clone());
    let owner = person(&[crate::access::perm::SETTINGS_CLEANUP]);
    match service::put(&s, &owner, files(1)).await {
        Err(ServiceError::Conflict { code, .. }) => assert_eq!(code.as_deref(), Some("managed_by_config")),
        other => panic!("{other:?}"),
    }
    let status = service::get(&s, &owner).await.unwrap();
    assert_eq!(status.source, CleanupSource::ConfigFile);
    assert!(status.settings.is_off());
}
