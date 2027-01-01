//! Stale-owner tests: once B claims a scope, every
//! fenced write of A is refused whole, and the same write by B succeeds. Each test runs on SQLite
//! and, through `postgres_tests!`, on two pools sharing one PostgreSQL schema.

use std::sync::Arc;

use super::SqlStorage;
use crate::schema::{
    ClientCallOutcome, SessionHistoryContent, TaskRunState, VizierChannelId, VizierRequest,
    VizierRequestContent, VizierSession,
};
use crate::storage::client_call::ClientCallStorage;
use crate::storage::detached_script::{CancelOutcome, DetachedScriptStorage};
use crate::storage::fence::{FenceStorage, Scope, is_ownership_lost};
use crate::storage::history::HistoryStorage;
use crate::storage::question::SensitiveAskStorage;
use crate::storage::sql::{SqlStore, params};
use crate::storage::session_file::SessionFileStorage;
use crate::storage::subagent::{PreparedFile, PreparedFiles, Settled, StopOutcome, SubagentStorage};
use crate::storage::task_run::TaskRunStorage;
use crate::storage::turn::{TurnState, TurnStorage};
use crate::storage::ui_page::{
    AddVersionOutcome, NewUiPageVersion, UiPageRecord, UiPageStorage, VersionOrigin,
};
use crate::tests_support::{node_storage, test_store_pair};

fn sqlite() -> SqlStore {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    SqlStorage::init_schema(&conn).unwrap();
    SqlStore::sqlite(conn)
}

struct Nodes {
    a: SqlStorage,
    b: SqlStorage,
    _dirs: (tempfile::TempDir, tempfile::TempDir),
}

/// Two nodes of one database. `claim_a` has A claim `scope` first.
fn nodes() -> Nodes {
    let (sa, sb) = test_store_pair(sqlite);
    let ((a, da), (b, db)) = (node_storage(sa), node_storage(sb));
    Nodes {
        a,
        b,
        _dirs: (da, db),
    }
}

impl Nodes {
    async fn a_then_b(&self, scope: &Scope) {
        self.a.claim(scope, "a", None).await.unwrap();
    }

    /// B takes over: from here A is a former owner.
    async fn b_takes_over(&self, scope: &Scope) {
        self.b.claim(scope, "b", None).await.unwrap();
    }

    fn assert_refused<T: std::fmt::Debug>(&self, scope: &Scope, result: anyhow::Result<T>) {
        let err = result.expect_err("a former owner's write must be refused");
        assert!(is_ownership_lost(&err), "{err:#}");
        assert!(*self.a.ownership_lost(scope).borrow());
    }
}

fn session(agent: &str) -> VizierSession {
    VizierSession(
        agent.into(),
        VizierChannelId::HTTP("u".into(), "webui".into()),
        Some("t".into()),
    )
}

fn request(text: &str) -> SessionHistoryContent {
    SessionHistoryContent::Request(VizierRequest {
        content: VizierRequestContent::Chat(text.into()),
        ..Default::default()
    })
}

fn scalar(storage: &SqlStorage, sql: &str, key: &str) -> Option<String> {
    storage
        .conn
        .lock()
        .unwrap()
        .query_all(sql, params![key])
        .unwrap()
        .first()
        .map(|row| row.get::<_, Option<String>>(0).unwrap().unwrap_or_default())
}

#[tokio::test]
async fn stale_history_save_refused() {
    let n = nodes();
    let scope = Scope::Agent("x".into());
    n.a_then_b(&scope).await;
    n.a.save_session_history(session("x"), request("before"))
        .await
        .unwrap();
    n.b_takes_over(&scope).await;

    n.assert_refused(
        &scope,
        n.a.save_session_history(session("x"), request("late")).await,
    );
    n.assert_refused(&scope, n.a.save_checkpoint(session("x"), None).await);
    let rows = n
        .b
        .list_session_history(session("x"), None, None, None)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1, "the refused writes left nothing");

    n.b.save_session_history(session("x"), request("b's"))
        .await
        .unwrap();
    n.b.save_checkpoint(session("x"), None).await.unwrap();
    assert_eq!(
        n.b.list_session_history(session("x"), None, None, None)
            .await
            .unwrap()
            .len(),
        3
    );
}

