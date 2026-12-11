use super::*;
use crate::questions::model::QuestionAnswer;
use crate::schema::{AppOrigin, RequestSender, VizierAttachment, VizierAttachmentContent};

fn from(user_id: &str, content: VizierRequestContent) -> VizierRequest {
    VizierRequest {
        sender: Some(RequestSender { user_id: user_id.into(), limited: false }),
        content,
        ..Default::default()
    }
}

fn chat(user_id: &str) -> VizierRequest {
    from(user_id, VizierRequestContent::Chat("hi".into()))
}

fn answer(set_id: &str) -> QuestionAnswer {
    QuestionAnswer { set_id: set_id.into(), text: String::new(), answers: vec![], answerer: None, declined: false }
}

fn audio() -> VizierAttachment {
    VizierAttachment { filename: "v.ogg".into(), content: VizierAttachmentContent::Bytes(vec![1]) }
}

#[test]
fn the_default_is_nobody() {
    assert_eq!(Asker::default().person(), Err(NoAsker::Nobody));
}

#[test]
fn a_persons_own_message_names_them() {
    for content in [
        VizierRequestContent::Chat("hi".into()),
        VizierRequestContent::AudioChat(audio(), None),
        VizierRequestContent::QuestionAnswer(answer("set-1")),
    ] {
        assert_eq!(Asker::from_request(&from("ana", content)).person(), Ok("ana".into()));
    }
}

/// Even with a sender on it, work nobody asked for directly has no asker.
#[test]
fn every_other_kind_of_request_names_nobody() {
    for content in [
        VizierRequestContent::Prompt("x".into()),
        VizierRequestContent::SilentRead("x".into()),
        VizierRequestContent::Unattended("x".into()),
        VizierRequestContent::Command("x".into()),
        VizierRequestContent::AudioPrompt(audio(), None),
        VizierRequestContent::BackgroundReport(serde_json::json!({})),
        VizierRequestContent::DetachedDelivery("x".into()),
        VizierRequestContent::Woken("x".into()),
    ] {
        assert_eq!(Asker::from_request(&from("ana", content.clone())).person(), Err(NoAsker::Nobody), "{content:?}");
    }
}

#[test]
fn a_sender_that_is_missing_unlinked_limited_or_an_apps_page_is_refused_by_name() {
    let nobody = VizierRequest { sender: None, ..chat("ana") };
    assert_eq!(Asker::from_request(&nobody).person(), Err(NoAsker::Nobody));

    let unlinked = VizierRequest { verified: Some(false), ..nobody };
    assert_eq!(Asker::from_request(&unlinked).person(), Err(NoAsker::NotLinked));

    let limited = VizierRequest {
        sender: Some(RequestSender { user_id: "ana".into(), limited: true }),
        ..chat("ana")
    };
    assert_eq!(Asker::from_request(&limited).person(), Err(NoAsker::Limited));

    let page = VizierRequest {
        app_origin: Some(AppOrigin { app_id: "notes".into(), version: 1 }),
        ..chat("ana")
    };
    assert_eq!(Asker::from_request(&page).person(), Err(NoAsker::Nobody));
}

#[test]
fn another_message_of_the_same_person_changes_nothing() {
    let asker = Asker::from_request(&chat("ana"));
    asker.read_mid_turn(&chat("ana"));
    asker.read_mid_turn(&VizierRequest {
        content: VizierRequestContent::DetachedDelivery("done".into()),
        ..Default::default()
    });
    assert_eq!(asker.person(), Ok("ana".into()));
}

#[test]
fn a_second_person_ends_it_for_the_rest_of_the_turn() {
    let unlinked = VizierRequest { sender: None, verified: Some(false), ..chat("ana") };
    for second in [chat("ben"), unlinked] {
        let asker = Asker::from_request(&chat("ana"));
        let held_by_a_tool = asker.clone();
        asker.read_mid_turn(&second);
        asker.read_mid_turn(&chat("ana"));
        assert_eq!(held_by_a_tool.person(), Err(NoAsker::Several));
    }
}

#[test]
fn a_message_read_mid_turn_never_supplies_a_missing_asker() {
    let asker = Asker::default();
    asker.read_mid_turn(&chat("ana"));
    assert_eq!(asker.person(), Err(NoAsker::Nobody));
}

#[test]
fn an_answer_is_remembered_with_who_gave_it() {
    let asker = Asker::from_request(&from("ana", VizierRequestContent::QuestionAnswer(answer("set-1"))));
    assert_eq!(asker.answered("set-1"), Some("ana".into()));
    assert_eq!(asker.answered("set-2"), None);
}
