//! An agent whose speech runs in people's own desktop app: what the server takes from a device,
//! what it hands to one, and what it refuses from every other client.
//!
//! The test is the agent and the device. Nothing answers for a worker, so a sentence sent to one
//! to be recognised would never arrive.

use std::time::Duration;

use serde_json::{Value, json};
use vizier_core::{
    auth::{AuthMethod, Principal},
    config::{LocalSpeech, VizierConfig},
    live_voice::{CHUNK_BYTES, wav_header},
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{
        AgentConfig, SessionHistoryContent, VizierRequestContent, VizierResponse, VizierResponseContent,
        VizierSession, WEBUI_CHANNEL_ID, usage::UsageKind,
    },
    service::Services,
    storage::{
        agent::AgentStorage,
        history::HistoryStorage,
        usage::{UsageEventRow, UsageQuery, UsageStorage},
        user::UserStorage,
    },
    transport::{Inbox, ResponseSender},
};
use vizier_http::topic::TopicConnection;

const DEVICE: &str = r#"{ "hears": true, "speaks": true }"#;

struct Desk {
    topic: TopicConnection,
    frames: flume::Receiver<Value>,
    inbox: Inbox,
    runtime: VizierRuntime,
    who: Principal,
    session: VizierSession,
    _dir: tempfile::TempDir,
}

fn agent(stt: &str, tts: &str) -> AgentConfig {
    serde_json::from_value(json!({
        "name": "ada", "owner_id": null, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {
            "timeout": "30s",
            "stt": { "enabled": true, "settings": { "provider": stt } },
            "tts": { "enabled": true, "settings": { "provider": tts } }
        },
        "silent_read_initiative_chance": 0.0, "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap()
}

/// Olive's socket on her conversation with an agent that uses Whisper and Kokoro.
async fn desk() -> Desk {
    desk_with(agent("whisper", "kokoro"), false).await
}

async fn desk_with(agent: AgentConfig, scoped: bool) -> Desk {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.catalogue.refresh = false;
    config.local_speech = LocalSpeech::Device;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let deps = runtime.deps().clone();
    deps.storage.create_agent("ada", &agent).await.unwrap();
    let inbox = deps.transport.register_agent("ada".into()).await;
    let role = deps.storage.create_role("system", vec![], true).await.unwrap();
    let user = deps.storage.create_user("olive", "", &role.role_id).await.unwrap();
    let services = Services::new(deps.clone());
    let mut who = services.resolve(&user.user_id, AuthMethod::Desktop).await.unwrap();
    if scoped {
        let (key, _) =
            vizier_core::service::api_keys::create_scoped(&services, &who, "phone", None, None).await.unwrap();
        let method = AuthMethod::ApiKey { scoped: true, key_id: Some(key.id), expires_at: None };
        who = services.resolve(&user.user_id, method).await.unwrap();
    }
    let (topic, frames) = open(&runtime, &who, "t-1").await;
    let session = VizierSession(
        "ada".into(),
        vizier_core::schema::VizierChannelId::from_web("olive", WEBUI_CHANNEL_ID),
        Some("t-1".into()),
    );
    Desk { topic, frames, inbox, runtime, who, session, _dir: dir }
}

async fn open(runtime: &VizierRuntime, who: &Principal, topic: &str) -> (TopicConnection, flume::Receiver<Value>) {
    let (out, frames) = flume::unbounded();
    let limits = vizier_http::api::v1::agents::channel::ClientLimits::standard();
    let mut topic = TopicConnection::open_on(runtime.deps(), limits, who, "ada", WEBUI_CHANNEL_ID, topic, out)
        .await
        .unwrap();
    tokio::spawn(topic.outbound().unwrap().run());
    (topic, frames)
}

/// The first frame `wanted` accepts, whatever comes before it.
async fn until(frames: &flume::Receiver<Value>, wanted: impl Fn(&Value) -> bool) -> Value {
    let mut seen = vec![];
    let found = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let frame = frames.recv_async().await.unwrap();
            if wanted(&frame) {
                return frame;
            }
            seen.push(frame.to_string());
        }
    })
    .await;
    found.unwrap_or_else(|_| panic!("the frame never came; these did: {seen:#?}"))
}

impl Desk {
    async fn send(&self, frame: Value) {
        self.topic.handle_inbound(frame).await;
    }

    async fn call(&self) {
        let device: Value = serde_json::from_str(DEVICE).unwrap();
        self.send(json!({ "live_voice_start": { "device": device } })).await;
        assert_eq!(self.live("state").await["state"], "listening");
    }

    /// The next live voice frame of this type.
    async fn live(&self, kind: &str) -> Value {
        until(&self.frames, |f| f["live_voice"]["type"] == kind).await["live_voice"].clone()
    }