#[tokio::test]
async fn stale_turn_transition_refused() {
    let n = nodes();
    let scope = Scope::Agent("x".into());
    n.a_then_b(&scope).await;
    let id = n
        .a
        .accept_turn(&session("x"), &VizierRequest::default())
        .await
        .unwrap();
    n.b_takes_over(&scope).await;

    n.assert_refused(&scope, n.a.start_turn(id).await);
    n.assert_refused(&scope, n.a.set_turn_request_uid(id, "uid").await);
    n.assert_refused(&scope, n.a.note_resume(id, 1).await);
    n.assert_refused(&scope, n.a.finish_turn(id, None).await);
    n.assert_refused(&scope, n.a.cancel_session_turns(&session("x")).await);
    n.assert_refused(&scope, n.a.release_turn_claim(id).await);
    let rows = n.b.pending_turns("x").await.unwrap();
    assert_eq!(rows.len(), 1, "the row survived");
    assert_eq!(rows[0].state, TurnState::Queued);
    assert_eq!(rows[0].request_uid, None);

    n.b.start_turn(id).await.unwrap();
    // Spec 064: the owner takes the row, hands it to its next instance (released), and the
    // next instance takes it again; a second receipt is still a duplicate.
    assert!(n.b.claim_turn_on_receipt(id).await.unwrap());
    assert!(!n.b.claim_turn_on_receipt(id).await.unwrap(), "a duplicate delivery");
    n.b.release_turn_claim(id).await.unwrap();
    assert!(n.b.claim_turn_on_receipt(id).await.unwrap(), "the handed-on turn is taken");
    n.b.set_turn_request_uid(id, "uid").await.unwrap();
    assert_eq!(n.b.note_resume(id, 1).await.unwrap(), 1);
    n.b.finish_turn(id, None).await.unwrap();
    assert!(n.b.pending_turns("x").await.unwrap().is_empty());
}

#[tokio::test]
async fn stale_client_call_write_refused() {
    let n = nodes();
    let scope = Scope::Agent("x".into());
    n.a_then_b(&scope).await;
    n.a.open_client_call("c1", &session("x")).await.unwrap();
    n.b_takes_over(&scope).await;
    let status = |uid: &str| {
        scalar(
            &n.b,
            "SELECT status FROM client_tool_call WHERE history_uid = ?1",
            uid,
        )
    };

    n.assert_refused(&scope, n.a.open_client_call("c2", &session("x")).await);
    assert_eq!(status("c2"), None);
    n.assert_refused(
        &scope,
        n.a.finish_client_call("c1", &ClientCallOutcome::Cancelled)
            .await,
    );
    n.assert_refused(&scope, n.a.defer_client_call("c1").await);
    n.assert_refused(
        &scope,
        n.a.save_client_call_state("c1", &serde_json::json!({"k": 1}))
            .await,
    );
    assert_eq!(status("c1").as_deref(), Some("pending"));
    assert_eq!(
        scalar(
            &n.b,
            "SELECT state FROM client_tool_call WHERE history_uid = ?1",
            "c1"
        ),
        Some(String::new()),
        "no state was saved (a null state reads as empty here)"
    );

    n.b.save_client_call_state("c1", &serde_json::json!({"k": 1}))
        .await
        .unwrap();
    assert!(n.b.defer_client_call("c1").await.unwrap());
    assert!(
        n.b.finish_client_call("c1", &ClientCallOutcome::Cancelled)
            .await
            .unwrap()
    );
    n.b.open_client_call("c2", &session("x")).await.unwrap();
    assert_eq!(status("c2").as_deref(), Some("pending"));
}

#[tokio::test]
async fn stale_sensitive_ask_write_refused() {
    use crate::questions::model::{AskState, SensitiveAskRecord};
    let n = nodes();
    let scope = Scope::Agent("x".into());
    let ask = |id: &str| SensitiveAskRecord {
        ask_id: id.into(),
        purpose: "a token".into(),
        label: None,
        session: session("x"),
        state: AskState::Open,
        requested_at: crate::time::now(),
        closed_at: None,
    };
    n.a_then_b(&scope).await;
    n.a.open_sensitive_ask(&ask("s1")).await.unwrap();
    n.b_takes_over(&scope).await;

    n.assert_refused(&scope, n.a.open_sensitive_ask(&ask("s2")).await);
    n.assert_refused(&scope, n.a.close_sensitive_ask("s1", AskState::Abandoned).await);
    let open = n.b.open_sensitive_asks_all().await.unwrap();
    assert_eq!(open.len(), 1, "s1 stays open, s2 was never written");

    assert!(
        n.b.close_sensitive_ask("s1", AskState::Abandoned)
            .await
            .unwrap()
    );
    n.b.open_sensitive_ask(&ask("s2")).await.unwrap();
}

fn detached(id: &str, parent: Option<&str>) -> crate::schema::DetachedScript {
    crate::schema::DetachedScript {
        id: id.into(),
        agent_id: "x".into(),
        session: session("x"),
        parent_id: parent.map(str::to_string),
        depth: 0,
        intent: "i".into(),
        state: crate::schema::DetachedScriptState::Running,
        timeout_secs: 600,
        code: "1".into(),
        tool_calls: serde_json::json!([]),
        created_at: crate::time::now(),
        finished_at: None,
        outcome: None,
        delivered_at: None,
        cancelled_by: None,
    }
}

