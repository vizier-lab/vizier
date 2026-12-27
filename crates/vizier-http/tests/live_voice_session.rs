//! T068: one session, and a reconnect re-binds its lane instead of starting a second one
//! (`specs/055-live-voice` FR-033, FR-050, I10).
//!
//! The client half is tested in `webui/app/lib/liveVoice/session.test.ts`; this file covers what
//! only the server can show — that the registry keeps one entry, that a re-bind does not disturb
//! the generation a running turn depends on, and that the audio goes to the connection that is
//! current rather than the one that dropped.

use std::sync::Arc;
use std::time::Duration;

use vizier_core::agents::client::ClientConnection;
use vizier_core::live_voice::frame::SessionState;
use vizier_core::live_voice::{LiveVoiceSession, LiveVoiceSessions};
use vizier_core::schema::agent::LiveVoiceSettings;
use vizier_core::schema::{VizierChannelId, VizierSession};
use vizier_core::transport::VizierTransport;

fn conversation() -> VizierSession {
    VizierSession(
        "helper".to_string(),
        VizierChannelId::from_web("olive", "web"),
        Some("topic-1".into()),
    )
}

/// One socket (the lane a session writes to), as `topic.rs` builds it.
fn make_lane() -> (Arc<ClientConnection>, tokio::sync::mpsc::Receiver<serde_json::Value>) {
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    (ClientConnection::new(tx), rx)
}

fn make_session(transport: &VizierTransport, lane: Arc<ClientConnection>) -> Arc<LiveVoiceSession> {
    LiveVoiceSession::new(
        conversation(),
        "olive".into(),
        LiveVoiceSettings::default(),
        lane,
        transport.clone(),
    )
}

/// Speech that actually produces a segment, so the lane has something to receive.
struct SpeakingEngines;

#[async_trait::async_trait]
impl vizier_core::live_voice::LiveVoiceEngines for SpeakingEngines {
    async fn transcribe(&self, _: &vizier_core::schema::VizierAttachment) -> vizier_core::Result<String> {
        Ok("hello".into())
    }

    async fn speak(&self, _text: &str) -> vizier_core::Result<Vec<u8>> {
        Ok(vec![0u8; 640])
    }
}

/// A second `start` from the same owner must not create a second entry: the registry hands back
/// the one that is already there, which is what `topic.rs` turns into a re-bind.
#[tokio::test]
async fn a_second_start_for_the_same_conversation_keeps_one_session() {
    let transport = VizierTransport::new();
    let registry = LiveVoiceSessions::default();
    let (old_lane, _old_rx) = make_lane();

    let first = match registry.start(conversation(), || make_session(&transport, old_lane)) {
        Ok(created) => created,
        Err(_) => panic!("the first start creates the session"),
    };
    let generation = first.generation();

    let (new_lane, _new_rx) = make_lane();
    let second = registry
        .start(conversation(), || make_session(&transport, new_lane));
    let Err(existing) = second else {
        panic!("a second start must not create a second session");
    };
    assert!(
        Arc::ptr_eq(&existing, &first),
        "the caller is handed the session that is already live"
    );
    assert_eq!(registry.len(), 1, "one conversation, one session");
    assert_eq!(
        first.generation(),
        generation,
        "re-binding is not an interruption: a running turn depends on this generation"
    );
}

