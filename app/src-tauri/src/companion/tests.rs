use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;

use super::{
    platform::{Do, fake::Fake},
    session::QuestionKind,
    *,
};
use crate::browser::tools::Done;

const EVERYTHING: Allowed = Allowed { click_and_type: true, borrow_input: true };

struct Setup {
    fake: Fake,
    companion: Arc<Companion>,
    asked: Arc<AtomicUsize>,
}

fn key() -> Key {
    Key { agent_id: "linus".into(), topic_id: "t".into() }
}

/// One shared window, Budget, whose controls the tests know as c1 to c6 after a look.
async fn setup() -> Setup {
    let fake = Fake::default();
    fake.window(
        1,
        "Budget",
        &[
            ("button", "View", &[Do::Press]),
            ("edit", "Name", &[Do::SetText]),
            ("button", "Delete rows", &[Do::Press]),
            ("password", "Password", &[Do::SetText]),
            ("button", "", &[Do::Press]),
            ("canvas", "Drawing", &[]),
        ],
    );
    fake.window(2, "Private", &[("text", "secret", &[])]);
    let asked = Arc::new(AtomicUsize::new(0));
    let companion = Companion::timed(
        Arc::new(fake.clone()),
        Box::new(|_| {}),
        Duration::from_millis(400),
        Duration::from_millis(10),
        Duration::from_millis(1),
    );
    companion.open(key(), "local".into(), "linus".into(), EVERYTHING);
    let budget = fake.state().windows[0].clone();
    companion.share(vec![budget]).await.unwrap();
    let setup = Setup { fake, companion, asked };
    setup.call("look", json!({})).await.unwrap();
    setup
}

impl Setup {
    async fn call(&self, tool: &str, args: Value) -> Result<Done, Fail> {
        self.companion.call(tool, &args).await
    }

    async fn code(&self, tool: &str, args: Value) -> String {
        match self.call(tool, args).await {
            Ok(done) => format!("ok {}", done.result),
            Err(fail) => fail.code,
        }
    }

    fn question(&self) -> Option<session::Question> {
        self.companion.with(|s| s.question.clone()).unwrap_or(None)
    }