/// Spec 058: every write that advances a detached script is fenced on its agent's scope.
#[tokio::test]
async fn stale_detached_script_write_refused() {
    use crate::schema::{Canceller, DetachedScriptState};
    let n = nodes();
    let scope = Scope::Agent("x".into());
    n.a_then_b(&scope).await;
    n.a.open_detached_script(detached("d_1", None)).await.unwrap();
    n.a.open_detached_script(detached("d_2", None)).await.unwrap();
    n.b_takes_over(&scope).await;
    let now = crate::time::now();
    let done = || serde_json::json!({"ok": true});

    n.assert_refused(&scope, n.a.open_detached_script(detached("d_3", None)).await);
    n.assert_refused(&scope, n.a.record_detached_progress("d_1", serde_json::json!([1])).await);
    n.assert_refused(
        &scope,
        n.a.close_detached_script("d_1", DetachedScriptState::Succeeded, done(), serde_json::json!([]), now)
            .await,
    );
    n.assert_refused(
        &scope,
        n.a.cancel_detached_script("d_2", Canceller::Agent("x".into()), now).await,
    );
    n.assert_refused(&scope, n.a.claim_deliverable_scripts(&session("x")).await);
    n.assert_refused(&scope, n.a.interrupt_running_scripts("x", None, None).await);
    assert!(n.b.get_detached_script("d_3").await.unwrap().is_none());
    let kept = n.b.get_detached_script("d_1").await.unwrap().unwrap();
    assert_eq!(kept.state, DetachedScriptState::Running);
    assert_eq!(kept.tool_call_count(), 0);

    // The same writes by the new owner succeed.
    n.b.open_detached_script(detached("d_3", None)).await.unwrap();
    n.b.record_detached_progress("d_1", serde_json::json!([1])).await.unwrap();
    assert!(
        n.b.close_detached_script("d_1", DetachedScriptState::Succeeded, done(), serde_json::json!([]), now)
            .await
            .unwrap()
    );
    assert_eq!(
        n.b.cancel_detached_script("d_2", Canceller::Agent("x".into()), now).await.unwrap(),
        CancelOutcome::Cancelled(vec!["d_2".into()])
    );
    assert_eq!(n.b.claim_deliverable_scripts(&session("x")).await.unwrap().len(), 1);
    assert_eq!(n.b.interrupt_running_scripts("x", None, None).await.unwrap().len(), 1);
}

/// One file coming with an outcome.
fn handed(file_id: &str) -> PreparedFiles {
    let file = PreparedFile {
        filename: format!("{file_id}.txt"),
        mime_type: "text/plain".into(),
        size: 1,
        file_id: file_id.into(),
    };
    PreparedFiles { files: vec![file], missing: vec![] }
}

/// A consultation of `y` by `x`.
fn consultation(id: &str) -> crate::schema::Subagent {
    let mut row = worker(id);
    row.consultee_id = Some("y".into());
    row.principal_user_id = Some("u".into());
    row
}

/// Spec 064 research D3: a consultation's row has two sides. What the consulting agent causes
/// is fenced on its scope, what the consultee's own turn causes on the consultee's. A node that
/// lost the consultee may no longer settle or ask, while it still holds the consulting scope and
/// may stop, reply and follow up; the consultee's new owner settles.
#[tokio::test]
async fn consultation_sides_are_fenced_on_their_own_agent() {
    use crate::schema::{SubagentState, SubagentStopReason};
    let n = nodes();
    let consulting = Scope::Agent("x".into());
    let consultee = Scope::Agent("y".into());
    n.a_then_b(&consulting).await;
    n.a_then_b(&consultee).await;
    n.a.open_subagents(vec![consultation("c_1"), consultation("c_2"), consultation("c_3")])
        .await
        .unwrap();
    n.b_takes_over(&consultee).await;
    let now = crate::time::now();
    let answered = || Settled::Answered { result: "done".into(), truncated: false, files: handed("f1") };

    // The consultee side, from the node that lost it, is refused.
    n.assert_refused(&consultee, n.a.settle_subagent("c_1", answered(), now).await);
    n.assert_refused(&consultee, n.a.ask_subagent("c_2", "which?", handed("f2"), 0, now).await);
    n.assert_refused(
        &consultee,
        n.a.stop_subagent("c_3", SubagentStopReason::ConsulteeDeleted, now).await,
    );
    n.assert_refused(&consultee, n.a.stop_consultations_of(&"y".to_string(), now).await);
    assert_eq!(n.b.get_subagent("c_1").await.unwrap().unwrap().state, SubagentState::Running);
    assert!(n.b.list_session_files(&session("x")).await.unwrap().is_empty(), "no refused outcome's file");

    // The consultee's new owner settles and asks; the consulting side, still held by A, stops,
    // follows up and replies.
    n.b.settle_subagent("c_1", answered(), now).await.unwrap().unwrap();
    n.b.ask_subagent("c_2", "which?", handed("f2"), 0, now).await.unwrap().unwrap();
    assert_eq!(n.a.list_session_files(&session("x")).await.unwrap().len(), 2, "handed to the consulting side");
    assert!(!*n.a.ownership_lost(&consulting).borrow());
    n.a.follow_up_subagent("c_1", now, now).await.unwrap().unwrap();
    n.a.reply_subagent("c_2", now, now).await.unwrap().unwrap();
    assert!(matches!(
        n.a.stop_subagent("c_3", SubagentStopReason::ByAgent, now).await.unwrap(),
        StopOutcome::Stopped(_)
    ));
    // A time-out is the consulting side's timer.
    n.a.settle_subagent("c_2", Settled::TimedOut("late".into()), now).await.unwrap().unwrap();
    assert_eq!(n.b.stop_consultations_of(&"y".to_string(), now).await.unwrap().len(), 1, "c_1 again running");
}