    async fn audio(&self, id: &str, chunks: usize) {
        use base64::Engine as _;
        let chunk = base64::engine::general_purpose::STANDARD.encode(vec![0u8; CHUNK_BYTES]);
        for seq in 0..chunks {
            self.send(json!({ "live_voice_audio": { "utterance_id": id, "seq": seq, "base64": chunk } })).await;
        }
    }

    async fn sentence(&self, id: &str) {
        self.send(json!({ "live_voice_speech_start": { "utterance_id": id } })).await;
        self.audio(id, 5).await;
        self.send(json!({ "live_voice_utterance_end": { "utterance_id": id } })).await;
    }

    async fn words(&self, id: &str, text: &str) {
        self.send(json!({ "live_voice_utterance_text": { "utterance_id": id, "text": text } })).await;
    }

    /// The words the agent is sent next, and where it answers them.
    async fn received(&self) -> (String, ResponseSender) {
        let got = tokio::time::timeout(Duration::from_secs(10), self.inbox.recv_request()).await;
        let envelope = got.expect("the message reaches the agent").expect("the inbox is open");
        match envelope.request.content {
            VizierRequestContent::AudioChat(_, Some(text)) => (text, envelope.response_tx.expect("an answer is awaited")),
            other => panic!("not a voice message with its words: {other:?}"),
        }
    }

    async fn nothing_received(&self) {
        let quiet = tokio::time::timeout(Duration::from_millis(200), self.inbox.recv_request()).await;
        assert!(quiet.is_err(), "nothing was sent to the agent");
    }

    /// The agent's answer, saved as its worker saves one.
    async fn answer(&self, text: &str) -> VizierResponse {
        let mut response = VizierResponse {
            timestamp: vizier_core::time::now(),
            content: VizierResponseContent::Message { content: text.into(), stats: None },
            ..Default::default()
        };
        let uid = self
            .runtime
            .deps()
            .storage
            .save_session_history(self.session.clone(), SessionHistoryContent::Response(response.clone()))
            .await
            .unwrap();
        response.history_uid = Some(uid);
        response
    }

    /// The upload is the person's, as if they had sent it.
    async fn owned(&self, file_id: &str) {
        use vizier_core::storage::upload::UploadStorage;
        self.runtime.deps().storage.set_upload_owner(file_id, &self.who.user_id).await.unwrap();
    }

    async fn recording(&self, samples: usize) -> Value {
        let mut wav = wav_header(samples).to_vec();
        wav.resize(44 + samples * 2, 0);
        let file = self.runtime.deps().file_manager.upload("voice.wav", wav).await.unwrap();
        self.owned(&file.id).await;
        json!({ "filename": "voice.wav", "content": { "local": file.url } })
    }

    async fn voice_message(&self, words: Value) -> Value {
        let recording = self.recording(8_000).await;
        self.send(json!({
            "timestamp": "2026-12-26T10:00:00Z", "user": "x", "metadata": null,
            "content": { "audio_chat": [recording, words] }, "expect_audio_reply": true,
        }))
        .await;
        recording
    }