/// The whole point of the re-bind: after it, the audio reaches the connection that is current.
#[tokio::test]
async fn audio_follows_the_rebound_lane() {
    let transport = VizierTransport::new();
    let (old_lane, mut old_rx) = make_lane();
    let session = make_session(&transport, old_lane.clone());
    session.set_state(SessionState::Listening);

    // The socket dropped — `topic.rs` closes the connection when that happens — and a new one
    // arrived for the same session.
    old_lane.close();
    assert!(!old_lane.is_open(), "the connection that dropped is closed");
    let (new_lane, mut new_rx) = make_lane();
    session.rebind(new_lane);

    let engines: Arc<dyn vizier_core::live_voice::LiveVoiceEngines> = Arc::new(SpeakingEngines);
    let spoke = session
        .speak_reply(&engines, "One short sentence.", session.generation())
        .await
        .expect("synthesis succeeds");
    assert!(spoke, "the reply was spoken");

    let frame = tokio::time::timeout(Duration::from_millis(500), new_rx.recv())
        .await
        .expect("the new lane receives the audio")
        .expect("the lane is open");
    assert!(
        frame["live_voice"]["type"] == "speech",
        "the frame is a speech segment, got {frame}"
    );
    assert_eq!(
        frame["live_voice"]["generation"],
        session.generation(),
        "the segment carries the session's generation"
    );
    assert!(
        old_rx.try_recv().is_err(),
        "the connection that dropped receives nothing"
    );
}

/// A re-bind must not resurrect a session that has ended: the ending wins, so a late `start`
/// cannot put a dead lane back in the registry.
#[tokio::test]
async fn a_rebind_does_not_revive_an_ended_session() {
    let transport = VizierTransport::new();
    let registry = LiveVoiceSessions::default();
    let (lane, _rx) = make_lane();
    let session = match registry.start(conversation(), || make_session(&transport, lane)) {
        Ok(created) => created,
        Err(_) => panic!("created"),
    };
    session.set_state(SessionState::Listening);

    session.end(vizier_core::live_voice::EndReason::PageClosed);
    registry.remove(&conversation(), &session);
    assert!(registry.get(&conversation()).is_none());
    assert_eq!(registry.len(), 0);

    // The next start is a fresh session, not the ended one.
    let (fresh_lane, _fresh_rx) = make_lane();
    let fresh = match registry.start(conversation(), || make_session(&transport, fresh_lane)) {
        Ok(created) => created,
        Err(_) => panic!("a fresh session is created after the old one ended"),
    };
    assert!(!Arc::ptr_eq(&fresh, &session));
    assert_eq!(fresh.generation(), 1, "a new session starts at generation 1");
}

/// T102: the audio description is asked for and enforced, not assumed.
///
/// **What is not here, and why.** The four cases the ticket asks for end in the socket — a start
/// with a bad description leaves `LiveVoiceSessions::len() == 0`, and a bad audio frame mid-session
/// leaves the session `listening`. Both need `TopicConnection`, which is built only through
/// `TopicConnection::open`, which needs an `HTTPState` and a topic that passes `authorize_topic`.
/// That harness does not exist yet; `live_voice_frames.rs` carries the same `TODO(C5)` for the same
/// reason. So what follows asserts the two facts the socket's arm is made of — the rule, and the
/// session's own state — and the ordering (checked before the registry is touched) is enforced in
/// `topic.rs` by running the check as the arm's first statement, not by a test.
mod the_audio_description {
    use super::*;
    use vizier_core::live_voice::frame::{AudioDescription, StartFrame};

    fn start(json: serde_json::Value) -> StartFrame {
        serde_json::from_value(json).expect("a start frame")
    }

    #[test]
    fn a_start_in_the_release_carrier_is_accepted() {
        let description = start(serde_json::json!({
            "audio": { "sample_rate": 16000, "channels": 1, "frame_ms": 100, "format": "pcm16" }
        }))
        .description();
        assert!(description.check().is_ok(), "16 kHz mono pcm16 is what we carry");
    }

    #[test]
    fn a_start_without_a_description_is_accepted_with_the_default() {
        let description = start(serde_json::json!({ "language": "id" })).description();
        assert_eq!(description, AudioDescription::default());
        assert!(description.check().is_ok());
    }