    /// Answers every question that comes: yes to those listed.
    fn person(&self, yes: &'static [QuestionKind]) -> tokio::task::JoinHandle<()> {
        let (companion, asked) = (self.companion.clone(), self.asked.clone());
        tokio::spawn(async move {
            loop {
                if let Ok(Some(q)) = companion.with(|s| s.question.clone()) {
                    asked.fetch_add(1, Ordering::SeqCst);
                    companion.answer(q.id, yes.contains(&q.kind));
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
    }

    fn times_asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }

    async fn asks(&self) -> session::Question {
        for _ in 0..200 {
            if let Some(q) = self.question() {
                return q;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        panic!("nothing was asked");
    }
}

fn press(reference: &str) -> Value {
    json!({ "ref": reference, "do": "press", "effect": "none" })
}

#[tokio::test]
async fn only_what_is_shared_is_seen() {
    let s = setup().await;
    let seen = s.call("look", json!({ "picture": true })).await.unwrap();
    assert!(seen.result["outline"].as_str().unwrap().contains("Budget") || seen.result["item"] == "w1");
    assert!(!seen.result.to_string().contains("Private") && !seen.result.to_string().contains("secret"));
    assert_eq!(seen.blobs.len(), 1);
    assert!(seen.blobs[0].see);
    assert_eq!(s.code("look", json!({ "item": "w2" })).await, "not_shared");

    s.companion.unshare("w1").await.unwrap();
    assert_eq!(s.code("look", json!({})).await, "not_shared");
    assert_eq!(s.code("point", json!({ "ref": "c1", "label": "x" })).await, "stale_ref");
    assert_eq!(s.code("act", press("c1")).await, "stale_ref");
    assert!(s.fake.done().is_empty());
}

#[tokio::test]
async fn a_minimised_or_closed_window_is_said() {
    let s = setup().await;
    s.fake.state().windows[0].visible = false;
    assert_eq!(s.code("look", json!({})).await, "not_visible");
    s.fake.close(1);
    assert_eq!(s.code("look", json!({ "item": "w1" })).await, "not_shared");
    assert!(!s.companion.is_sharing());
}

#[tokio::test]
async fn the_agent_acts_only_once_allowed_and_is_asked_about_once() {
    let s = setup().await;
    let person = s.person(&[QuestionKind::Control]);
    assert!(s.code("act", press("c1")).await.starts_with("ok"));
    let done = s.call("act", json!({ "ref": "c2", "do": "set_text", "text": "Ann", "effect": "none" })).await.unwrap();
    assert_eq!(done.result["changed"], true);
    assert!(done.result["now"].as_str().unwrap().contains("Ann"));
    assert_eq!(s.times_asked(), 1);
    assert_eq!(s.fake.done(), ["press View", "set_text Name Ann"]);
    person.abort();
}

#[tokio::test]
async fn just_show_me_lasts_until_the_person_wants_the_work_done() {
    let s = setup().await;
    let person = s.person(&[]);
    assert_eq!(s.code("act", press("c1")).await, "no_control");
    assert_eq!(s.code("act", press("c1")).await, "no_control");
    assert_eq!(s.times_asked(), 1);
    person.abort();
    let person = s.person(&[QuestionKind::Control]);
    s.companion.ask_control_again();
    assert!(s.code("act", press("c1")).await.starts_with("ok"));
    person.abort();
}

#[tokio::test]
async fn sending_and_deleting_are_asked_about_every_time_by_either_check() {
    let s = setup().await;
    let person = s.person(&[QuestionKind::Control]);
    assert_eq!(s.code("act", press("c3")).await, "declined", "the name says it");
    assert_eq!(s.code("act", json!({ "ref": "c1", "do": "press", "effect": "sends" })).await, "declined", "the agent says it");
    assert_eq!(s.code("act", press("c5")).await, "declined", "nothing says what it does");
    assert!(s.fake.done().is_empty());
    person.abort();
    let person = s.person(&[QuestionKind::Deletes]);
    assert!(s.code("act", press("c3")).await.starts_with("ok"));
    assert!(s.code("act", press("c3")).await.starts_with("ok"));
    assert_eq!(s.times_asked(), 1 + 3 + 2);
    person.abort();
}

#[tokio::test]
async fn passwords_are_neither_read_nor_typed() {
    let s = setup().await;
    let person = s.person(&[QuestionKind::Control, QuestionKind::Borrow]);
    assert_eq!(s.code("act", json!({ "ref": "c4", "do": "set_text", "text": "x", "effect": "none" })).await, "password");
    assert_eq!(s.code("input", json!({ "item": "w1", "do": "click", "ref": "c4", "why": "x", "effect": "none" })).await, "password");
    let password = s.fake.state().nodes[&1][3].clone();
    s.fake.state().focused = Some(password);
    let typed = json!({ "item": "w1", "do": "type", "text": "hunter2", "why": "x", "effect": "none" });
    assert_eq!(s.code("input", typed).await, "password");
    assert!(s.fake.done().iter().all(|d| !d.contains("hunter2")));
    person.abort();
}

#[tokio::test]
async fn stop_ends_the_step_the_queue_and_the_question() {
    let s = setup().await;
    let calls: Vec<_> = (0..3)
        .map(|_| {
            let companion = s.companion.clone();
            tokio::spawn(async move { companion.call("act", &press("c1")).await })
        })
        .collect();
    s.asks().await;
    s.companion.stop();
    for call in calls {
        assert_eq!(call.await.unwrap().unwrap_err().code, "stopped");
    }
    assert_eq!(s.code("look", json!({})).await, "stopped");
    assert!(s.fake.done().is_empty() && s.question().is_none());
    s.companion.resume();
    assert!(s.code("look", json!({})).await.starts_with("ok"));
}

#[tokio::test]
async fn ending_clears_everything_and_a_new_session_starts_from_nothing() {
    let s = setup().await;
    s.companion.with(|x| x.control = Consent::Allowed).unwrap();
    s.call("point", json!({ "ref": "c1", "label": "Click View" })).await.unwrap();
    assert!(!s.fake.state().drawn.is_empty());
    s.companion.end();
    assert!(s.fake.state().drawn.is_empty());
    assert_eq!(s.code("look", json!({})).await, "ended");
    s.companion.open(key(), "local".into(), "linus".into(), EVERYTHING);
    assert_eq!(s.companion.status()["control"], "none");
    assert_eq!(s.companion.status()["shared"], json!([]));
    assert_eq!(s.code("act", press("c1")).await, "stale_ref");
}

#[tokio::test]
async fn another_conversation_with_the_agent_keeps_what_is_shared_and_allowed() {
    let s = setup().await;
    s.companion.with(|x| x.control = Consent::Allowed).unwrap();
    s.call("point", json!({ "ref": "c1", "label": "Click View" })).await.unwrap();
    let other = Key { topic_id: "other".into(), ..key() };
    s.companion.open(other.clone(), "local".into(), "linus".into(), EVERYTHING);
    assert_eq!(s.companion.key(), Some(other.clone()));
    let status = s.companion.status();
    assert_eq!((&status["control"], &status["shared"][0]["title"], &status["marks"]), (&json!("allowed"), &json!("Budget"), &json!(0)));

    // Nothing runs before the person says something there, and what was read before is unknown.
    assert_eq!(s.code("look", json!({})).await, "stopped");
    s.companion.resume();
    assert_eq!(s.code("act", press("c1")).await, "stale_ref");
    assert!(s.code("look", json!({})).await.starts_with("ok"));

    // Another agent, or the same one on another account, starts from nothing.
    let budget = s.fake.state().windows[0].clone();
    for (agent, account) in [("edi", "local"), ("linus", "work")] {
        s.companion.open(other.clone(), "local".into(), "linus".into(), EVERYTHING);
        s.companion.share(vec![budget.clone()]).await.unwrap();
        s.companion.open(Key { agent_id: agent.into(), topic_id: "third".into() }, account.into(), agent.into(), EVERYTHING);
        assert_eq!(s.companion.status()["shared"], json!([]), "{agent} on {account}");
        assert_eq!(s.companion.status()["control"], "none");
    }
}

#[tokio::test]
async fn a_lock_ends_the_session() {
    let s = setup().await;
    s.fake.state().locked = true;
    for _ in 0..100 {
        if s.companion.key().is_none() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("still open");
}

#[tokio::test]
async fn nobody_answering_ends_the_wait_without_acting() {
    let s = setup().await;
    assert_eq!(s.code("act", press("c1")).await, "waiting");
    assert!(s.fake.done().is_empty() && s.question().is_none());
    assert_eq!(s.companion.status()["control"], "none", "silence is not an answer");
}

#[tokio::test]
async fn a_step_goes_on_by_itself_once_it_is_done() {
    let s = setup().await;
    let companion = s.companion.clone();
    let call = tokio::spawn(async move { companion.call("ask_step", &json!({ "ref": "c2", "step": "Type your name" })).await });
    assert_eq!(s.asks().await.kind, QuestionKind::Step);
    tokio::time::sleep(Duration::from_millis(60)).await;
    s.fake.state().nodes.get_mut(&1).unwrap()[1].value = Some("Ann".into());
    assert_eq!(call.await.unwrap().unwrap().result["step"], "done");
    assert!(s.question().is_none());
    assert_eq!(s.companion.status()["marks"], 0);

    let person = s.person(&[]);
    assert_eq!(s.call("ask_step", json!({ "step": "Plug it in" })).await.unwrap().result["step"], "skipped");
    person.abort();
    assert_eq!(s.call("ask_step", json!({ "step": "Plug it in" })).await.unwrap().result["step"], "waiting");
}

#[tokio::test]
async fn a_place_that_cannot_be_marked_is_described() {
    let s = setup().await;
    s.fake.state().can_place = false;
    let done = s.call("point", json!({ "ref": "c1", "label": "x" })).await.unwrap();
    assert_eq!(done.result["shown"], false);
    assert!(done.result["described"].as_str().unwrap().contains("View"));
}

fn click(reference: &str) -> Value {
    json!({ "item": "w1", "do": "click", "ref": reference, "why": "the program ignores presses", "effect": "none" })
}

#[tokio::test]
async fn borrowing_is_a_backup_with_a_permission_of_its_own() {
    let s = setup().await;
    let person = s.person(&[QuestionKind::Control, QuestionKind::Borrow]);
    assert_eq!(s.code("input", click("c1")).await, "not_allowed", "not tried without the mouse yet");
    let view = s.fake.state().nodes[&1][0].control.id;
    s.fake.state().refuses.push(view);
    assert_eq!(s.code("act", press("c1")).await, "cannot_act");
    assert_eq!(s.times_asked(), 1, "control");
    for _ in 0..2 {
        assert_eq!(s.call("input", click("c1")).await.unwrap().result["input"], "done");
    }
    assert_eq!(s.times_asked(), 2, "and borrowing, once");
    let state = s.fake.state();
    assert_eq!((state.put_back, state.held.len()), (2, 0));
    drop(state);
    assert_eq!(s.companion.status()["borrowed_now"], false);
    person.abort();
}

#[tokio::test]
async fn refusing_to_lend_leaves_control_as_it_is() {
    let s = setup().await;
    let person = s.person(&[QuestionKind::Control]);
    let keys = json!({ "item": "w1", "do": "keys", "keys": "Ctrl+s", "why": "save", "effect": "none" });
    assert_eq!(s.code("input", keys.clone()).await, "no_borrowing");
    assert_eq!(s.code("input", keys).await, "no_borrowing");
    assert_eq!(s.times_asked(), 2);
    assert_eq!(s.companion.status()["control"], "allowed");
    assert!(s.fake.done().is_empty());
    person.abort();
}

#[tokio::test]
async fn a_borrowed_step_gives_way_at_once() {
    let s = setup().await;
    let person = s.person(&[QuestionKind::Control, QuestionKind::Borrow]);
    let typed = json!({ "item": "w1", "do": "type", "text": "a long text that takes several events", "why": "x", "effect": "none" });
    s.fake.state().person_acts_after = Some(2);
    assert_eq!(s.call("input", typed.clone()).await.unwrap().result["input"], "interrupted");
    assert_eq!(s.fake.state().sent, 2);
    s.fake.state().person_acts_after = None;

    // A window that gets in the way in the middle of a held combination.
    s.fake.state().wrong_window_after = Some(1);
    let keys = json!({ "item": "w1", "do": "keys", "keys": "Ctrl+Shift+s", "why": "x", "effect": "none" });
    assert_eq!(s.code("input", keys).await, "wrong_window");
    let state = s.fake.state();
    assert!(state.held.is_empty(), "nothing stays held down");
    assert_eq!(state.put_back, 2);
    drop(state);
    person.abort();
}

#[tokio::test]
async fn stop_ends_a_borrowed_step_in_the_middle() {
    let s = setup().await;
    s.companion.with(|x| (x.control, x.borrowing) = (Consent::Allowed, Consent::Allowed)).unwrap();
    let companion = s.companion.clone();
    let long = "x".repeat(8 * 400);
    let call = tokio::spawn(async move {
        companion.call("input", &json!({ "item": "w1", "do": "type", "text": long, "why": "x", "effect": "none" })).await
    });
    while s.fake.state().sent < 5 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let companion = s.companion.clone();
    tokio::task::spawn_blocking(move || companion.stop()).await.unwrap();
    let sent = s.fake.state().sent;
    assert!(sent < 400);
    assert_eq!(call.await.unwrap().unwrap_err().code, "stopped");
    assert_eq!(s.fake.state().sent, sent, "nothing after Stop returned");
    assert_eq!(s.fake.state().put_back, 1);
}

#[tokio::test]
async fn lowering_the_level_gives_the_mouse_back_in_the_middle_of_a_step() {
    let s = setup().await;
    s.companion.with(|x| (x.control, x.borrowing) = (Consent::Allowed, Consent::Allowed)).unwrap();
    let companion = s.companion.clone();
    let long = "x".repeat(8 * 400);
    let call = tokio::spawn(async move {
        companion.call("input", &json!({ "item": "w1", "do": "type", "text": long, "why": "x", "effect": "none" })).await
    });
    while s.fake.state().sent < 5 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let companion = s.companion.clone();
    tokio::task::spawn_blocking(move || companion.limit(Allowed { click_and_type: true, borrow_input: false })).await.unwrap();
    let sent = s.fake.state().sent;
    assert_eq!(call.await.unwrap().unwrap_err().code, "not_allowed");
    assert_eq!(s.fake.state().sent, sent, "nothing after the change");
    assert_eq!(s.fake.state().put_back, 1, "the mouse is back");
    // The session goes on with what is still allowed.
    assert!(s.code("act", press("c1")).await.starts_with("ok"));
}

#[tokio::test]
async fn keys_that_send_delete_or_leave_the_window() {
    let s = setup().await;
    let person = s.person(&[QuestionKind::Control, QuestionKind::Borrow]);
    let keys = |k: &str| json!({ "item": "w1", "do": "keys", "keys": k, "why": "x", "effect": "none" });
    assert_eq!(s.code("input", keys("Enter")).await, "declined");
    assert_eq!(s.code("input", keys("Delete")).await, "declined");
    let system = if cfg!(target_os = "macos") { "Cmd+Tab" } else { "Alt+Tab" };
    assert_eq!(s.code("input", keys(system)).await, "not_allowed");
    let mut explained = keys("Enter");
    explained["harmless"] = json!("it starts a new line in a note");
    assert!(s.code("input", explained).await.starts_with("ok"));
    // A click by place on something whose name says it deletes.
    s.call("look", json!({ "picture": true })).await.unwrap();
    let delete = s.fake.state().nodes[&1][2].clone();
    s.fake.state().at = Some(delete);
    let place = json!({ "item": "w1", "do": "click", "x": 40, "y": 30, "why": "x", "effect": "none" });
    assert_eq!(s.code("input", place).await, "declined");
    person.abort();
}

#[tokio::test]
async fn what_the_level_leaves_out_is_refused() {
    let s = setup().await;
    s.companion.set_allowed(Allowed { click_and_type: true, borrow_input: false });
    assert_eq!(s.code("input", click("c1")).await, "not_allowed");
    s.companion.set_allowed(Allowed::NOTHING);
    assert_eq!(s.code("act", press("c1")).await, "not_allowed");
    assert!(s.code("look", json!({})).await.starts_with("ok"));
}

#[tokio::test]
async fn the_whole_screen_reads_window_by_window() {
    let s = setup().await;
    let screen = Window { handle: Handle::Screen, title: "Entire screen".into(), app: String::new(), visible: true };
    s.companion.share(vec![screen]).await.unwrap();
    let all = s.call("look", json!({})).await.unwrap().result;
    let windows = all["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 2);
    let second = windows[1]["id"].as_str().unwrap();
    let one = s.call("look", json!({ "item": second })).await.unwrap().result;
    assert!(one["outline"].as_str().unwrap().contains("secret"));
}

#[tokio::test]
async fn waiting_ends_when_it_appears() {
    let s = setup().await;
    assert_eq!(s.call("wait", json!({ "text": "freeze", "timeout_ms": 1000 })).await.unwrap().result["wait"], "timed_out");
    let companion = s.companion.clone();
    let call = tokio::spawn(async move { companion.call("wait", &json!({ "text": "freeze", "timeout_ms": 5000 })).await });
    s.fake.state().nodes.get_mut(&1).unwrap()[0].control.name = "Freeze top row".into();
    assert_eq!(call.await.unwrap().unwrap().result["wait"], "found");
}

#[tokio::test]
async fn each_message_says_what_is_shared() {
    let s = setup().await;
    let notes = s.companion.notes().await;
    assert!(notes[0].contains("w1 (\"Budget\")") && notes[0].contains("computer_look"), "{notes:?}");
    assert!(notes[1].contains("asked once"), "{notes:?}");
    s.companion.share(vec![]).await.unwrap();
    assert!(s.companion.notes().await[0].contains("not shared any window"));
}

#[tokio::test]
async fn a_note_stays_within_what_the_server_takes() {
    let s = setup().await;
    let windows = s.fake.state().windows.clone();
    for title in ["資料".repeat(200), "\u{1}".repeat(300), "Pull requests ".repeat(30)] {
        for count in [1, 12] {
            let items: Vec<_> = (0..count)
                .map(|i| super::session::Item {
                    id: format!("w{i}"),
                    kind: "window",
                    title: title.clone(),
                    app: windows[0].app.clone(),
                    visible: true,
                    handle: windows[0].handle,
                })
                .collect();
            let note = super::tools::shared_note(&items);
            assert!(note.len() <= 512, "{} bytes: {note}", note.len());
            assert!(note.contains("computer_look"), "{note}");
            assert_eq!(count == 12, note.contains("more") || note.contains("12 windows"), "{note}");
        }
    }
}

#[tokio::test]
async fn keys_go_to_the_control_they_are_for() {
    let s = setup().await;
    let person = s.person(&[QuestionKind::Control, QuestionKind::Borrow]);
    let enter = |reference: &str| {
        json!({ "item": "w1", "do": "keys", "keys": "Enter", "ref": reference, "why": "x", "effect": "none", "harmless": "it opens an address" })
    };
    // Set in the background, which leaves the keyboard where it was.
    s.call("act", json!({ "ref": "c2", "do": "set_text", "text": "example.com", "effect": "none" })).await.unwrap();
    let from = s.fake.done().len();
    let result = s.call("input", enter("c2")).await.unwrap().result;
    assert_eq!(
        s.fake.done()[from..],
        ["focus Name", "input Key { key: Enter, down: true }", "input Key { key: Enter, down: false }"]
    );
    assert!(result["typed_into"].as_str().unwrap().contains("Name"), "{result}");

    // Enter on a button presses it, so what the button is called still counts.
    let from = s.fake.done().len();
    assert_eq!(s.code("input", enter("c3")).await, "declined");
    assert_eq!(s.code("input", enter("c4")).await, "password");
    assert_eq!(s.fake.done().len(), from);

    // A control that does not take the keyboard gets no keys, and may be clicked instead.
    let name = s.fake.state().nodes[&1][1].control.id;
    s.fake.state().refuses.push(name);
    assert_eq!(s.code("input", enter("c2")).await, "cannot_act");
    assert_eq!(s.fake.done().len(), from);
    assert!(s.code("input", click("c2")).await.starts_with("ok"));
    person.abort();
}

#[tokio::test]
async fn a_table_is_typed_across_cells_and_the_agent_is_told_where() {
    let s = setup().await;
    let person = s.person(&[QuestionKind::Control, QuestionKind::Borrow]);
    let mut cell = s.fake.state().nodes[&1][0].clone();
    (cell.control.role, cell.control.name) = ("cell".into(), "B2".into());
    s.fake.state().focused = Some(cell);
    let mut args = json!({ "item": "w1", "do": "type", "text": "Rent\t500\nFood", "why": "x", "effect": "none" });
    args["harmless"] = json!("it moves to the next row");
    let result = s.call("input", args.clone()).await.unwrap().result;
    let done: Vec<String> = s.fake.done().into_iter().filter(|d| !d.contains("down: false")).collect();
    assert_eq!(
        done,
        [
            r#"input Text("Rent")"#,
            "input Key { key: Tab, down: true }",
            r#"input Text("500")"#,
            "input Key { key: Enter, down: true }",
            r#"input Text("Food")"#,
        ]
    );
    for told in ["typed_into", "keyboard_now"] {
        assert!(result[told].as_str().unwrap().contains("B2"), "{result}");
    }

    // Another program took the keyboard at the end: what is in it was not shared.
    s.fake.state().wrong_window_after = Some(s.fake.done().len());
    let result = s.call("input", args).await.unwrap().result;
    assert!(result["typed_into"].is_string() && result.get("keyboard_now").is_none(), "{result}");
    person.abort();
}

#[tokio::test]
async fn a_table_is_not_written_into_one_cell() {
    let s = setup().await;
    s.fake.window(3, "Sheet", &[("cell", "A1", &[Do::SetText])]);
    let sheet = s.fake.state().windows.last().unwrap().clone();
    s.companion.share(vec![sheet]).await.unwrap();
    let seen = s.call("look", json!({ "item": "w2" })).await.unwrap().result.to_string();
    let reference = seen.split("cell").next().unwrap().rsplit(['c']).next().unwrap().trim().to_owned();
    let set = |text: &str| json!({ "ref": format!("c{reference}"), "do": "set_text", "text": text, "effect": "none" });
    assert_eq!(s.code("act", set("Rent\t500")).await, "unsupported");
    assert!(s.fake.done().is_empty());
}

#[tokio::test]
async fn the_middle_button_and_both_ways_of_scrolling() {
    let s = setup().await;
    let person = s.person(&[QuestionKind::Control, QuestionKind::Borrow]);
    s.call("look", json!({ "picture": true })).await.unwrap();
    let step = |what: &str, more: Value| {
        let mut args = json!({ "item": "w1", "do": what, "x": 40, "y": 30, "why": "x", "effect": "none" });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        args
    };
    s.call("input", step("middle_click", json!({}))).await.unwrap();
    s.call("input", step("scroll", json!({ "steps": -1, "steps_right": 2 }))).await.unwrap();
    let done: Vec<String> = s.fake.done().into_iter().filter(|d| !d.contains("Move")).collect();
    let right = "input Scroll { steps: 1, sideways: true }";
    assert_eq!(
        done,
        [
            "input Button { button: Middle, down: true }",
            "input Button { button: Middle, down: false }",
            "input Scroll { steps: -1, sideways: false }",
            right,
            right,
        ]
    );
    assert_eq!(s.code("input", step("scroll", json!({}))).await, "unsupported");
    person.abort();
}

#[tokio::test]
async fn rows_that_end_in_empty_cells_stay_rows_in_a_spreadsheet() {
    let s = setup().await;
    let person = s.person(&[QuestionKind::Control, QuestionKind::Borrow]);
    let typed = |text: &str| {
        json!({ "item": "w1", "do": "type", "text": text, "why": "x", "effect": "none", "harmless": "it fills cells" })
    };
    let keys = |s: &Setup, from: usize| -> Vec<String> {
        s.fake.done()[from..]
            .iter()
            .filter(|d| !d.contains("down: false"))
            .map(|d| d.trim_start_matches("input ").trim_end_matches(", down: true }").replace("Key { key: ", ""))
            .collect()
    };

    // Anywhere else the text is typed as it is, and no picture is taken unasked.
    let plain = s.call("input", typed("a\t\n\nb")).await.unwrap();
    assert_eq!(keys(&s, 0), [r#"Text("a")"#, "Tab", "Enter", "Enter", r#"Text("b")"#]);
    assert!(plain.blobs.is_empty() && plain.result.get("active_cell").is_none(), "{}", plain.result);

    // Google Sheets: the name box, and cells that are only a picture.
    let mut name_box = s.fake.state().nodes[&1][0].clone();
    (name_box.control.id, name_box.control.role, name_box.control.name) = (77, "edit".into(), String::new());
    name_box.value = Some("E26".into());
    s.fake.state().nodes.get_mut(&1).unwrap().push(name_box);
    let from = s.fake.done().len();
    let sheet = s.call("input", typed("Budget\t\t\nMonth\t\tMay\n\t\n\nTip\t")).await.unwrap();
    assert_eq!(
        keys(&s, from),
        [r#"Text("Budget")"#, "Enter", r#"Text("Month")"#, "Tab", "Tab", r#"Text("May")"#, "Enter", "Down", "Down", r#"Text("Tip")"#, "Tab"]
    );
    assert_eq!(sheet.result["active_cell"], "E26");
    assert!(sheet.blobs.len() == 1 && sheet.blobs[0].see, "the agent sees how the table came out");

    // One value needs no picture, but the agent is still told where it is.
    let one = s.call("input", typed("500")).await.unwrap();
    assert!(one.blobs.is_empty() && one.result["active_cell"] == "E26", "{}", one.result);
    person.abort();
}