    /// The conversation's usage rows, once there are `count`.
    async fn usage(&self, count: u64) -> Vec<UsageEventRow> {
        let query = UsageQuery {
            agent_id: "ada".into(),
            start: vizier_core::time::now() - chrono::Duration::hours(1),
            end: vizier_core::time::now() + chrono::Duration::hours(1),
            activity: None,
            kind: None,
            conversation: Some((self.session.1.to_slug(), Some("t-1".into()))),
        };
        for _ in 0..100 {
            let found = self.runtime.deps().storage.conversation_usage(&query, 10).await.unwrap();
            if found.total >= count {
                assert_eq!(found.total, count);
                return found.rows;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("no {count} usage rows");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_device_s_words_become_the_voice_message() {
    let desk = desk().await;
    desk.call().await;
    desk.sentence("u-1").await;
    desk.words("u-1", "what is the time").await;
    assert_eq!(desk.live("heard").await["utterance_id"], "u-1", "drawn before its words are known");
    assert_eq!(desk.live("transcript").await["text"], "what is the time");
    let (text, working) = desk.received().await;
    assert_eq!(text, "what is the time");

    // Said while the agent works, out of order, and one the device could not make out.
    for id in ["u-2", "u-3", "u-4", "u-5"] {
        desk.sentence(id).await;
    }
    desk.words("u-9", "nobody said this").await;
    desk.words("u-5", "third").await;
    desk.words("u-3", "").await;
    desk.send(json!({ "live_voice_utterance_text": { "utterance_id": "u-4", "error": "crashed" } })).await;
    desk.nothing_received().await;
    desk.words("u-2", "second").await;
    assert_eq!(desk.received().await.0, "second");
    assert_eq!(desk.received().await.0, "third");
    assert_eq!(desk.live("error").await["kind"], "unintelligible");
    assert_eq!(desk.live("error").await["kind"], "provider_failed");
    drop(working);

    let rows = desk.usage(3).await;
    for row in rows {
        assert_eq!((row.event.kind, row.event.units.audio_ms), (UsageKind::Transcription, 500));
        assert!(row.event.local, "a price must never apply to it");
        assert_eq!(row.event.variant.as_deref(), Some("on_device"));
        assert_eq!((row.event.provider.as_str(), row.event.model.as_str()), ("whisper", "ggml-small"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn hanging_up_still_sends_what_the_device_was_recognising() {
    let desk = desk().await;
    desk.call().await;
    desk.sentence("u-1").await;
    desk.send(json!({ "live_voice_stop": null })).await;
    desk.words("u-1", "and thank you").await;
    let got = tokio::time::timeout(Duration::from_secs(10), desk.inbox.recv_request()).await.unwrap().unwrap();
    assert!(matches!(got.request.content, VizierRequestContent::AudioChat(_, Some(text)) if text == "and thank you"));
    assert!(!got.request.spoken, "its answer is text");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sentence_past_the_length_limit_is_heard_without_its_end() {
    let mut long = agent("whisper", "kokoro");
    long.tools.live_voice.settings.max_utterance_seconds = 1;
    let desk = desk_with(long, false).await;
    desk.call().await;
    desk.send(json!({ "live_voice_speech_start": { "utterance_id": "u-1" } })).await;
    desk.audio("u-1", 10).await;
    assert_eq!(desk.live("heard").await["utterance_id"], "u-1");
    desk.words("u-1", "a long story").await;
    assert_eq!(desk.received().await.0, "a long story");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_cannot_hear_gets_no_call() {
    for scoped in [false, true] {
        let desk = desk_with(agent("whisper", "kokoro"), scoped).await;
        desk.send(json!({ "live_voice_start": {} })).await;
        assert_eq!(desk.live("error").await["kind"], "on_device_only");
        assert!(desk.runtime.deps().live_voice.is_empty(), "nothing is left behind");
    }
    // Hosted speech needs nothing of the client.
    let desk = desk_with(agent("dummyplug", "dummyplug"), false).await;
    desk.send(json!({ "live_voice_start": {} })).await;
    assert_eq!(desk.live("state").await["state"], "listening");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_message_brings_its_words() {
    let desk = desk().await;
    desk.voice_message(Value::Null).await;
    let refused = until(&desk.frames, |f| f.get("client_error").is_some()).await;
    assert_eq!(refused["client_error"]["code"], "speech_on_device");
    assert_eq!(refused["client_error"]["request_timestamp"], "2026-12-26T10:00:00Z");
    desk.nothing_received().await;

    desk.voice_message(json!("book a table")).await;
    assert_eq!(desk.received().await.0, "book a table");
    let row = &desk.usage(1).await[0];
    assert_eq!((row.event.units.audio_ms, row.event.local), (500, true));
}

const REPLY: &str = "This opening sentence is deliberately long enough to be spoken as a segment of its own. \
                     And this second sentence is the one that ends the reply.";

#[tokio::test(flavor = "multi_thread")]
async fn the_device_reads_the_reply_and_its_recording_is_kept() {
    let desk = desk().await;
    let (_other_tab, other) = open(&desk.runtime, &desk.who, "t-1").await;
    desk.call().await;
    assert_eq!(desk.live("replies").await["available"], true);
    desk.sentence("u-1").await;
    desk.words("u-1", "tell me").await;
    let (_, agent) = desk.received().await;
    let reply = desk.answer(REPLY).await;
    let uid = reply.history_uid.clone().unwrap();
    agent.send_async(reply).await.unwrap();

    let mut said = vec![];
    loop {
        let say = until(&desk.frames, |f| f.get("live_voice_say").is_some()).await["live_voice_say"].clone();
        assert_eq!(say["history_uid"], uid.as_str());
        said.push(say["text"].as_str().unwrap().to_string());
        assert_eq!(say["seq"], said.len() - 1);
        if say["final"] == true {
            break;
        }
    }
    assert!(said.len() > 1, "{said:?}");
    assert_eq!(said.join(" "), REPLY);
    until(&other, |f| f["live_voice"]["type"] == "state" && f["live_voice"]["state"] == "listening").await;
    assert!(!other.drain().any(|f| f.get("live_voice_say").is_some()), "only the call's own socket speaks");

    // What was heard is kept once, and every tab gets its player.
    let recording = desk.recording(16_000).await;
    let kept = json!({ "reply_audio": {
        "history_uid": uid, "filename": "reply.wav", "url": recording["content"]["local"],
    } });
    desk.send(kept.clone()).await;
    let entry = until(&other, |f| f.get("history_entry").is_some()).await;
    assert!(entry.to_string().contains("audio_reply"), "{entry}");
    desk.send(kept).await;
    refused(&desk).await;
    let rows = desk.usage(2).await;
    let speech = rows.iter().find(|row| row.event.kind == UsageKind::Speech).expect("a speech row");
    assert_eq!((speech.event.units.audio_ms, speech.event.local), (1_000, true));
    assert_eq!(speech.event.units.characters, REPLY.chars().count() as u64);
    assert_eq!(speech.event.variant.as_deref(), Some("on_device"));
}

async fn refused(desk: &Desk) {
    let error = until(&desk.frames, |f| f.get("client_error").is_some()).await;
    assert_eq!(error["client_error"]["code"], "reply_audio_refused", "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reply_s_recording_is_refused_when_it_does_not_belong() {
    let desk = desk().await;
    let uid = desk.answer("Here you are.").await.history_uid.unwrap();
    let url = desk.recording(16_000).await["content"]["local"].clone();
    let text = desk.runtime.deps().file_manager.upload("notes.txt", b"not sound".to_vec()).await.unwrap();
    desk.owned(&text.id).await;
    let deps = desk.runtime.deps();
    let question = deps
        .storage
        .save_session_history(desk.session.clone(), SessionHistoryContent::Request(Default::default()))
        .await
        .unwrap();
    let mut elsewhere = desk.session.clone();
    elsewhere.2 = Some("t-2".into());
    let other = SessionHistoryContent::Response(VizierResponse {
        content: VizierResponseContent::Message { content: "Elsewhere.".into(), stats: None },
        ..Default::default()
    });
    let other = deps.storage.save_session_history(elsewhere, other).await.unwrap();

    for (uid, url) in [
        (uid.as_str(), json!("https://example.com/voice.wav")),
        (uid.as_str(), json!("/files/nothing-here")),
        (uid.as_str(), json!(text.url)),
        (question.as_str(), url.clone()),
        (other.as_str(), url.clone()),
        ("no-such-message", url.clone()),
    ] {
        desk.send(json!({ "reply_audio": { "history_uid": uid, "filename": "a.wav", "url": url } })).await;
        refused(&desk).await;
    }
    desk.send(json!({ "reply_audio": {} })).await;
    refused(&desk).await;

    // A voice that runs on the server keeps its own recordings.
    let hosted = desk_with(agent("whisper", "dummyplug"), false).await;
    let uid = hosted.answer("Here you are.").await.history_uid.unwrap();
    let url = hosted.recording(16_000).await["content"]["local"].clone();
    hosted.send(json!({ "reply_audio": { "history_uid": uid, "filename": "a.wav", "url": url } })).await;
    refused(&hosted).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_interruption_and_a_missing_voice_leave_the_text() {
    let desk = desk().await;
    desk.send(json!({ "live_voice_start": { "device": { "hears": true } } })).await;
    assert_eq!(desk.live("replies").await["available"], false, "this computer has no voice yet");
    desk.sentence("u-1").await;
    desk.words("u-1", "tell me").await;
    let (_, agent) = desk.received().await;
    agent.send_async(desk.answer(REPLY).await).await.unwrap();
    until(&desk.frames, |f| f.to_string().contains("This opening sentence")).await;

    // The voice arrives during the call, which is told by starting again on the same socket.
    desk.call().await;
    assert_eq!(desk.live("replies").await["available"], true);
    let before = desk.runtime.deps().live_voice.get(&desk.session).unwrap().generation();
    desk.sentence("u-2").await;
    assert!(desk.live("state").await["generation"].as_u64().unwrap() > before, "anything older is stale");
    assert!(!desk.frames.drain().any(|f| f.get("live_voice_say").is_some()));
}

#[tokio::test(flavor = "multi_thread")]
async fn clients_are_told_where_speech_runs() {
    let desk = desk().await;
    let services = Services::new(desk.runtime.deps().clone());
    let detail = vizier_core::service::agents::detail(&services, &desk.who, "ada").await.unwrap();
    let detail = serde_json::to_value(detail).unwrap();
    assert_eq!(detail["live_voice"], false, "not from any client");
    assert_eq!(
        detail["speech"],
        json!({
            "hears": { "runs": "device", "model": "ggml-small" },
            "speaks": { "runs": "device", "model": "Kokoro-82M", "voice": "af", "speed": 1.0 }
        })
    );
}