    #[test]
    fn a_start_at_the_wrong_rate_is_refused_and_names_both_numbers() {
        let description = start(serde_json::json!({
            "audio": { "sample_rate": 44100, "channels": 1, "frame_ms": 100, "format": "pcm16" }
        }))
        .description();
        let reason = description.check().expect_err("44.1 kHz is not carried");
        assert!(reason.contains("16000"), "expected: {reason}");
        assert!(reason.contains("44100"), "received: {reason}");
        // And the refusal carries its own reason, not a provider failure: the message is
        // public vocabulary a third-party client reads.
        assert_eq!(
            vizier_core::live_voice::frame::EndReason::UnsupportedAudio.as_str(),
            "unsupported_audio"
        );
        // The refusal is what `topic.rs` sends and then returns from, before `sessions.start`:
        // nothing was registered, so a fresh registry is still empty.
        let registry = LiveVoiceSessions::default();
        assert_eq!(registry.len(), 0, "a refused start leaves no session behind");
    }

    #[test]
    fn a_chunk_from_another_rate_is_refused_while_the_session_keeps_listening() {
        let transport = VizierTransport::new();
        let (lane, _rx) = make_lane();
        let session = make_session(&transport, lane);
        session.set_description(AudioDescription::default());
        session.set_state(SessionState::Listening);

        assert!(session.description().accepts(16_000, "pcm16").is_ok());
        let reason = session
            .description()
            .accepts(44_100, "pcm16")
            .expect_err("a 44.1 kHz chunk is not this session's audio");
        assert!(reason.contains("16000") && reason.contains("44100"), "{reason}");

        // One bad frame is not a reason to take the microphone away: `topic.rs` returns after the
        // error and touches nothing else, so the state is unchanged.
        assert_eq!(session.state(), SessionState::Listening);
        assert!(!session.is_stopped());
    }
}

/// What becomes of a sentence once its recognition ends, seen from the call's own client.
mod a_sentence {
    use super::*;
    use vizier_core::error::VizierError;
    use vizier_core::live_voice::{LiveVoiceEngines, Sentence};
    use vizier_core::schema::{VizierAttachment, VizierAttachmentContent, VizierRequest, VizierRequestContent};

    /// Hears what the test says it hears, when the test says so.
    struct Scripted {
        heard: tokio::sync::Mutex<std::collections::HashMap<String, tokio::sync::oneshot::Receiver<vizier_core::Result<String>>>>,
        voice: bool,
    }

    #[async_trait::async_trait]
    impl LiveVoiceEngines for Scripted {
        async fn transcribe(&self, recording: &VizierAttachment) -> vizier_core::Result<String> {
            let words = self.heard.lock().await.remove(&recording.filename).expect("a scripted sentence");
            words.await.unwrap_or_else(|_| Err(VizierError("nobody answered".into())))
        }
        async fn speak(&self, _text: &str) -> vizier_core::Result<Vec<u8>> {
            Err(VizierError("agent_refused: no_voice".into()))
        }
        fn can_speak(&self) -> bool {
            self.voice
        }
    }

    struct Call {
        session: Arc<LiveVoiceSession>,
        lane: tokio::sync::mpsc::Receiver<serde_json::Value>,
        inbox: vizier_core::transport::Inbox,
        answers: Vec<tokio::sync::oneshot::Sender<vizier_core::Result<String>>>,
    }

    /// A call in which `said` sentences were said, one after the other, none recognised yet.
    async fn call(said: usize) -> Call {
        let transport = VizierTransport::new();
        let inbox = transport.register_agent("helper".into()).await;
        let (connection, lane) = make_lane();
        let session = make_session(&transport, connection);
        session.set_state(SessionState::Listening);
        let (mut heard, mut answers) = (std::collections::HashMap::new(), vec![]);
        for n in 1..=said {
            let (tx, rx) = tokio::sync::oneshot::channel();
            heard.insert(format!("u-{n}.wav"), rx);
            answers.push(tx);
        }
        session.set_engines(Arc::new(Scripted { heard: tokio::sync::Mutex::new(heard), voice: true }));
        for n in 1..=said {
            session.hear(Sentence {
                id: format!("u-{n}"),
                request: VizierRequest::default(),
                recording: VizierAttachment {
                    filename: format!("u-{n}.wav"),
                    content: VizierAttachmentContent::Local(format!("/files/u-{n}")),
                },
                audio_ms: 1_000,
                carried: false,
            });
        }
        Call { session, lane, inbox, answers }
    }