fn worker(id: &str) -> crate::schema::Subagent {
    let mut row = crate::storage::sqlite::subagent::tests::worker(id, session("x"), 1);
    row.agent_id = "x".into();
    row
}

/// Spec 059: every write that advances a worker is fenced on its agent's scope, one test row per
/// fenced `SubagentStorage` method.
#[tokio::test]
async fn stale_subagent_write_refused() {
    use crate::schema::{SubagentState, SubagentStopReason};
    let n = nodes();
    let scope = Scope::Agent("x".into());
    n.a_then_b(&scope).await;
    n.a.open_subagents(vec![worker("s_1"), worker("s_2"), worker("s_3")]).await.unwrap();
    n.a.ask_subagent("s_2", "which?", Default::default(), 1_000, crate::time::now()).await.unwrap().unwrap();
    n.b_takes_over(&scope).await;
    let now = crate::time::now();
    let answered = || Settled::Answered { result: "done".into(), truncated: false, files: handed("f1") };

    n.assert_refused(&scope, n.a.open_subagents(vec![worker("s_4")]).await);
    n.assert_refused(&scope, n.a.ask_subagent("s_1", "q", handed("f2"), 0, now).await);
    n.assert_refused(&scope, n.a.reply_subagent("s_2", now, now).await);
    n.assert_refused(&scope, n.a.settle_subagent("s_1", answered(), now).await);
    n.assert_refused(&scope, n.a.stop_subagent("s_3", SubagentStopReason::ByAgent, now).await);
    n.assert_refused(&scope, n.a.mark_subagents_seen(&["s_2".into()]).await);
    n.assert_refused(&scope, n.a.claim_subagent_deliveries(&session("x"), &[]).await);
    n.assert_refused(&scope, n.a.reown_running_subagents(&"x".to_string(), i64::MAX as u64).await);
    n.assert_refused(
        &scope,
        n.a.stop_session_subagents(&session("x"), SubagentStopReason::ConversationDeleted, now).await,
    );
    assert!(n.b.get_subagent("s_4").await.unwrap().is_none());
    assert_eq!(n.b.get_subagent("s_1").await.unwrap().unwrap().state, SubagentState::Running);
    assert!(n.b.list_session_files(&session("x")).await.unwrap().is_empty(), "no refused outcome's file");

    // The same writes by the new owner succeed.
    n.b.open_subagents(vec![worker("s_4")]).await.unwrap();
    assert!(n.b.claim_subagent_deliveries(&session("x"), &[]).await.unwrap().len() == 1, "s_2's question");
    n.b.reply_subagent("s_2", now, now).await.unwrap().unwrap();
    n.b.ask_subagent("s_2", "again?", handed("f2"), 0, now).await.unwrap().unwrap();
    assert_eq!(n.b.mark_subagents_seen(&["s_2".into()]).await.unwrap(), vec!["s_2".to_string()]);
    n.b.settle_subagent("s_1", answered(), now).await.unwrap().unwrap();
    assert!(matches!(
        n.b.stop_subagent("s_3", SubagentStopReason::ByAgent, now).await.unwrap(),
        StopOutcome::Stopped(_)
    ));
    assert_eq!(n.b.reown_running_subagents(&"x".to_string(), i64::MAX as u64).await.unwrap().len(), 1);
    assert_eq!(
        n.b.stop_session_subagents(&session("x"), SubagentStopReason::ConversationDeleted, now)
            .await
            .unwrap()
            .len(),
        2,
        "s_2 asking and s_4 running"
    );
}

/// Two claimers on two connections race for the same rows: each script is taken once.
#[tokio::test]
async fn detached_claims_race_and_split_the_rows() {
    use crate::schema::DetachedScriptState;
    let n = nodes();
    for i in 0..20 {
        let id = format!("d_{i}");
        n.a.open_detached_script(detached(&id, None)).await.unwrap();
        assert!(
            n.a.close_detached_script(
                &id,
                DetachedScriptState::Succeeded,
                serde_json::json!({}),
                serde_json::json!([]),
                crate::time::now(),
            )
            .await
            .unwrap()
        );
    }
    let (a, b) = (n.a.clone(), n.b.clone());
    let ta = tokio::spawn(async move { a.claim_deliverable_scripts(&session("x")).await.unwrap() });
    let tb = tokio::spawn(async move { b.claim_deliverable_scripts(&session("x")).await.unwrap() });
    let mut ids: Vec<String> = ta.await.unwrap().into_iter().chain(tb.await.unwrap()).map(|s| s.id).collect();
    assert_eq!(ids.len(), 20);
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 20, "a script was claimed twice");
}