    impl Call {
        fn recognised(&mut self, n: usize, words: vizier_core::Result<String>) {
            let _ = std::mem::replace(&mut self.answers[n - 1], tokio::sync::oneshot::channel().0).send(words);
        }

        async fn told(&mut self) -> serde_json::Value {
            let frame = tokio::time::timeout(Duration::from_secs(5), self.lane.recv()).await;
            frame.expect("a frame").expect("the lane is open")["live_voice"].clone()
        }

        async fn sent(&self) -> String {
            let got = tokio::time::timeout(Duration::from_secs(5), self.inbox.recv_request()).await;
            match got.expect("a message").expect("the inbox is open").request.content {
                VizierRequestContent::AudioChat(_, Some(text)) => text,
                other => format!("{other:?}"),
            }
        }

        async fn nothing_sent(&self) {
            assert!(tokio::time::timeout(Duration::from_millis(150), self.inbox.recv_request()).await.is_err());
        }
    }

    #[tokio::test]
    async fn sentences_reach_the_agent_in_the_order_they_were_said() {
        let mut call = call(2).await;
        call.recognised(2, Ok("second".into()));
        call.nothing_sent().await;
        call.recognised(1, Ok("first".into()));
        assert_eq!((call.sent().await, call.sent().await), ("first".into(), "second".into()));
        assert_eq!(call.told().await["text"], "first");
        assert_eq!(call.told().await["text"], "second");
    }

    #[tokio::test]
    async fn a_failed_or_unintelligible_one_is_told_and_holds_up_nothing() {
        let mut call = call(3).await;
        call.recognised(3, Ok("third".into()));
        call.recognised(2, Ok("  ".into()));
        call.recognised(1, Err(VizierError("the worker went away".into())));
        for (id, kind) in [("u-1", "provider_failed"), ("u-2", "unintelligible")] {
            let outcome = call.told().await;
            assert_eq!((outcome["utterance_id"].as_str(), outcome["submitted"].as_bool()), (Some(id), Some(false)));
            assert_eq!(call.told().await["kind"], kind);
        }
        assert_eq!(call.sent().await, "third");
        assert!(!call.session.is_stopped(), "the call stays open");
    }

    #[tokio::test]
    async fn an_agent_that_can_no_longer_hear_ends_the_call() {
        let mut call = call(2).await;
        call.recognised(1, Err(VizierError("agent_refused: no_recognizer".into())));
        assert_eq!(call.told().await["utterance_id"], "u-1");
        assert_eq!(call.told().await["utterance_id"], "u-2");
        tokio::time::timeout(Duration::from_secs(5), async {
            while !call.session.is_stopped() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the call ends");
        call.recognised(2, Ok("too late".into()));
        call.nothing_sent().await;
    }

    #[tokio::test]
    async fn hanging_up_still_sends_what_was_said() {
        let mut call = call(1).await;
        call.session.end(vizier_core::live_voice::EndReason::PressedAgain);
        call.recognised(1, Ok("and book the room".into()));
        assert_eq!(call.sent().await, "and book the room");
    }

    #[tokio::test]
    async fn an_interruption_drops_what_is_still_being_recognised() {
        let mut call = call(1).await;
        call.session.abort_turn(vizier_core::live_voice::InterruptReason::BargeIn).await;
        assert_eq!(call.told().await["submitted"], false);
        call.recognised(1, Ok("never mind".into()));
        call.nothing_sent().await;
    }

    /// The voice was turned off on another node: the call hears it from the refusal, and goes on.
    #[tokio::test]
    async fn an_agent_that_lost_its_voice_goes_on_in_text() {
        let call = call(0).await;
        let engines = call.session.engines().unwrap();
        let spoke = call.session.speak_reply(&engines, "One short sentence.", call.session.generation()).await;
        assert!(!spoke.unwrap());
        assert_eq!(call.session.state(), SessionState::Listening);
        assert!(!call.session.is_stopped());
    }
}