/// Cancel and finish race on two connections: exactly one of them wins.
#[tokio::test]
async fn detached_cancel_and_close_race() {
    use crate::schema::{Canceller, DetachedScriptState};
    let n = nodes();
    for round in 0..10 {
        let id = format!("d_{round}");
        n.a.open_detached_script(detached(&id, None)).await.unwrap();
        let (a, b, ia, ib) = (n.a.clone(), n.b.clone(), id.clone(), id.clone());
        let close = tokio::spawn(async move {
            a.close_detached_script(&ia, DetachedScriptState::Succeeded, serde_json::json!({}), serde_json::json!([]), crate::time::now())
                .await
                .unwrap()
        });
        let cancel = tokio::spawn(async move {
            b.cancel_detached_script(&ib, Canceller::Agent("x".into()), crate::time::now()).await.unwrap()
        });
        let closed = close.await.unwrap();
        let cancelled = matches!(cancel.await.unwrap(), CancelOutcome::Cancelled(_));
        assert!(closed ^ cancelled, "round {round}: closed {closed}, cancelled {cancelled}");
    }
}

#[tokio::test]
async fn stale_task_run_write_refused() {
    let n = nodes();
    let scope = Scope::Control;
    n.a_then_b(&scope).await;
    let now = crate::time::now();
    let run = n
        .a
        .open_task_run("x".into(), "daily".into(), now, "key".into())
        .await
        .unwrap();
    n.b_takes_over(&scope).await;

    n.assert_refused(
        &scope,
        n.a.open_task_run("x".into(), "other".into(), now, "key2".into())
            .await,
    );
    n.assert_refused(&scope, n.a.close_task_run(run, TaskRunState::Answered, now).await);
    let open = n.b.open_task_runs().await.unwrap();
    assert_eq!(open.len(), 1, "the run stays open, the second was never written");

    n.b.close_task_run(run, TaskRunState::Answered, now)
        .await
        .unwrap();
    n.b.open_task_run("x".into(), "other".into(), now, "key2".into())
        .await
        .unwrap();
}

/// Rows opened by an owner carry its fence (`owner_node`, `owner_token`); a process that holds no
/// fence leaves them null.
#[tokio::test]
async fn opened_rows_carry_the_owner() {
    let n = nodes();
    let scope = Scope::Agent("x".into());
    let fence = n.a.claim(&scope, "node-a", None).await.unwrap();
    n.a.open_client_call("c1", &session("x")).await.unwrap();
    n.b.open_client_call("c2", &session("x")).await.unwrap_or(());
    let owner = |uid: &str| {
        scalar(
            &n.a,
            "SELECT owner_node || ':' || CAST(owner_token AS TEXT) FROM client_tool_call WHERE history_uid = ?1",
            uid,
        )
    };
    assert_eq!(owner("c1"), Some(format!("node-a:{}", fence.token)));
    // B held no fence yet: its row is unowned (NULL concatenates to NULL).
    assert_eq!(owner("c2"), Some(String::new()));
}

/// A gateway holds no fence and is never refused (contract rule 5).
#[tokio::test]
async fn unfenced_writer_unaffected() {
    let n = nodes();
    let scope = Scope::Agent("x".into());
    n.a_then_b(&scope).await;
    n.b_takes_over(&scope).await;
    // A third node over the same database that never claimed anything.
    let (gateway, _dir) = node_storage(n.b.conn.clone());
    gateway
        .save_session_history(session("x"), request("from a gateway"))
        .await
        .unwrap();
    let id = gateway
        .accept_turn(&session("x"), &VizierRequest::default())
        .await
        .unwrap();
    assert!(id > 0);
}

/// PostgreSQL only: a claim waits for a fenced write in progress.
#[test]
fn claim_waits_for_inflight_write() {
    use std::sync::atomic::{AtomicBool, Ordering};
    if !crate::tests_support::testing_postgres() {
        return;
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let n = nodes();
    let scope = Scope::Agent("x".into());
    rt.block_on(n.a_then_b(&scope));

    // A's write is in progress: it has passed its fence check and holds the share lock.
    let conn = n.a.conn.lock().unwrap();
    let tx = conn.unchecked_transaction().unwrap();
    super::fence::check_fence(&tx, &n.a.fences, &scope).unwrap();

    let claimed = Arc::new(AtomicBool::new(false));
    let handle = {
        let (b, scope, claimed) = (n.b.clone(), scope.clone(), claimed.clone());
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(b.claim(&scope, "b", None)).unwrap();
            claimed.store(true, Ordering::SeqCst);
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(
        !claimed.load(Ordering::SeqCst),
        "the claim must wait for the write in progress"
    );
    tx.commit().unwrap();
    drop(conn);
    handle.join().unwrap();
    assert!(claimed.load(Ordering::SeqCst));
    // After the claim, A's next write is refused.
    let late = rt.block_on(n.a.save_session_history(session("x"), request("late")));
    assert!(is_ownership_lost(&late.unwrap_err()));
}

fn chat_request(text: &str) -> VizierRequest {
    VizierRequest {
        content: VizierRequestContent::Chat(text.into()),
        ..Default::default()
    }
}

/// The steered entries of a session, in stored order: their text and `mid_turn`.
/// An agent's own reactions are fenced on it; a person's never are.
#[tokio::test]
async fn stale_agent_reaction_refused() {
    use crate::schema::ReactorKind;
    use crate::storage::reaction::{ReactionStorage, Reactor};
    let n = nodes();
    let scope = Scope::Agent("x".into());
    n.a_then_b(&scope).await;
    let uid = n.a.save_session_history(session("x"), request("hi")).await.unwrap();
    let agent = Reactor { kind: ReactorKind::Agent, id: "x".into(), name: None };
    let person = Reactor { kind: ReactorKind::Person, ..agent.clone() };
    n.a.add_reaction(&uid, &agent, "👀").await.unwrap();
    n.b_takes_over(&scope).await;

    n.assert_refused(&scope, n.a.add_reaction(&uid, &agent, "✅").await);
    n.assert_refused(&scope, n.a.remove_reaction(&uid, &agent, "👀").await);
    assert_eq!(n.b.list_reactions(&uid).await.unwrap().len(), 1);

    n.a.add_reaction(&uid, &person, "👍").await.unwrap();
    n.b.remove_reaction(&uid, &agent, "👀").await.unwrap();
    n.b.add_reaction(&uid, &agent, "✅").await.unwrap();
    assert_eq!(n.b.list_reactions(&uid).await.unwrap().len(), 2);
}

async fn steered(storage: &SqlStorage, s: &VizierSession) -> Vec<(String, bool)> {
    storage
        .list_session_history(s.clone(), None, None, None)
        .await
        .unwrap()
        .into_iter()
        .filter_map(|entry| match entry.content {
            SessionHistoryContent::Request(r) => Some((r.content.to_string(), r.mid_turn)),
            _ => None,
        })
        .collect()
}

/// spec 062 R2: the journal row goes and the history entry arrives in one transaction.
#[tokio::test]
async fn steer_turns_reads_a_message_once() {
    let n = nodes();
    n.a_then_b(&Scope::Agent("x".into())).await;
    let s = session("x");
    let first = n.a.accept_turn(&s, &chat_request("one")).await.unwrap();
    let second = n.a.accept_turn(&s, &chat_request("two")).await.unwrap();
    let items = [
        (Some(first), chat_request("one")),
        (Some(second), chat_request("two")),
        (None, chat_request("unjournaled")),
    ];

    let saved = n.a.steer_turns(&s, &items).await.unwrap();

    assert_eq!(saved.iter().map(|t| t.index).collect::<Vec<_>>(), [0, 1, 2]);
    assert!(
        n.a.pending_turns("x").await.unwrap().is_empty(),
        "both rows went"
    );
    assert_eq!(
        steered(&n.a, &s).await,
        [
            ("one".to_string(), true),
            ("two".to_string(), true),
            ("unjournaled".to_string(), true),
        ]
    );
    // A second boundary finds the rows gone and saves nothing more.
    let again = n.a.steer_turns(&s, &items[..2]).await.unwrap();
    assert!(again.is_empty());
    assert_eq!(steered(&n.a, &s).await.len(), 3);
}

/// An `/abort` that cancelled the rows first wins; a running row is never taken.
#[tokio::test]
async fn steer_turns_skips_cancelled_and_running_rows() {
    let n = nodes();
    n.a_then_b(&Scope::Agent("x".into())).await;
    let s = session("x");
    let cancelled = n.a.accept_turn(&s, &chat_request("aborted")).await.unwrap();
    n.a.cancel_session_turns(&s).await.unwrap();
    let running = n.a.accept_turn(&s, &chat_request("running")).await.unwrap();
    n.a.start_turn(running).await.unwrap();

    let saved =
        n.a.steer_turns(
            &s,
            &[
                (Some(cancelled), chat_request("aborted")),
                (Some(running), chat_request("running")),
            ],
        )
        .await
        .unwrap();

    assert!(saved.is_empty());
    assert!(steered(&n.a, &s).await.is_empty(), "nothing was saved");
    assert_eq!(
        n.a.pending_turns("x").await.unwrap()[0].state,
        TurnState::Running
    );
}

#[tokio::test]
async fn stale_steer_refused() {
    let n = nodes();
    let scope = Scope::Agent("x".into());
    n.a_then_b(&scope).await;
    let s = session("x");
    let id = n.a.accept_turn(&s, &chat_request("late")).await.unwrap();
    n.b_takes_over(&scope).await;

    n.assert_refused(
        &scope,
        n.a.steer_turns(&s, &[(Some(id), chat_request("late"))])
            .await,
    );
    assert_eq!(
        n.b.pending_turns("x").await.unwrap().len(),
        1,
        "the row survived"
    );
    assert!(steered(&n.b, &s).await.is_empty(), "nothing was saved");

    let saved =
        n.b.steer_turns(&s, &[(Some(id), chat_request("late"))])
            .await
            .unwrap();
    assert_eq!(saved.len(), 1);
}

fn ui_page(id: &str) -> UiPageRecord {
    UiPageRecord {
        id: id.into(),
        agent_id: "x".into(),
        session: session("x"),
        title: "Page".into(),
        latest_version: 1,
        state: None,
        state_seq: 0,
        created_at: 1,
        updated_at: 1,
    }
}

fn ui_version() -> NewUiPageVersion {
    NewUiPageVersion {
        size: 1,
        sha256: "00".repeat(32),
        origin: VersionOrigin::Full,
        base_version: None,
        edit_count: None,
    }
}

/// Spec 063: every write that advances a page is fenced on its agent's scope. The page's state
/// is the person's and is not.
#[tokio::test]
async fn stale_ui_page_write_refused() {
    let n = nodes();
    let scope = Scope::Agent("x".into());
    n.a_then_b(&scope).await;
    n.a.create_ui_page(&ui_page("pg_1"), &ui_version()).await.unwrap();
    n.b_takes_over(&scope).await;
    let clean = serde_json::json!({"state": "clean"});

    n.assert_refused(&scope, n.a.create_ui_page(&ui_page("pg_2"), &ui_version()).await);
    n.assert_refused(&scope, n.a.add_ui_page_version("pg_1", 1, &ui_version(), None).await);
    n.assert_refused(&scope, n.a.set_ui_page_verification("pg_1", 1, &clean).await);
    n.assert_refused(&scope, n.a.set_ui_page_history_uid("pg_1", 1, "h").await);
    n.assert_refused(&scope, n.a.sweep_pending_ui_verifications("x", u64::MAX).await);
    assert!(n.b.get_ui_page("pg_2").await.unwrap().is_none());
    assert_eq!(n.b.get_ui_page("pg_1").await.unwrap().unwrap().latest_version, 1);

    // The state is not fenced: a former owner (or a gateway) may still save it.
    n.a.save_ui_page_state("pg_1", &serde_json::json!({"n": 1}), None).await.unwrap();

    // The same writes by the new owner succeed.
    n.b.create_ui_page(&ui_page("pg_2"), &ui_version()).await.unwrap();
    assert_eq!(
        n.b.add_ui_page_version("pg_1", 1, &ui_version(), None).await.unwrap(),
        AddVersionOutcome::Added(2)
    );
    n.b.set_ui_page_verification("pg_1", 1, &clean).await.unwrap();
    n.b.set_ui_page_history_uid("pg_1", 1, "h").await.unwrap();
    // Version 2 was written under B's fence, so a sweep below any token leaves it alone.
    assert_eq!(n.b.sweep_pending_ui_verifications("x", 0).await.unwrap(), 0);
}

/// Triggers: every write that advances events and runs is `control`'s.
#[tokio::test]
async fn stale_trigger_write_refused() {
    use crate::schema::{EventStatus, OverlapPolicy, Requester, Trigger, TriggerRunState, WhenFull};
    use crate::storage::trigger::{MonitorRecord, NewEvent, TriggerStorage, Verdict};

    let n = nodes();
    let scope = Scope::Control;
    n.a_then_b(&scope).await;
    let now = crate::time::now();
    let trigger = Trigger {
        id: "t".into(),
        agent_id: "x".into(),
        slug: "ci".into(),
        kind: "webhook".into(),
        title: "CI".into(),
        instruction: "Tell me".into(),
        settings: serde_json::json!({}),
        requester: Requester::User("u".into()),
        delivers_to: None,
        is_active: true,
        awaiting_approval: false,
        needs_attention: None,
        secret_held: false,
        overlap: OverlapPolicy::Wait,
        hourly_limit: None,
        cooldown_secs: 0,
        triage: None,
        summary_hours: None,
        last_summary_at: None,
        created_at: now,
        last_fired_at: None,
    };
    n.a.create_trigger(&trigger).await.unwrap();
    let event = |status| NewEvent {
        trigger_id: "t".into(),
        agent_id: "x".into(),
        received_at: now,
        payload: Some(serde_json::json!({})),
        delivery_id: None,
        status,
        reason: None,
        when_full: WhenFull::DropOldest,
        monitor_state: None,
    };
    n.a.admit_event(event(EventStatus::Waiting)).await.unwrap();
    let judged = n.a.admit_event(event(EventStatus::TriagePending)).await.unwrap().event_id;
    let run = n.a.start_trigger_run(&trigger, now, "key".into()).await.unwrap().unwrap().run.id;
    n.b_takes_over(&scope).await;

    let verdict = Verdict { event_id: judged, important: false, reason: "no".into(), untriaged: false };
    n.assert_refused(&scope, n.a.admit_event(event(EventStatus::Waiting)).await);
    n.assert_refused(&scope, n.a.record_verdicts("t", std::slice::from_ref(&verdict), WhenFull::DropOldest).await);
    n.assert_refused(&scope, n.a.record_triage_call("t", now).await);
    n.assert_refused(&scope, n.a.start_trigger_run(&trigger, now, "key2".into()).await);
    n.assert_refused(&scope, n.a.close_trigger_run(run, TriggerRunState::Answered, now, None).await);
    n.assert_refused(&scope, n.a.claim_delivery(run, now).await);
    n.assert_refused(&scope, n.a.interrupt_expired_trigger_runs_except(u64::MAX >> 1, &[]).await);
    n.assert_refused(&scope, n.a.mark_summarised("t", &[judged], &[], now).await);
    n.assert_refused(&scope, n.a.note_trigger_fired("t", now).await);
    n.assert_refused(&scope, n.a.note_trigger_summarised("t", now).await);
    n.assert_refused(&scope, n.a.set_trigger_attention("t", Some("gone".into())).await);
    n.assert_refused(&scope, n.a.save_monitor_record("t", &MonitorRecord::default()).await);

    let stored = n.b.get_trigger_by_id("t").await.unwrap().unwrap();
    assert_eq!((stored.last_fired_at, stored.needs_attention), (None, None));
    assert_eq!(n.b.list_trigger_events("t", None, 10).await.unwrap().len(), 2, "nothing more was written");
    assert_eq!(n.b.open_trigger_runs().await.unwrap().len(), 1, "the run stays open");

    n.b.record_verdicts("t", &[verdict], WhenFull::DropOldest).await.unwrap();
    assert!(n.b.claim_delivery(run, now).await.unwrap());
    assert!(n.b.close_trigger_run(run, TriggerRunState::Answered, now, None).await.unwrap().is_some());
    n.b.note_trigger_fired("t", now).await.unwrap();
    assert!(n.b.set_trigger_attention("t", Some("gone".into())).await.unwrap());
    n.b.save_monitor_record("t", &MonitorRecord::default()).await.unwrap();
}

#[tokio::test]
async fn stale_learning_write_refused() {
    use crate::learning::Failure;
    use crate::storage::learning::{Finished, LearningStorage};

    let n = nodes();
    let scope = Scope::Agent("x".into());
    n.a_then_b(&scope).await;
    let chat = session("x");
    let now = crate::time::now();
    n.a.learning_make_due(&chat, now).await.unwrap();
    n.a.learning_claim(&chat, now).await.unwrap().unwrap();
    n.b_takes_over(&scope).await;

    let finished = Finished {
        reflected_seq: 9,
        entry: None,
        more_left: false,
    };
    n.assert_refused(&scope, n.a.learning_make_due(&chat, now).await);
    n.assert_refused(&scope, n.a.learning_claim(&chat, now).await);
    n.assert_refused(&scope, n.a.learning_finish(&chat, finished.clone(), now).await);
    n.assert_refused(&scope, n.a.learning_fail(&chat, Failure::Error, now).await);
    n.assert_refused(&scope, n.a.learning_release(&chat, now).await);
    n.assert_refused(&scope, n.a.learning_release_running("x", now).await);

    let left = n.b.learning_progress(&chat).await.unwrap().unwrap();
    assert!(left.running && left.reflected_seq.is_none(), "{left:?}");

    assert_eq!(n.b.learning_release_running("x", now).await.unwrap(), 1);
    n.b.learning_claim(&chat, now).await.unwrap().unwrap();
    n.b.learning_finish(&chat, finished, now).await.unwrap();
}

#[tokio::test]
async fn stale_learning_review_refused() {
    use crate::storage::learning::LearningStorage;

    let n = nodes();
    let scope = Scope::Control;
    n.a_then_b(&scope).await;
    n.b_takes_over(&scope).await;
    let ids = ["r1".to_string()];
    let now = crate::time::now();

    n.assert_refused(&scope, n.a.learning_mark_reviewed("x", &ids, "c", now).await);
    n.b.learning_mark_reviewed("x", &ids, "c", now).await.unwrap();
}

crate::postgres_tests!(
    stale_learning_write_refused,
    stale_learning_review_refused,
    stale_trigger_write_refused,
    stale_history_save_refused,
    stale_turn_transition_refused,
    stale_client_call_write_refused,
    stale_sensitive_ask_write_refused,
    stale_detached_script_write_refused,
    stale_subagent_write_refused,
    consultation_sides_are_fenced_on_their_own_agent,
    detached_claims_race_and_split_the_rows,
    detached_cancel_and_close_race,
    stale_task_run_write_refused,
    opened_rows_carry_the_owner,
    unfenced_writer_unaffected,
    claim_waits_for_inflight_write,
    steer_turns_reads_a_message_once,
    steer_turns_skips_cancelled_and_running_rows,
    stale_steer_refused,
    stale_ui_page_write_refused,
    stale_agent_reaction_refused,
);
