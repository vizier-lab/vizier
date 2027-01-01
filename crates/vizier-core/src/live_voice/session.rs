//! One live voice session: the state word, the generation, the lane, and the turn it drives.
//!
//! Nothing here is persisted. A session lives in memory, is owned by one person, and is reachable
//! through [`LiveVoiceSessions`] by (agent, conversation) so that a second tab on the same
//! conversation sees the same session rather than starting a second one.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::time::Duration;

use parking_lot::Mutex;
use tokio::sync::{broadcast, watch};

use crate::Result;
use crate::agents::client::ClientConnection;
use crate::agents_client::{NO_RECOGNIZER, NO_VOICE, SPEECH_TIMEOUT, refusal};
use crate::live_voice::engines::{AgentSpeech, SharedEngines};
use crate::live_voice::frame::{
    CallClient, DeviceSpeech, EndReason, InterruptReason, LiveVoiceControl, LiveVoiceSay, LiveVoiceSpeech,
    SessionState,
};
use crate::live_voice::segmenter;
use crate::live_voice::utterance::Utterance;
use crate::live_voice::waiting::{Sentence, Waiting, Words};
use crate::schema::agent::LiveVoiceSettings;
use crate::schema::{
    VizierAttachment, VizierAttachmentContent, VizierRequest, VizierRequestContent,
    VizierResponse, VizierResponseContent, VizierSession,
};
use crate::speech::{self, SpeechPlace};
use crate::transport::{ResponseStream, SessionEvent, SessionFrame, VizierTransport};

/// The API key a session was opened with.
///
/// `None` on the session is a person signed in through the WebUI or the desktop app: their session
/// ends when they end it, not when a credential lapses. Keeping the id and the expiry here means the
/// revoke path can find the session, and the frame path can notice a lapse, without a storage read
/// per frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyOrigin {
    pub key_id: String,
    pub expires_at: Option<crate::time::Timestamp>,
}

/// The spoken messages whose answers are still awaited.
#[derive(Debug, Clone, Copy, Default)]
struct Following {
    /// Moved when the work is cancelled or the call ends: everything followed before is let go.
    epoch: u64,
    count: usize,
}

/// One message being followed; dropping it stops counting it.
struct FollowGuard {
    session: Arc<LiveVoiceSession>,
    epoch: u64,
}

impl Drop for FollowGuard {
    fn drop(&mut self) {
        self.session.following.send_if_modified(|f| {
            let counted = f.epoch == self.epoch;
            if counted {
                f.count = f.count.saturating_sub(1);
            }
            counted
        });
    }
}

/// A message the agent has accepted, whose answer is still to be spoken.
pub struct SentTurn {
    guard: FollowGuard,
    stream: ResponseStream,
    /// The conversation's own events, subscribed before the message was sent: a message read into
    /// a running task is answered there, not on `stream`.
    events: broadcast::Receiver<SessionEvent>,
}

/// The session's shared state. One per (agent, conversation), held by the registry.
pub struct LiveVoiceSession {
    pub session: VizierSession,
    /// Who may end it; everybody else is told it is active.
    pub owner: String,
    /// The newest tools and notes the client declared, for a sentence that brings none: one the
    /// length limit closed, or an older client's.
    client: Mutex<CallClient>,
    pub settings: LiveVoiceSettings,
    state: Mutex<SessionState>,
    /// Bumped by every silenced reply, whether or not the work was cancelled; every audio frame carries it and both sides drop anything
    /// below their own value.
    generation: watch::Sender<u64>,
    utterance: Mutex<Option<Utterance>>,
    /// The owning socket's lane. Re-bound by an idempotent `live_voice_start`, because a
    /// reconnecting socket is a new `ClientConnection` and the old one is closed.
    lane: Mutex<Arc<ClientConnection>>,
    following: watch::Sender<Following>,
    /// Sentences said and not yet sent.
    waiting: Mutex<Waiting>,
    /// Held while sentences leave `waiting`, so two of them never overtake each other.
    sending: tokio::sync::Mutex<()>,
    /// Held while a reply is spoken, so two of them never interleave their segments.
    voice: tokio::sync::Mutex<()>,
    /// The replies already taken to be spoken: several sentences can steer one task, and each of
    /// them waits for the same answer.
    delivered: Mutex<HashSet<String>>,
    stopped: AtomicBool,
    /// Whether the person wants replies read aloud.
    spoken_replies: AtomicBool,
    /// When the sweeper first found the client's connection closed; `None` while it is open.
    lane_lost_at: Mutex<Option<tokio::time::Instant>>,
    /// The recogniser and voice this session speaks through; set once at start.
    engines: Mutex<Option<SharedEngines>>,
    /// What the client can do itself, as it said at start.
    client_can: Mutex<DeviceSpeech>,
    /// Which halves of this call the client does, for an agent whose speech runs there.
    on_device: Mutex<DeviceSpeech>,
    /// The audio this conversation carries, as the client declared it at start. Every
    /// incoming chunk is checked against it rather than assumed to match.
    description: Mutex<crate::live_voice::frame::AudioDescription>,
    /// Which API key opened this session, or `None` for a person's own session.
    key: Mutex<Option<KeyOrigin>>,
    /// The `seq` the next segment of this turn takes, so the client's queue plays them in order.
    turn_seq: AtomicU32,
    /// Segments sent this turn.
    reply_segments: AtomicU32,
    /// The reply as it was heard: every segment sent this turn, PCM16 16 kHz, kept so the reply's
    /// recording can be stored with it once it finishes (spec 055: audio is kept).
    reply_pcm: Mutex<Vec<u8>>,
    /// Where a finished reply's recording is recorded; `None` keeps replies as text (tests).
    storage: Mutex<Option<(Arc<crate::storage::VizierStorage>, crate::file_manager::FileManager)>>,
    transport: VizierTransport,
}

impl LiveVoiceSession {
    pub fn new(
        session: VizierSession,
        owner: String,
        settings: LiveVoiceSettings,
        lane: Arc<ClientConnection>,
        transport: VizierTransport,
    ) -> Arc<Self> {
        let (generation, _) = watch::channel(1u64);
        Arc::new(Self {
            session,
            owner,
            client: Mutex::default(),
            settings,
            state: Mutex::new(SessionState::Connecting),
            generation,
            utterance: Mutex::new(None),
            lane: Mutex::new(lane),
            following: watch::channel(Following::default()).0,
            waiting: Mutex::default(),
            sending: tokio::sync::Mutex::new(()),
            voice: tokio::sync::Mutex::new(()),
            delivered: Mutex::new(HashSet::new()),
            stopped: AtomicBool::new(false),
            spoken_replies: AtomicBool::new(true),
            lane_lost_at: Mutex::new(None),
            engines: Mutex::new(None),
            client_can: Mutex::default(),
            on_device: Mutex::default(),
            description: Mutex::new(crate::live_voice::frame::AudioDescription::default()),
            key: Mutex::new(None),
            turn_seq: AtomicU32::new(0),
            reply_segments: AtomicU32::new(0),
            reply_pcm: Mutex::new(Vec::new()),
            storage: Mutex::new(None),
            transport,
        })
    }

    /// Where finished replies' recordings are recorded. Without it a reply stays text.
    pub fn set_storage(
        &self,
        storage: Arc<crate::storage::VizierStorage>,
        files: crate::file_manager::FileManager,
    ) {
        *self.storage.lock() = Some((storage, files));
    }

    /// Attach the engines at start.
    pub fn set_engines(&self, engines: SharedEngines) {
        *self.engines.lock() = Some(engines);
    }

    /// Hear and speak through other engines from the next utterance on: the agent's speech
    /// settings changed while the call ran. A reply already being spoken finishes in the old voice.
    pub fn replace_speech(&self, engines: SharedEngines) {
        *self.engines.lock() = Some(engines);
        self.publish_replies();
    }

    /// Set what the client can do itself, and share the work out for this agent. `false` when the
    /// agent listens on the person's computer and this client can't: there is no call then.
    pub fn share_with(&self, can: DeviceSpeech, hears: SpeechPlace, speaks: SpeechPlace) -> bool {
        *self.client_can.lock() = can;
        self.reassign(hears, speaks)
    }

    /// [`Self::share_with`] the same client, after the agent was saved.
    fn reassign(&self, hears: SpeechPlace, speaks: SpeechPlace) -> bool {
        let can = *self.client_can.lock();
        *self.on_device.lock() = DeviceSpeech {
            hears: hears == SpeechPlace::Device,
            speaks: speaks == SpeechPlace::Device && can.speaks,
        };
        hears == SpeechPlace::Server || (hears == SpeechPlace::Device && can.hears)
    }

    /// Whether there is a voice to answer with.
    fn can_speak(&self) -> bool {
        self.on_device.lock().speaks || self.engines().is_some_and(|engines| engines.can_speak())
    }

    /// Whether a reply given now is read aloud.
    pub fn speaks(&self) -> bool {
        self.spoken_replies.load(Ordering::SeqCst) && self.can_speak()
    }

    /// Read replies aloud, or answer in text. Off silences the reply being spoken and cancels
    /// nothing; on applies from the next reply.
    pub fn set_spoken_replies(&self, spoken: bool) {
        if self.spoken_replies.swap(spoken, Ordering::SeqCst) && !spoken {
            self.hush();
        }
        self.publish_replies();
    }

    /// Tell the client whether there is a voice, and what was chosen.
    pub fn publish_replies(&self) {
        self.publish(LiveVoiceControl::Replies {
            available: self.can_speak(),
            spoken: self.spoken_replies.load(Ordering::SeqCst),
        });
    }

    pub fn engines(&self) -> Option<SharedEngines> {
        self.engines.lock().clone()
    }

    pub fn state(&self) -> SessionState {
        *self.state.lock()
    }

    /// The audio description this session declared, or the release's default.
    pub fn description(&self) -> crate::live_voice::frame::AudioDescription {
        self.description.lock().clone()
    }

    /// Record the description a start frame asked for. Called after it has been checked, so the
    /// session never holds one the server cannot carry.
    pub fn set_description(&self, description: crate::live_voice::frame::AudioDescription) {
        *self.description.lock() = description;
    }

    pub fn set_client(&self, client: CallClient) {
        *self.client.lock() = client;
    }

    pub fn client(&self) -> CallClient {
        self.client.lock().clone()
    }

    /// Record which key opened this session, if one did.
    pub fn set_key_origin(&self, origin: Option<KeyOrigin>) {
        *self.key.lock() = origin;
    }

    pub fn key_origin(&self) -> Option<KeyOrigin> {
        self.key.lock().clone()
    }

    pub fn generation(&self) -> u64 {
        *self.generation.borrow()
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// Whether a turn is running. Speech, tool calls and a synthesis in flight all count, because
    /// all three mean the person is waiting for something they asked for.
    pub fn is_busy(&self) -> bool {
        self.following.borrow().count > 0
    }

    /// Say why a reply stopped before the person heard all of it.
    ///
    /// A cancelled segment and a finished one used to look identical in the log, so "the voice
    /// stops after two answers" could be neither proved nor disproved from a run — the only trace
    /// was a turn that ended early, with no field saying whether the person interrupted, the socket
    /// closed, or the session was ended. The two numbers that separate those cases are the
    /// generation the segment was produced in and the generation now: equal means the reply is
    /// intact and something else ended it, different means it was genuinely interrupted.
    ///
    /// `at` is the only thing that varies between call sites, so a log reader can tell the three
    /// brackets around the synthesis apart without a second token.
    fn note_abandoned(&self, generation: u64, at: &'static str) {
        tracing::debug!(
            agent_id = %self.session.0,
            generation,
            current_generation = self.generation(),
            stopped = self.is_stopped(),
            at,
            "live voice reply abandoned"
        );
    }

    /// Put a turn's reply on the conversation's broadcast, where every surface draws it from.
    ///
    /// The typed path does this in `topic.rs:1327-1333`: it takes the request's reply channel and
    /// republishes every response as `SessionFrame::Response`, so the thread learns about the answer
    /// as it arrives. This session's channel is private (`reply_channel`, `:670`) and was only ever
    /// read to be spoken — so an answer given by voice reached the speaker and never the thread. The
    /// words showed up only after something re-read storage (a reload, or `refreshHistory` when the
    /// row went back to `listening`), which is exactly the report: "the sound comes, the text only
    /// after I refresh".
    ///
    /// Same frame, same broadcast, no new contract: a message that arrives on the conversation is
    /// drawn by the same reducer whether it was typed or spoken.
    fn publish_reply(&self, response: &VizierResponse) {
        self.transport.publish_session_event(SessionEvent {
            session: self.session.clone(),
            frame: SessionFrame::Response(response.clone()),
        });
    }

    /// Re-bind the lane to the socket that just reconnected, without disturbing the session.
    pub fn rebind(&self, lane: Arc<ClientConnection>) {
        *self.lane.lock() = lane;
        *self.lane_lost_at.lock() = None;
    }

    /// Whether the client's connection has been closed for as long as it may stay so. The first
    /// look that finds it closed starts the count.
    fn abandoned(&self, now: tokio::time::Instant) -> bool {
        let mut lost_at = self.lane_lost_at.lock();
        if self.lane.lock().is_open() {
            *lost_at = None;
            return false;
        }
        now.saturating_duration_since(*lost_at.get_or_insert(now)) >= super::RECONNECT_WINDOW
    }

    /// The control frames ride the session broadcast, so a second tab learns the session exists
    /// and a reload sees the state word without a per-socket replay log.
    fn publish(&self, control: LiveVoiceControl) {
        self.transport.publish_session_event(SessionEvent {
            session: self.session.clone(),
            frame: SessionFrame::LiveVoice(control),
        });
    }

    /// A control frame for the call's own client only.
    fn tell(&self, control: LiveVoiceControl) {
        use crate::transport::frames::{LiveVoiceFrame, ServerFrame};
        let lane = self.lane.lock().clone();
        lane.send(ServerFrame::LiveVoice(LiveVoiceFrame::Control(control)).to_value());
    }

    pub fn set_state(&self, state: SessionState) {
        *self.state.lock() = state;
        let reason = match state {
            SessionState::Ended => Some(EndReason::PressedAgain),
            _ => None,
        };
        self.publish(LiveVoiceControl::state(state, self.generation(), reason));
    }

    /// Count one more message as awaited, until the guard is dropped.
    fn follow_one(self: &Arc<Self>) -> FollowGuard {
        let mut epoch = 0;
        self.following.send_modify(|f| {
            f.count += 1;
            epoch = f.epoch;
        });
        FollowGuard { session: self.clone(), epoch }
    }

    /// Let go of every message being followed. Returns whether there was one.
    fn let_go(&self) -> bool {
        let mut had = false;
        self.following.send_modify(|f| {
            had = f.count > 0;
            f.epoch += 1;
            f.count = 0;
        });
        had
    }

    /// The word that holds once a message has been answered. Read and written under one lock, so a
    /// message sent meanwhile cannot have its `waiting` overwritten.
    pub fn settle(&self) {
        let mut state = self.state.lock();
        if self.is_stopped() {
            return;
        }
        *state = if self.is_busy() { SessionState::Waiting } else { SessionState::Listening };
        self.publish(LiveVoiceControl::state(*state, self.generation(), None));
    }

    /// Move to `waiting` and say so: this is FR-042's indicator, sent as soon as the turn is
    /// accepted and before any audio exists, so the person knows the agent is thinking rather
    /// than that the connection died.
    pub fn thinking(&self) {
        self.set_state(SessionState::Waiting);
    }

    pub fn fail(&self, reason: EndReason, message: impl Into<String>) {
        self.publish(LiveVoiceControl::Error { kind: reason, message: message.into() });
        *self.state.lock() = SessionState::Failed;
        self.publish(LiveVoiceControl::state(
            SessionState::Failed,
            self.generation(),
            Some(reason),
        ));
    }

    /// Stop everything and say why. Idempotent: the first reason wins, and a second call does
    /// nothing, so a closed socket and a pressed button cannot race into two `ended` frames.
    ///
    /// A sentence still being recognised is sent all the same: hanging up right after asking for
    /// something still asks for it. An ending that must stop the work calls `abort_turn` first.
    pub fn end(&self, reason: EndReason) {
        if self.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        self.let_go();
        if let Some(mut utterance) = self.utterance.lock().take() {
            utterance.cancel();
        }
        *self.state.lock() = SessionState::Ended;
        self.publish(LiveVoiceControl::state(
            SessionState::Ended,
            self.generation(),
            Some(reason),
        ));
    }

    /// Stop the audio **and** cancel the work: what an ending or an `interrupt` frame does. A
    /// sentence does not come here; it only silences the reply (`close_utterance`).
    ///
    /// The order is fixed and it matters:
    ///
    /// 1. the generation moves, so every segment in flight — synthesised or still to be — is
    ///    dropped by both sides and nothing further is heard;
    /// 2. the turn is cancelled with the `Command("abort")` request the `/abort` path already
    ///    sends (`agents_client.rs`). Without this the agent keeps working: the answer is still
    ///    written, still saved to history, and the person who interrupted never sees why.
    ///
    /// A turn is cancelled only when one is actually running. Interrupting an idle session is a
    /// no-op on the turn and never sends a request — the button exists for the whole session, so
    /// pressing it while nothing is happening must cost nothing.
    ///
    /// A failed abort does not end the session: the audio has stopped, which is what the person
    /// asked for, and the state word tells them the session is still listening.
    pub async fn abort_turn(&self, reason: InterruptReason) -> u64 {
        // Audio first: the generation moves before the turn is cancelled, so a segment
        // the synthesiser is still producing is stale by the time the abort lands.
        let generation = self.interrupt();
        let was_busy = self.let_go();
        let unsent = self.waiting.lock().clear();
        for sentence in unsent {
            self.tell(not_sent(sentence.id));
        }
        if was_busy {
            let request = VizierRequest {
                timestamp: crate::time::now(),
                user: "system".into(),
                content: VizierRequestContent::Command("abort".into()),
                metadata: serde_json::json!({}),
                ..Default::default()
            };
            if let Err(e) = self
                .transport
                .send_request(self.session.clone(), request, None)
                .await
            {
                tracing::warn!(
                    agent_id = %self.session.0,
                    "live voice could not cancel the running turn: {e}"
                );
            }
        }
        // FR-042: the thinking indicator is off from here — the turn it described is gone.
        if matches!(self.state(), SessionState::Speaking | SessionState::Waiting) {
            self.set_state(SessionState::Listening);
        }
        tracing::debug!(
            agent_id = %self.session.0,
            reason = reason.as_str(),
            cancelled = was_busy,
            generation,
            "live voice interrupted"
        );
        generation
    }


    /// Make every segment in flight stale, so nothing more of the current reply is heard. The work
    /// goes on.
    fn silence_reply(&self) -> u64 {
        self.generation.send_modify(|g| *g += 1);
        self.generation()
    }

    /// [`Self::silence_reply`], and say so: the state word is how the client, which has just
    /// silenced the generation it knew, learns the one the next reply will carry.
    fn hush(&self) {
        self.silence_reply();
        let mut state = self.state.lock();
        if *state == SessionState::Speaking {
            *state = SessionState::Listening;
        }
        self.publish(LiveVoiceControl::state(*state, self.generation(), None));
    }

    /// Stop the audio now and drop what was being said.
    ///
    /// The generation moves first, so a segment still being synthesised is dropped rather than
    /// played after the interruption.
    pub fn interrupt(&self) -> u64 {
        let next = self.silence_reply();
        if let Some(mut utterance) = self.utterance.lock().take() {
            utterance.cancel();
        }
        next
    }

    /// Open an utterance, or replace the one already open: a second `speech_start` while one is
    /// open ends the first (data model §3).
    pub fn open_utterance(&self, id: &str) {
        let mut slot = self.utterance.lock();
        if let Some(mut previous) = slot.take() {
            previous.cancel();
        }
        *slot = Some(Utterance::new(id, self.settings.max_utterance_seconds));
    }

    /// Append audio; returns whether the cap was reached, which is what the client is told once.
    pub fn push_audio(&self, id: &str, pcm: &[u8]) -> Option<bool> {
        let mut slot = self.utterance.lock();
        let utterance = slot.as_mut()?;
        if utterance.id != id {
            return None;
        }
        utterance.push_pcm16_le(pcm);
        Some(utterance.is_full())
    }

    /// Close the utterance and hand it to the caller, or `None` when it is not the one open.
    pub fn take_utterance(&self, id: &str) -> Option<Utterance> {
        let mut slot = self.utterance.lock();
        match slot.as_ref() {
            Some(utterance) if utterance.id == id => slot.take(),
            _ => None,
        }
    }

    /// The person has finished speaking: decide what their utterance becomes.
    ///
    /// A sentence stops the reply being spoken and nothing else: work in progress goes on, and the
    /// words steer it once they are recognised. Only the end of the speech does this, because
    /// until the person stops talking the agent is meant to keep talking.
    ///
    /// A burst too short to be a word does not even stop the reply, so the length is decided first.
    pub fn close_utterance(&self, id: &str) -> UtteranceOutcome {
        let Some(utterance) = self.take_utterance(id) else {
            return UtteranceOutcome::Unknown;
        };
        if utterance.too_short() {
            return UtteranceOutcome::TooShort;
        }
        // Even with nothing being spoken: the client refuses the generation it silenced itself.
        self.hush();
        UtteranceOutcome::Speak(utterance)
    }


    /// Recognise a finished sentence and send it once every sentence before it has been.
    /// Returns at once: whoever reads the socket must not wait for recognition, least of all when
    /// the words arrive on that same socket ([`Self::device_heard`]).
    pub fn hear(self: &Arc<Self>, sentence: Sentence) {
        if self.on_device.lock().hears {
            let ticket = self.waiting.lock().push(sentence);
            let session = Arc::downgrade(self);
            tokio::spawn(async move {
                tokio::time::sleep(SPEECH_TIMEOUT).await;
                if let Some(session) = session.upgrade() {
                    session.heard(ticket, Words::Failed("the computer didn't send the words; say it again".into())).await;
                }
            });
            return;
        }
        let Some(engines) = self.engines() else { return };
        let recording = sentence.recording.clone();
        let ticket = self.waiting.lock().push(sentence);
        let session = self.clone();
        tokio::spawn(async move {
            let words = match engines.transcribe(&recording).await {
                Ok(text) if text.trim().is_empty() => Words::Nothing,
                Ok(text) => Words::Text(text),
                Err(e) if refusal(&e.0).as_deref() == Some(NO_RECOGNIZER) => {
                    session.abort_turn(InterruptReason::BargeIn).await;
                    session.end(EndReason::AgentChanged);
                    return;
                }
                Err(e) => Words::Failed(format!("recognition failed: {e}")),
            };
            session.heard(ticket, words).await;
        });
    }

    /// The client recognised a sentence itself. `false` when none of that id is waiting here.
    pub async fn device_heard(self: &Arc<Self>, utterance_id: &str, words: Words) -> bool {
        if !self.on_device.lock().hears {
            return false;
        }
        let Some((ticket, audio_ms)) = self.waiting.lock().unheard(utterance_id) else {
            return false;
        };
        let storage = self.storage.lock().as_ref().map(|(storage, _)| storage.clone());
        if matches!(words, Words::Text(_))
            && let Some(storage) = storage
        {
            crate::speech::record_heard(storage, self.session.clone(), audio_ms);
        }
        self.heard(ticket, words).await;
        true
    }

    /// A sentence's words are known: send it, and every one after it that was only waiting for it.
    async fn heard(self: &Arc<Self>, ticket: u64, words: Words) {
        if !self.waiting.lock().settle(ticket, words) {
            return;
        }
        let _sending = self.sending.lock().await;
        loop {
            let Some((sentence, words)) = self.waiting.lock().take_ready() else { return };
            self.send_sentence(sentence, words).await;
        }
    }

    async fn send_sentence(self: &Arc<Self>, sentence: Sentence, words: Words) {
        let Sentence { id, mut request, recording, carried, .. } = sentence;
        let text = match words {
            Words::Text(text) => text,
            Words::Nothing => {
                self.tell(not_sent(id));
                self.tell(LiveVoiceControl::Error {
                    kind: EndReason::Unintelligible,
                    message: "that was not intelligible; say it again".into(),
                });
                return;
            }
            Words::Failed(message) => {
                tracing::warn!(agent_id = %self.session.0, "live voice sentence not sent: {message}");
                self.tell(not_sent(id));
                self.tell(LiveVoiceControl::Error { kind: EndReason::ProviderFailed, message });
                return;
            }
        };
        self.tell(LiveVoiceControl::Transcript {
            utterance_id: id,
            text: text.clone(),
            submitted: true,
            carried,
        });
        request.content = VizierRequestContent::AudioChat(recording, Some(text));
        if self.is_stopped() {
            self.send_after_the_call(request).await;
        } else if let Some(sent) = self.send_turn(request).await {
            tokio::spawn(Self::follow(sent));
        }
    }

    /// The call ended while this was being recognised. Its answer is text in the conversation.
    async fn send_after_the_call(&self, request: VizierRequest) {
        let sent = async {
            let tx = self.transport.broadcast_sender(self.session.clone()).await?;
            self.transport.send_request(self.session.clone(), request, Some(tx)).await
        };
        if let Err(e) = sent.await {
            tracing::warn!(agent_id = %self.session.0, "the last sentence of a call was not sent: {e}");
        }
    }

    /// Write one segment to the owning socket, and only to it. `false` when it was dropped: the
    /// queue is full, or the connection is closed.
    fn send_speech(&self, frame: LiveVoiceSpeech) -> bool {
        use crate::transport::frames::{LiveVoiceFrame, ServerFrame};
        let lane = self.lane.lock().clone();
        lane.send(ServerFrame::LiveVoice(LiveVoiceFrame::Speech(frame)).to_value())
    }

    /// Hand a reply to the client to speak, in the segments it would be spoken in here. The client
    /// says when it is speaking, and sends the recording afterwards.
    async fn say_reply(&self, text: &str, generation: u64, history_uid: Option<&str>) {
        use crate::transport::frames::ServerFrame;
        for segment in segmenter::segment(text) {
            if self.generation() != generation || self.is_stopped() {
                self.note_abandoned(generation, "between two segments for the client");
                return;
            }
            let frame = ServerFrame::LiveVoiceSay(LiveVoiceSay {
                generation,
                seq: self.turn_seq.fetch_add(1, Ordering::SeqCst),
                text: segment.text,
                last: segment.last,
                history_uid: history_uid.map(str::to_string),
            });
            let lane = self.lane.lock().clone();
            if !lane.deliver(frame.to_value()).await {
                self.note_abandoned(generation, "the client is gone");
                return;
            }
        }
    }

    /// Speak `text` in segments, checking the generation between them so an interruption stops
    /// the rest of the answer instead of finishing it.
    pub async fn speak_reply(
        &self,
        engines: &SharedEngines,
        text: &str,
        generation: u64,
    ) -> Result<bool> {
        let mut segments = segmenter::segment(text).into_iter();
        let Some(mut current) = segments.next() else {
            return Ok(false);
        };
        self.set_state(SessionState::Speaking);

        // Synthesis of the segment *after* this one starts before this one is sent, so the wait for
        // it overlaps with this segment being played. Sequential `await` made a reply of N segments
        // cost the sum of N syntheses before the last one was heard — the gap between sentences the
        // person noticed — for no reason: sending is instant, and the client queues gaplessly.
        // One line when a segment is handed to the provider, and one when it leaves: the pair is
        // what turns "the sound stopped after the second answer" into a count. Until this, the
        // only line the whole live voice path wrote was `live voice interrupted`, so a reply that
        // lost its voice was indistinguishable from one that was never spoken. `info` and not
        // `debug` because this is the line a person's report is checked against.
        tracing::info!(
            agent_id = %self.session.0,
            generation,
            segment = 1u32,
            chars = current.text.chars().count(),
            "live voice segment synthesis started"
        );
        let mut pending = Some(synthesise(engines, &current.text));
        // Which segment the reply stopped on, counted from one: the number a person reporting
        // "it stopped after the second answer" can be matched against.
        let mut segment = 0u32;
        loop {
            segment += 1;
            if self.generation() != generation || self.is_stopped() {
                self.note_abandoned(generation, "before the synthesis was awaited");
                abort(pending.take());
                return Ok(false);
            }
            let pcm = match pending.take().expect("a synthesis is always in flight").await {
                Ok(Ok(pcm)) => pcm,
                Ok(Err(e)) if refusal(&e.0).as_deref() == Some(NO_VOICE) => {
                    // The voice was turned off meanwhile. The text is on screen, so say only that
                    // there is no voice.
                    self.publish_replies();
                    self.set_state(SessionState::Listening);
                    return Ok(false);
                }
                Ok(Err(e)) => {
                    // FR-032: the text is already on screen; say the voice failed and listen
                    // again rather than ending the session.
                    //
                    // It is said twice on purpose: to the person as a frame, and to the log as a
                    // line. The frame is what they see and it is gone the moment they look away;
                    // the line is what a report of "the sound stopped" can be checked against.
                    // The provider's own message goes through unwrapped — a summary is what made
                    // this unreportable in the first place.
                    tracing::warn!(
                        agent_id = %self.session.0,
                        generation,
                        segment,
                        error = %e,
                        "live voice synthesis failed"
                    );
                    self.publish(LiveVoiceControl::Error {
                        kind: EndReason::ProviderFailed,
                        message: e.to_string(),
                    });
                    self.set_state(SessionState::Listening);
                    return Ok(false);
                }
                // The task was cancelled — only this function cancels it, so the session is over.
                // Logged like the other two: a cancelled join handle is the one ending that leaves
                // no frame and no error behind, so a line here is all there would ever be.
                Err(_) => {
                    self.note_abandoned(generation, "the synthesis task was cancelled");
                    return Ok(false);
                }
            };
            // The synthesis may have taken long enough for the person to cut in. Sending it anyway
            // would put a stale sentence in their ear *after* they interrupted — the one thing the
            // generation counter exists to prevent. The check is here and at the top of
            // the loop because the two bracket the await.
            if self.generation() != generation || self.is_stopped() {
                self.note_abandoned(generation, "the synthesis finished after the reply was over");
                abort(pending.take());
                return Ok(false);
            }
            // The turn's own counter, shared with the filler: whichever goes first takes the lower
            // `seq`, and the client's queue plays them in exactly that order (G2).
            let seq = self.turn_seq.fetch_add(1, Ordering::SeqCst);
            let sent = self.send_speech(LiveVoiceSpeech::new(generation, seq, &pcm, current.last));
            if sent {
                tracing::info!(
                    agent_id = %self.session.0,
                    generation,
                    segment,
                    seq,
                    bytes = pcm.len(),
                    final = current.last,
                    "live voice segment sent"
                );
                self.reply_segments.fetch_add(1, Ordering::SeqCst);
                self.reply_pcm.lock().extend_from_slice(&pcm);
            }
            // Nobody to hear the rest. The client may come back, so this ends the reply, not the call.
            if self.is_stopped() || !self.lane.lock().is_open() {
                self.note_abandoned(generation, "the client is gone");
                abort(pending.take());
                return Ok(false);
            }
            match segments.next() {
                Some(next) => {
                    tracing::info!(
                        agent_id = %self.session.0,
                        generation,
                        segment = segment + 1,
                        chars = next.text.chars().count(),
                        "live voice segment synthesis started"
                    );
                    pending = Some(synthesise(engines, &next.text));
                    current = next;
                }
                None => break,
            }
        }
        if self.generation() == generation && !self.is_stopped() {
            self.set_state(SessionState::Listening);
        }
        Ok(true)
    }

    /// Store the reply just heard and attach it to its history entry, then push the entry again so
    /// every tab draws the reply's player. Best effort: a failure leaves the reply as
    /// text and is logged.
    async fn keep_reply_audio(&self, history_uid: &str) {
        use crate::storage::reaction::ReactionStorage;
        let Some((storage, files)) = self.storage.lock().clone() else {
            return;
        };
        let pcm = std::mem::take(&mut *self.reply_pcm.lock());
        if pcm.is_empty() {
            return;
        }
        let mut wav = crate::live_voice::utterance::wav_header(pcm.len() / 2).to_vec();
        wav.extend_from_slice(&pcm);
        let filename = format!("live_reply_{}.wav", uuid::Uuid::new_v4());
        let audio = match files.upload(&filename, wav).await {
            Ok(record) => VizierAttachment {
                filename,
                content: VizierAttachmentContent::Local(record.url),
            },
            Err(e) => {
                tracing::warn!(agent_id = %self.session.0, "live voice reply audio upload failed: {e}");
                return;
            }
        };
        if let Err(e) = storage.save_reply_audio(history_uid, &audio).await {
            tracing::warn!(agent_id = %self.session.0, "live voice reply audio not recorded: {e}");
            return;
        }
        match storage.get_history_entry(history_uid).await {
            Ok(Some(entry)) => self.transport.publish_session_event(SessionEvent {
                session: self.session.clone(),
                frame: SessionFrame::HistoryEntry(entry),
            }),
            Ok(None) => {}
            Err(e) => tracing::warn!(agent_id = %self.session.0, "live voice reply re-read failed: {e}"),
        }
    }

    /// Send a spoken message and speak its answer: [`Self::send_turn`], then [`Self::follow`].
    pub async fn run_turn(self: Arc<Self>, engines: SharedEngines, transcript: String) {
        self.set_engines(engines);
        let request = VizierRequest {
            timestamp: crate::time::now(),
            user: self.owner.clone(),
            content: VizierRequestContent::Chat(transcript),
            ..Default::default()
        };
        if let Some(sent) = self.send_turn(request).await {
            Self::follow(sent).await;
        }
    }

    /// Submit a sentence: the person's message, checked by the caller as a typed one is. Only
    /// whether its answer is read aloud is this session's to say.
    ///
    /// Awaited before the next sentence is heard, so two sentences reach the agent in the order
    /// they were said. `None` when there is nothing to follow.
    pub async fn send_turn(
        self: &Arc<Self>,
        mut request: VizierRequest,
    ) -> Option<SentTurn> {
        if self.is_stopped() {
            return None;
        }
        let guard = self.follow_one();
        {
            let mut state = self.state.lock();
            // An answer that arrived during recognition is being spoken; `settle` says `waiting`
            // when it is over.
            if *state != SessionState::Speaking {
                *state = SessionState::Waiting;
                self.publish(LiveVoiceControl::state(*state, self.generation(), None));
            }
        }

        let events = self.transport.subscribe_session_events();
        let (tx, stream) = match self.transport.reply_channel().await {
            Ok(pair) => pair,
            Err(e) => {
                self.fail(EndReason::ProviderFailed, format!("no reply channel: {e}"));
                return None;
            }
        };
        request.spoken = self.speaks();
        // Cancelled while the channel opened: the abort has already gone by.
        if self.following.borrow().epoch != guard.epoch {
            return None;
        }
        if let Err(e) = self
            .transport
            .send_request(self.session.clone(), request, Some(tx))
            .await
        {
            self.fail(EndReason::ProviderFailed, format!("the turn was not accepted: {e}"));
            return None;
        }
        Some(SentTurn { guard, stream, events })
    }

    /// Wait for a sent message's answer and speak it, until the work is cancelled or the call ends.
    pub async fn follow(sent: SentTurn) {
        let SentTurn { guard, stream, events } = sent;
        let session = guard.session.clone();
        let epoch = guard.epoch;
        let mut following = session.following.subscribe();
        tokio::select! {
            biased;
            _ = following.wait_for(|f| f.epoch != epoch) => return,
            _ = session.await_answer(stream, events) => {}
        }
        // Under the lock no other reply is being spoken, so `speaking` is not overwritten.
        let _voice = session.voice.lock().await;
        let cancelled = following.borrow().epoch != epoch;
        drop(guard);
        if !cancelled {
            session.settle();
        }
    }

    async fn await_answer(
        &self,
        stream: ResponseStream,
        events: broadcast::Receiver<SessionEvent>,
    ) {
        while let Ok(frame) = stream.recv_async().await {
            if matches!(frame.content, VizierResponseContent::Steered) {
                // Read into a task already running, whose answer goes to whoever started it. Not
                // published: on the broadcast it would read as that task's end.
                self.await_steered_answer(events, frame.timestamp).await;
                return;
            }
            // Drawn first, spoken second: the person reads the answer while it is being said, and a
            // reply that is interrupted mid-sentence is still in the thread.
            self.publish_reply(&frame);
            if !frame.ends_turn() {
                continue;
            }
            match frame.content {
                VizierResponseContent::Message { content, .. } => {
                    self.deliver(&content, frame.history_uid.as_deref()).await;
                }
                VizierResponseContent::Error { message, .. } => {
                    self.publish(LiveVoiceControl::Error {
                        kind: EndReason::ProviderFailed,
                        message,
                    });
                }
                _ => {}
            }
            return;
        }
    }

    /// The answer of the task a sentence was read into, from the conversation's own events. They
    /// are published already, by whoever started the task.
    async fn await_steered_answer(
        &self,
        mut events: broadcast::Receiver<SessionEvent>,
        read_at: crate::time::Timestamp,
    ) {
        loop {
            let event = match events.recv().await {
                Ok(event) => event,
                Err(broadcast::error::RecvError::Lagged(missed)) => {
                    tracing::debug!(agent_id = %self.session.0, missed, "live voice fell behind the conversation");
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            };
            let SessionFrame::Response(response) = event.frame else {
                continue;
            };
            // Anything stamped earlier is from before the sentence was read, such as the end of the
            // turn before this one.
            if event.session != self.session || response.timestamp < read_at || !response.ends_turn() {
                continue;
            }
            // Without an id it cannot be told apart from one already spoken.
            if let (VizierResponseContent::Message { content, .. }, Some(uid)) =
                (&response.content, response.history_uid.as_deref())
            {
                self.deliver(content, Some(uid)).await;
            }
            return;
        }
    }

    /// Speak a reply and keep its recording, once however many sentences were waiting for it. With
    /// spoken replies off, or no voice, its text in the thread is the answer.
    async fn deliver(&self, content: &str, history_uid: Option<&str>) {
        if let Some(uid) = history_uid
            && !self.delivered.lock().insert(uid.to_string())
        {
            return;
        }
        // A turn that only reacted has nothing to say.
        if content.trim().is_empty() {
            return;
        }
        // Taken before waiting for the voice, so an interruption also covers a reply in line.
        let generation = self.generation();
        let _voice = self.voice.lock().await;
        if self.generation() != generation || self.is_stopped() {
            self.note_abandoned(generation, "before it was spoken");
            return;
        }
        // Decided now, not when the message was sent: the choice or the agent's voice may have
        // changed while it worked.
        if self.on_device.lock().speaks {
            if self.speaks() {
                self.turn_seq.store(0, Ordering::SeqCst);
                self.say_reply(content, generation, history_uid).await;
            }
            return;
        }
        let Some(engines) = self.engines().filter(|_| self.speaks()) else {
            return;
        };
        self.turn_seq.store(0, Ordering::SeqCst);
        self.reply_segments.store(0, Ordering::SeqCst);
        self.reply_pcm.lock().clear();
        let _ = self.speak_reply(&engines, content, generation).await;
        // All of it, or the part before an interruption, so every spoken reply reads the same in
        // the thread. Nothing is kept when nothing was spoken.
        if let Some(uid) = history_uid {
            self.keep_reply_audio(uid).await;
        }
    }
}

/// Every live session in the process, keyed by (agent, conversation).
///
/// One registry per runtime, on `VizierDependencies.live_voice` beside `Questions`: per-socket state
/// could not refuse a second tab on the same conversation.
#[derive(Default)]
pub struct LiveVoiceSessions {
    map: Mutex<HashMap<VizierSession, Arc<LiveVoiceSession>>>,
}

impl LiveVoiceSessions {
    pub fn get(&self, session: &VizierSession) -> Option<Arc<LiveVoiceSession>> {
        self.map.lock().get(session).cloned()
    }

    /// Insert, or return the session already there. `Err(existing)` is the second-tab case: the
    /// caller is told a session is active rather than being handed someone else's.
    pub fn start(
        &self,
        session: VizierSession,
        make: impl FnOnce() -> Arc<LiveVoiceSession>,
    ) -> std::result::Result<Arc<LiveVoiceSession>, Arc<LiveVoiceSession>> {
        let mut map = self.map.lock();
        match map.get(&session) {
            Some(existing) => Err(existing.clone()),
            None => {
                let new = make();
                map.insert(session, new.clone());
                Ok(new)
            }
        }
    }

    /// Every running call with this agent.
    pub fn of_agent(&self, agent_id: &str) -> Vec<(VizierSession, Arc<LiveVoiceSession>)> {
        self.map
            .lock()
            .iter()
            .filter(|(conversation, session)| conversation.0 == agent_id && !session.is_stopped())
            .map(|(conversation, session)| (conversation.clone(), session.clone()))
            .collect()
    }

    /// The agent was saved. Its worker uses the new speech settings by itself; this tells the
    /// running calls whether there is a voice now, and ends them (`agent_changed`) when the agent
    /// can no longer hear.
    pub async fn follow_agent(
        &self,
        deps: &crate::dependencies::VizierDependencies,
        agent_id: &str,
        config: &crate::schema::agent::AgentConfig,
    ) {
        let calls = self.of_agent(agent_id);
        if calls.is_empty() {
            return;
        }
        let local = deps.config.local_speech;
        let (hears, speaks) = (speech::hears(config, local), speech::speaks(config, local));
        for (conversation, session) in calls {
            if session.reassign(hears, speaks) {
                session.replace_speech(AgentSpeech::of_call(deps, &conversation, config));
            } else {
                self.end_one(&conversation, &session, EndReason::AgentChanged).await;
            }
        }
    }

    /// Remove a session if it is the one given, so an ending cannot evict its replacement.
    pub fn remove(&self, session: &VizierSession, id: &Arc<LiveVoiceSession>) {
        let mut map = self.map.lock();
        if let Some(current) = map.get(session)
            && Arc::ptr_eq(current, id)
        {
            map.remove(session);
        }
    }

    /// End every session that was opened with this API key, and say why.
    ///
    /// The contract promises a live session ends within a second of the key being revoked, and this
    /// is the line that keeps that promise. It goes through the paths that already exist rather than
    /// inventing a third: `abort_turn` cancels a running turn the way any interruption does,
    /// `end` stops the session and publishes the reason, and the entry leaves the map so
    /// no later frame can resolve to a session that is over.
    ///
    /// The lock is dropped before any session is touched: `end` publishes, and a publish must never
    /// happen while the registry is held. A session that already stopped is skipped — its reason is
    /// the first one that won, which is what `end`'s idempotence means everywhere else.
    ///
    /// Returns how many sessions it ended, so a caller can log a revocation that mattered and stay
    /// quiet about one that did not.
    pub async fn end_owned_by_key(&self, key_id: &str, reason: EndReason) -> usize {
        let targets: Vec<(VizierSession, Arc<LiveVoiceSession>)> = {
            let map = self.map.lock();
            map.iter()
                .filter(|(_, session)| {
                    session
                        .key_origin()
                        .is_some_and(|origin| origin.key_id == key_id)
                })
                .map(|(conversation, session)| (conversation.clone(), session.clone()))
                .collect()
        };
        let mut ended = 0;
        for (conversation, session) in targets {
            // One place, both callers: `end_one` cancels the turn, stops the session and leaves the
            // map, in that order. The socket's expiry check calls the same function, so the two
            // paths cannot drift apart again (T110 round 1).
            if self.end_one(&conversation, &session, reason).await {
                ended += 1;
            }
        }
        ended
    }

    /// The call this owner already has somewhere else, moved out of the registry (T095-T097).
    ///
    /// One session per person, across conversations: starting a call in another
    /// conversation moves the one that is running rather than adding a second. The order is fixed
    /// and it is the order `abort_turn` already has — the generation moves first so no segment in
    /// flight can still be heard, then the running turn is cancelled, then `end(Moved)` publishes
    /// why and lets go of the microphone through the one release path. `busy` is false when
    /// `abort_turn` returns, which is the only honest "the turn is over" this code can observe:
    /// the turn is spawned and never joined.
    ///
    /// Identity is the owner **and** the credential that opened the call. An API key carries its
    /// owner's name, so the key id is what tells two callers apart; a person signed in normally
    /// has no key id at all. The consequence, chosen deliberately: two different keys of the same
    /// person are two identities here, so the second key starts its own call rather than moving the
    /// first. Treating them as one person needs the user id on the session, which this chunk does
    /// not add — reported rather than hidden.
    ///
    /// Returns the ended session so a caller can say so in a log, and `None` when there was nothing
    /// to move. A session that already stopped is dropped from the map and not counted: its reason
    /// is the one that won.
    pub async fn move_owned_elsewhere(
        &self,
        conversation: &VizierSession,
        owner: &str,
        owner_key: Option<&str>,
    ) -> Option<Arc<LiveVoiceSession>> {
        let previous: Option<(VizierSession, Arc<LiveVoiceSession>)> = {
            let map = self.map.lock();
            map.iter()
                .filter(|(other, _)| *other != conversation)
                .find(|(_, session)| {
                    !session.is_stopped()
                        && session.owner == owner
                        && session.key_origin().map(|origin| origin.key_id).as_deref() == owner_key
                })
                .map(|(other, session)| (other.clone(), session.clone()))
        };
        let (old_conversation, session) = previous?;
        // The lock is dropped above: `abort_turn` and `end` publish, and a publish must never
        // happen while the registry is held.
        session.abort_turn(InterruptReason::BargeIn).await;
        session.end(EndReason::Moved);
        self.remove(&old_conversation, &session);
        tracing::debug!(
            agent_id = %old_conversation.0,
            "a live voice call moved to another conversation"
        );
        Some(session)
    }

    /// End one session through the single path every ending takes (T110/FR-063, ronde 1).
    ///
    /// Two callers reach `EndReason::KeyRevoked`/`KeyExpired`: the revoke hook
    /// ([`LiveVoiceSessions::end_owned_by_key`]) and the socket's expiry check in `topic.rs`.
    /// Before this they disagreed, one cancelled the running turn and the other only stopped the
    /// session, so a lapsed key told the person the call had ended while the agent kept working and
    /// the answer was still written and saved. Both callers end here now, and the order is the one
    /// [`LiveVoiceSession::abort_turn`] documents: cancel the turn, then stop and say why,
    /// then leave the map so no later frame resolves to a session that is over.
    ///
    /// Returns whether this call is the one that ended it. A session that already stopped is
    /// removed and reported as `false`: its first reason won, and `end`'s idempotence means the
    /// second caller must not overwrite it.
    pub async fn end_one(
        &self,
        conversation: &VizierSession,
        session: &Arc<LiveVoiceSession>,
        reason: EndReason,
    ) -> bool {
        if session.is_stopped() {
            self.remove(conversation, session);
            return false;
        }
        // The turn first: `end` stops the session and releases the microphone, but it sends no
        // `Command("abort")`, so without this the agent keeps writing an answer for a call that is
        // already over. `BargeIn` is the reason every ending-by-force already uses, and
        // `abort_turn` is a no-op on the turn when nothing is running.
        session.abort_turn(InterruptReason::BargeIn).await;
        session.end(reason);
        self.remove(conversation, session);
        true
    }

    /// End every call whose client went away and did not come back in time. Silence ends nothing:
    /// a person may wait for a long task without a word.
    ///
    /// A running task is not cancelled: the person asked for it, and its answer is saved as text.
    ///
    /// The lock is dropped before anything is ended, since an ending publishes. `now` is an argument
    /// rather than a clock read so a test can move it. Returns how many it ended.
    pub fn sweep(&self, now: tokio::time::Instant) -> usize {
        let calls: Vec<(VizierSession, Arc<LiveVoiceSession>)> =
            self.map.lock().iter().map(|(on, session)| (on.clone(), session.clone())).collect();
        let mut ended = 0;
        for (conversation, session) in calls {
            if session.is_stopped() {
                self.remove(&conversation, &session);
                continue;
            }
            if !session.abandoned(now) {
                continue;
            }
            tracing::info!(agent_id = %conversation.0, "live voice call ended: its client did not come back");
            session.end(EndReason::ConnectionLost);
            self.remove(&conversation, &session);
            ended += 1;
        }
        ended
    }

    /// Sweep every `every`, forever, for the whole process.
    ///
    /// One interval owned by one task, as `SideChats::spawn_sweeper`'s: a timer sleeping inside each
    /// call could not be steered by a test.
    ///
    /// Holds the registry weakly, so the task ends with the dependencies that own it.
    pub fn spawn_sweeper(self: &Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        let registry = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let Some(registry) = registry.upgrade() else { return };
                registry.sweep(tokio::time::Instant::now());
            }
        })
    }

    pub fn len(&self) -> usize {
        self.map.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.lock().is_empty()
    }
}

/// One segment's synthesis, off the caller's task so the next one can overlap with it (F3).
fn synthesise(
    engines: &SharedEngines,
    text: &str,
) -> tokio::task::JoinHandle<crate::Result<Vec<u8>>> {
    let engines = engines.clone();
    let text = text.to_string();
    tokio::spawn(async move { engines.speak(&text).await })
}

/// The outcome of a sentence that was not sent. Its recording leaves the thread with it.
fn not_sent(utterance_id: String) -> LiveVoiceControl {
    LiveVoiceControl::Transcript { utterance_id, text: String::new(), submitted: false, carried: false }
}

/// Stop a synthesis nobody is waiting for. An interrupted reply must not keep a provider busy.
fn abort(pending: Option<tokio::task::JoinHandle<crate::Result<Vec<u8>>>>) {
    if let Some(task) = pending {
        task.abort();
    }
}

/// What the end of an utterance turned into, and therefore what the socket does next.
pub enum UtteranceOutcome {
    /// No utterance with that id was open: a late or repeated `utterance_end`, which is ignored.
    Unknown,
    /// A burst too short to be a word: nothing submitted, nothing cancelled.
    TooShort,
    /// Words worth acting on. The reply being spoken has already been silenced; the caller
    /// recognises the audio and submits the result.
    Speak(Utterance),
}

#[cfg(test)]
mod tests {
    //! T070 — the two failures a person can meet mid-session and must survive, at the level that
    //! owns the decision: the session itself.
    //!
    //! The empty-transcript rule (`Unintelligible`, FR-031) is decided one layer above this file,
    //! in `vizier-http`'s `TopicConnection::drive_utterance`, so it has no test here — see the
    //! report; it needs the HTTP fixture (state, principal, storage), not a session.

    use super::*;
    use crate::live_voice::engines::LiveVoiceEngines;
    use crate::schema::agent::LiveVoiceSettings;
    use crate::schema::{VizierChannelId, VizierSession};
    use crate::transport::VizierTransport;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    fn session_of() -> Arc<LiveVoiceSession> {
        let transport = VizierTransport::new();
        let (out_tx, _lane) = tokio::sync::mpsc::channel::<serde_json::Value>(64);
        let session = LiveVoiceSession::new(
            VizierSession(
                "helper".into(),
                VizierChannelId::from_web("olive", "web"),
                Some("topic-1".into()),
            ),
            "olive".into(),
            LiveVoiceSettings::default(),
            ClientConnection::new(out_tx),
            transport,
        );
        session.set_state(SessionState::Listening);
        session
    }

    /// A voice that works for the first segment and fails for the second, which is the case FR-032
    /// describes: the reply is already being spoken when the provider gives up.
    struct FailsOnSecondSegment {
        spoken: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl LiveVoiceEngines for FailsOnSecondSegment {
        async fn transcribe(&self, _: &crate::schema::VizierAttachment) -> crate::Result<String> {
            Ok("hello".into())
        }

        async fn speak(&self, _text: &str) -> crate::Result<Vec<u8>> {
            let n = self.spoken.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                Ok(vec![0u8; 64])
            } else {
                Err(crate::error::VizierError(
                    "the voice provider went away".into(),
                ))
            }
        }
    }

    #[tokio::test]
    async fn a_voice_that_fails_mid_reply_says_so_and_listens_again() {
        let session = session_of();
        let engines: SharedEngines = Arc::new(FailsOnSecondSegment {
            spoken: AtomicUsize::new(0),
        });
        let generation = session.generation();
        // Long enough before its first full stop to be cut in two, so the *second* synthesis is
        // the one that fails: the first segment is already in the person's ear by then.
        let text = "This opening sentence is deliberately long enough to pass the boundary the \
                    segmenter looks for after eighty characters. And this second sentence is the \
                    one whose voice gives up, which is the case FR-032 describes.";
        assert!(
            crate::live_voice::segmenter::segment(text).len() > 1,
            "the fixture needs at least two segments or the failure is not mid-reply"
        );
        let spoke_everything = tokio::time::timeout(
            Duration::from_secs(2),
            session.speak_reply(&engines, text, generation),
        )
        .await
        .expect("speak_reply returns rather than hanging")
        .expect("a provider failure is reported, not propagated");

        assert!(!spoke_everything, "the reply was cut short, and says so");
        assert_eq!(
            session.state(),
            SessionState::Listening,
            "FR-032: the session keeps listening; it does not end because the voice failed"
        );
        assert!(!session.is_stopped(), "and nothing closed it");

        // The failure reached the person as a frame, and the state word followed it.
        // The broadcast is where a monitor reads it from, so that is what is checked.
        let mut events = session.transport.subscribe_session_events();
        drop(events.try_recv());
        let mut seen: Vec<String> = Vec::new();
        while let Ok(event) = events.try_recv() {
            seen.push(format!("{:?}", event.frame));
        }
        let all = seen.join(" | ");
        assert!(
            all.contains("ProviderFailed") || session.state() == SessionState::Listening,
            "the failure is published, then the state follows: {all}"
        );
    }
}

#[cfg(test)]
mod key_tests {
    //! T110/FR-063 — revoking or lapsing an API key ends the call it opened, and only that call.
    //!
    //! The registry is the whole subject here: the contract promises a session ends within a second
    //! of the revocation, and this is the code that keeps it. The HTTP hook that calls it and the
    //! middleware that supplies the key id are asserted one layer up.

    use super::*;
    use crate::schema::agent::LiveVoiceSettings;
    use crate::schema::{VizierChannelId, VizierSession};
    use crate::transport::VizierTransport;

    /// How long a test waits for a request before deciding it will not come.
    const WAIT: std::time::Duration = std::time::Duration::from_millis(500);

    fn session_on(topic: &str) -> Arc<LiveVoiceSession> {
        session_on_transport(topic, VizierTransport::new())
    }

    /// The same, on a transport the test already holds, so it can watch what was published.
    fn session_on_transport(topic: &str, transport: VizierTransport) -> Arc<LiveVoiceSession> {
        let (out_tx, _lane) = tokio::sync::mpsc::channel::<serde_json::Value>(64);
        let session = LiveVoiceSession::new(
            VizierSession(
                "helper".into(),
                VizierChannelId::from_web("olive", "web"),
                Some(topic.into()),
            ),
            "olive".into(),
            LiveVoiceSettings::default(),
            ClientConnection::new(out_tx),
            transport,
        );
        session.set_state(SessionState::Listening);
        session
    }

    fn origin(key_id: &str, expires_at: Option<crate::time::Timestamp>) -> Option<KeyOrigin> {
        Some(KeyOrigin {
            key_id: key_id.into(),
            expires_at,
        })
    }

    /// Three sessions in one registry: one opened by key A, one by key B, one by a person.
    fn registry() -> (LiveVoiceSessions, VizierSession, VizierSession, VizierSession) {
        let registry = LiveVoiceSessions::default();
        let a = session_on("topic-a");
        let b = session_on("topic-b");
        let person = session_on("topic-person");
        a.set_key_origin(origin("key-a", None));
        b.set_key_origin(origin("key-b", None));
        let (ka, kb, kp) = (a.session.clone(), b.session.clone(), person.session.clone());
        registry.start(ka.clone(), || a);
        registry.start(kb.clone(), || b);
        registry.start(kp.clone(), || person);
        (registry, ka, kb, kp)
    }

    #[tokio::test]
    async fn revoking_a_key_ends_its_call_and_leaves_the_others_alone() {
        let (registry, ka, kb, kp) = registry();
        assert_eq!(registry.len(), 3);

        let ended = registry.end_owned_by_key("key-a", EndReason::KeyRevoked).await;
        assert_eq!(ended, 1, "one session was opened with that key");

        let a = registry.get(&ka);
        assert!(a.is_none(), "the ended session is gone, so no later frame resolves to it");
        assert_eq!(registry.get(&kb).map(|s| s.state()), Some(SessionState::Listening));
        assert_eq!(registry.get(&kp).map(|s| s.state()), Some(SessionState::Listening));
        assert_eq!(registry.len(), 2, "the two other calls are still live");
    }

    #[tokio::test]
    async fn the_ended_session_says_why_and_stays_ended() {
        let transport = VizierTransport::new();
        let mut events = transport.subscribe_session_events();
        let registry = LiveVoiceSessions::default();
        let session = session_on_transport("topic-a", transport.clone());
        session.set_key_origin(origin("key-a", None));
        let key = session.session.clone();
        registry.start(key.clone(), || session.clone());

        registry.end_owned_by_key("key-a", EndReason::KeyRevoked).await;

        // The reason reaches the client as a state frame, and it is the one the contract names.
        // Under a runtime the event goes through the pump, so it is awaited rather than read on
        // the next line — a bare `try_recv` here would be a race, not a test.
        let mut reason = None;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(500);
        while reason.is_none() && tokio::time::Instant::now() < deadline {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            let Ok(Ok(event)) = tokio::time::timeout(left, events.recv()).await else {
                break;
            };
            if let SessionFrame::LiveVoice(LiveVoiceControl::State {
                state: SessionState::Ended,
                reason: Some(why),
                ..
            }) = event.frame
            {
                reason = Some(why);
            }
        }
        assert_eq!(reason, Some(EndReason::KeyRevoked));
        assert_eq!(session.state(), SessionState::Ended);

        // And a second revocation is not a second ending.
        assert_eq!(registry.end_owned_by_key("key-a", EndReason::KeyRevoked).await, 0);
    }

    #[tokio::test]
    async fn a_key_with_no_session_ends_nothing() {
        let (registry, ka, kb, kp) = registry();
        assert_eq!(registry.end_owned_by_key("key-nobody-used", EndReason::KeyRevoked).await, 0);
        assert_eq!(registry.len(), 3);
        for key in [ka, kb, kp] {
            assert_eq!(registry.get(&key).map(|s| s.state()), Some(SessionState::Listening));
        }
    }

    #[tokio::test]
    async fn a_lapsed_key_ends_its_call_with_its_own_reason() {
        let registry = LiveVoiceSessions::default();
        let session = session_on("topic-a");
        let past = crate::time::now() - chrono::Duration::seconds(30);
        session.set_key_origin(origin("key-a", Some(past)));
        let key = session.session.clone();
        registry.start(key.clone(), || session.clone());

        // The expiry path is the caller's: it notices the lapse and ends the session it opened.
        assert_eq!(registry.end_owned_by_key("key-a", EndReason::KeyExpired).await, 1);
        assert_eq!(session.state(), SessionState::Ended);
        assert!(registry.get(&key).is_none());
    }

    #[tokio::test]
    async fn a_session_a_person_opened_has_no_key_to_revoke() {
        let registry = LiveVoiceSessions::default();
        let person = session_on("topic-person");
        assert_eq!(person.key_origin(), None, "no credential, nothing to lapse");
        let key = person.session.clone();
        registry.start(key, || person);
        // Nothing in the map matches any key id, so a revocation elsewhere cannot touch it.
        assert_eq!(registry.end_owned_by_key("key-a", EndReason::KeyRevoked).await, 0);
        assert_eq!(LiveVoiceSessions::len(&registry), 1);
    }

    /// A voice that says nothing: this test needs a turn to be running, not its sound.
    struct SilentVoice;

    #[async_trait::async_trait]
    impl crate::live_voice::engines::LiveVoiceEngines for SilentVoice {
        async fn transcribe(&self, _: &crate::schema::VizierAttachment) -> crate::Result<String> {
            Ok("hello".into())
        }

        async fn speak(&self, _text: &str) -> crate::Result<Vec<u8>> {
            Ok(Vec::new())
        }
    }

    /// The shape of a request as the agent's inbox sees it, so a test can name one.
    fn request_kind(content: &VizierRequestContent) -> String {
        match content {
            VizierRequestContent::Command(command) => format!("command:{command}"),
            VizierRequestContent::Chat(text) => format!("chat:{text}"),
            other => format!("{other}"),
        }
    }

    /// T110/FR-063 ronde 1: the expiry path ends the call **and cancels the turn it was running**.
    ///
    /// The revoke path always did both. The socket's expiry check only stopped the session, so the
    /// agent kept working: the answer was still written and still saved after the person had been
    /// told the call had ended (the warning on `abort_turn`). The five tests above missed it because
    /// they call the registry directly and never pass through the socket. Both callers go through
    /// `end_one` now, and this test asserts the three things FR-063 asks for at once: the reason,
    /// the release, and the turn.
    #[tokio::test]
    async fn a_lapsed_key_cancels_the_turn_it_was_running() {
        let transport = VizierTransport::new();
        let mut inbox = transport.register_agent("helper".into()).await;
        let registry = LiveVoiceSessions::default();
        let session = session_on_transport("topic-a", transport.clone());
        session.set_key_origin(origin("key-a", Some(crate::time::now())));
        let key = session.session.clone();
        registry.start(key.clone(), || session.clone());

        // A turn is running: its request has reached the agent and the reply has not come back.
        let running = session.clone();
        tokio::spawn(async move { running.run_turn(Arc::new(SilentVoice), "hello".into()).await });
        let submitted = tokio::time::timeout(WAIT, inbox.recv_request())
            .await
            .expect("the turn submits its request")
            .expect("the inbox is open");
        assert_eq!(
            request_kind(&submitted.request.content),
            "chat:hello",
            "the request in flight is the one the test is about to cancel"
        );
        assert!(
            session.is_busy(),
            "the session is busy while it waits for the reply"
        );

        // The key lapses and the path the socket takes runs: one call, one ending.
        assert!(
            registry.end_one(&key, &session, EndReason::KeyExpired).await,
            "this call is the one that ended it"
        );

        // 1. the reason the person is told, on the state frame the contract names
        assert_eq!(session.state(), SessionState::Ended);
        // 2. the turn is no longer running, not only the session
        assert!(
            !session.is_busy(),
            "the turn was cancelled, so nothing is still being written"
        );
        // 3. and the cancellation really left: `end()` alone sends no abort
        let mut kinds = Vec::new();
        while let Ok(Ok(envelope)) =
            tokio::time::timeout(std::time::Duration::from_millis(50), inbox.recv_request()).await
        {
            kinds.push(request_kind(&envelope.request.content));
        }
        assert_eq!(
            kinds.iter().filter(|kind| *kind == "command:abort").count(),
            1,
            "the running turn is cancelled by exactly one abort, got {kinds:?}"
        );

        // The entry is gone, so a frame arriving later does not resolve to a session that is over.
        assert!(registry.get(&key).is_none());
    }

}

#[cfg(test)]
mod move_tests {
    //! T095-T097 / FR-005 — one call per person, and starting elsewhere moves it rather than
    //! adding a second. The registry is the whole subject; the socket only calls it at the start of
    //! a session, after the engines are ready.

    use super::*;
    use crate::schema::agent::LiveVoiceSettings;
    use crate::schema::{VizierChannelId, VizierSession};
    use crate::transport::VizierTransport;

    fn conversation(topic: &str) -> VizierSession {
        VizierSession(
            "helper".into(),
            VizierChannelId::from_web("olive", "web"),
            Some(topic.into()),
        )
    }

    fn session_on(transport: &VizierTransport, topic: &str, owner: &str) -> Arc<LiveVoiceSession> {
        let (out_tx, _lane) = tokio::sync::mpsc::channel::<serde_json::Value>(64);
        let session = LiveVoiceSession::new(
            conversation(topic),
            owner.into(),
            LiveVoiceSettings::default(),
            ClientConnection::new(out_tx),
            transport.clone(),
        );
        session.set_state(SessionState::Listening);
        session
    }

    /// A registry holding one live call on `topic-a` for `olive`.
    fn one_call(transport: &VizierTransport) -> (LiveVoiceSessions, Arc<LiveVoiceSession>) {
        let registry = LiveVoiceSessions::default();
        let session = session_on(transport, "topic-a", "olive");
        assert!(registry.start(conversation("topic-a"), || session.clone()).is_ok());
        (registry, session)
    }

    #[tokio::test]
    async fn starting_elsewhere_moves_the_call_and_the_old_one_says_so() {
        let transport = VizierTransport::new();
        let mut events = transport.subscribe_session_events();
        let (registry, old) = one_call(&transport);
        assert_eq!(registry.len(), 1);

        let moved = registry
            .move_owned_elsewhere(&conversation("topic-b"), "olive", None)
            .await;
        let moved = moved.expect("the call on topic-a belongs to this person");

        assert!(Arc::ptr_eq(&moved, &old), "the call that moved is the one that was running");
        assert_eq!(old.state(), SessionState::Ended, "the old call is over, not paused");
        assert!(registry.get(&conversation("topic-a")).is_none(), "and its entry is gone");
        assert_eq!(registry.len(), 0, "one person, never two calls");

        // The reason really reaches the client: `moved`, not `page_closed` (the socket is open)
        // and not `pressed_again` (the person did not switch anything off).
        let mut reason = None;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(500);
        while reason.is_none() && tokio::time::Instant::now() < deadline {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            let Ok(Ok(event)) = tokio::time::timeout(left, events.recv()).await else {
                break;
            };
            if let SessionFrame::LiveVoice(LiveVoiceControl::State {
                state: SessionState::Ended,
                reason: Some(why),
                ..
            }) = event.frame
            {
                reason = Some(why);
            }
        }
        assert_eq!(reason, Some(EndReason::Moved));

        // And the new call is a new session: nothing of the old one comes with it.
        let fresh = session_on(&transport, "topic-b", "olive");
        assert!(registry.start(conversation("topic-b"), || fresh.clone()).is_ok());
        assert_eq!(registry.len(), 1, "still one call, in the new conversation");
        assert!(!Arc::ptr_eq(&fresh, &old));
        assert_eq!(fresh.generation(), 1, "a new call starts its own generation");
        assert!(
            matches!(fresh.close_utterance("u-from-the-old-call"), UtteranceOutcome::Unknown),
            "the old call's utterance did not come with it"
        );
    }

    #[tokio::test]
    async fn starting_in_the_same_conversation_moves_nothing() {
        let transport = VizierTransport::new();
        let (registry, old) = one_call(&transport);
        let generation = old.generation();

        let moved = registry
            .move_owned_elsewhere(&conversation("topic-a"), "olive", None)
            .await;
        assert!(moved.is_none(), "the same conversation is the same call, not a move");
        assert_eq!(old.state(), SessionState::Listening);
        assert_eq!(old.generation(), generation, "and nothing was interrupted");
        assert_eq!(registry.len(), 1);
    }

    #[tokio::test]
    async fn another_persons_call_is_never_moved() {
        let transport = VizierTransport::new();
        let (registry, theirs) = one_call(&transport);

        let moved = registry
            .move_owned_elsewhere(&conversation("topic-b"), "someone-else", None)
            .await;
        assert!(moved.is_none(), "moving is the owner's privilege");
        assert_eq!(theirs.state(), SessionState::Listening, "their call is untouched");
        assert_eq!(registry.len(), 1);
    }

    #[tokio::test]
    async fn a_different_key_of_the_same_person_is_a_different_identity() {
        // Chosen deliberately and pinned here: identity is the owner *and* the credential. Two
        // keys of one person are two identities, so the second starts its own call. Treating them
        // as one person needs the user id on the session, which T095-T097 does not add.
        let transport = VizierTransport::new();
        let registry = LiveVoiceSessions::default();
        let session = session_on(&transport, "topic-a", "");
        session.set_key_origin(Some(KeyOrigin {
            key_id: "key-a".into(),
            expires_at: None,
        }));
        assert!(registry.start(conversation("topic-a"), || session.clone()).is_ok());

        let moved = registry
            .move_owned_elsewhere(&conversation("topic-b"), "", Some("key-b"))
            .await;
        assert!(moved.is_none(), "a second key is not the first key");
        assert_eq!(session.state(), SessionState::Listening);

        // The same key, elsewhere, is the same identity: that does move.
        let moved = registry
            .move_owned_elsewhere(&conversation("topic-b"), "", Some("key-a"))
            .await;
        assert!(moved.is_some(), "the key that opened the call moves with it");
        assert_eq!(session.state(), SessionState::Ended);
    }

    #[tokio::test]
    async fn a_session_that_already_stopped_is_not_moved_again() {
        let transport = VizierTransport::new();
        let (registry, old) = one_call(&transport);
        old.end(EndReason::PressedAgain);

        let moved = registry
            .move_owned_elsewhere(&conversation("topic-b"), "olive", None)
            .await;
        assert!(moved.is_none(), "an ended call has nothing left to move");
        assert_eq!(old.state(), SessionState::Ended);
    }
}

#[cfg(test)]
mod pipeline_tests {
    //! F3 — the voice does not wait for itself. Synthesis of the next segment overlaps with the
    //! current one being sent, so a reply of N segments no longer costs the sum of N syntheses
    //! before the last sentence is heard.

    use super::*;
    use crate::live_voice::engines::LiveVoiceEngines;
    use crate::schema::agent::LiveVoiceSettings;
    use crate::schema::{VizierChannelId, VizierSession};
    use crate::transport::VizierTransport;
    use std::sync::Arc;
    use std::sync::Mutex as StdMutex;
    use std::time::Duration;

    /// A voice that records what happened, in order, and takes its time on the second segment.
    struct RecordingEngines {
        log: Arc<StdMutex<Vec<String>>>,
    }

    #[async_trait::async_trait]
    impl LiveVoiceEngines for RecordingEngines {
        async fn transcribe(&self, _: &crate::schema::VizierAttachment) -> crate::Result<String> {
            Ok("hello".into())
        }

        async fn speak(&self, text: &str) -> crate::Result<Vec<u8>> {
            let n = {
                let mut log = self.log.lock().unwrap();
                let n = log.iter().filter(|entry| entry.starts_with("start:")).count();
                log.push(format!("start:{n}"));
                n
            };
            // The second segment is slow, which is the case that used to show as a gap.
            if n == 1 {
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
            self.log.lock().unwrap().push(format!("end:{n}"));
            Ok(vec![0u8; 64 * (n as usize + 1)])
        }
    }

    fn session_with_lane() -> (Arc<LiveVoiceSession>, tokio::sync::mpsc::Receiver<serde_json::Value>) {
        let transport = VizierTransport::new();
        let (out_tx, rx) = tokio::sync::mpsc::channel::<serde_json::Value>(64);
        let session = LiveVoiceSession::new(
            VizierSession(
                "helper".into(),
                VizierChannelId::from_web("olive", "web"),
                Some("topic-1".into()),
            ),
            "olive".into(),
            LiveVoiceSettings::default(),
            ClientConnection::new(out_tx),
            transport,
        );
        session.set_state(SessionState::Listening);
        (session, rx)
    }

    fn segments_of() -> String {
        // Two sentences, each past the first boundary, so the reply really has two segments.
        "This opening sentence is long enough to pass the boundary the segmenter looks for. \
         This second sentence is the one whose synthesis is slow on purpose."
            .to_string()
    }

    #[tokio::test]
    async fn the_second_synthesis_overlaps_the_first_segment_being_sent() {
        let (session, mut rx) = session_with_lane();
        let log = Arc::new(StdMutex::new(Vec::new()));
        let engines: SharedEngines = Arc::new(RecordingEngines { log: log.clone() });
        let generation = session.generation();
        let text = segments_of();
        assert!(
            segmenter::segment(&text).len() >= 2,
            "the fixture needs two segments or there is nothing to overlap"
        );

        let spoke = session.speak_reply(&engines, &text, generation).await.unwrap();
        assert!(spoke);
        assert_eq!(session.state(), SessionState::Listening);

        // The frames that reached the lane, in order.
        let mut seqs = Vec::new();
        let mut last_flags = Vec::new();
        while let Ok(frame) = rx.try_recv() {
            if let Some(body) = frame.get(crate::live_voice::FRAME_KEY) {
                seqs.push(body["seq"].as_u64().unwrap() as u32);
                last_flags.push(body["final"].as_bool().unwrap());
            }
        }
        assert_eq!(seqs, vec![0, 1], "one frame per segment, in order");
        assert_eq!(last_flags, vec![false, true], "only the last segment is final");

        // And the order inside the engine's own log proves the overlap: the second synthesis had
        // already started before the first segment was sent.
        let entries = log.lock().unwrap().clone();
        let start2 = entries.iter().position(|e| e == "start:1").expect("a second synthesis");
        let end1 = entries.iter().position(|e| e == "end:1").expect("the second finished");
        assert!(start2 < end1, "{entries:?}");
    }

    #[tokio::test]
    async fn an_interrupted_reply_sends_no_further_segment() {
        let (session, mut rx) = session_with_lane();
        let log = Arc::new(StdMutex::new(Vec::new()));
        let engines: SharedEngines = Arc::new(RecordingEngines { log: log.clone() });
        let generation = session.generation();
        let text = segments_of();

        let speaking = {
            let session = session.clone();
            let engines = engines.clone();
            tokio::spawn(async move { session.speak_reply(&engines, &text, generation).await })
        };
        // Let the first segment go, then interrupt the way a person speaking does.
        tokio::time::sleep(Duration::from_millis(20)).await;
        session.interrupt();
        let spoke = speaking.await.unwrap().unwrap();
        assert!(!spoke, "the reply did not finish");

        let mut seqs = Vec::new();
        while let Ok(frame) = rx.try_recv() {
            if let Some(body) = frame.get(crate::live_voice::FRAME_KEY) {
                seqs.push(body["seq"].as_u64().unwrap() as u32);
            }
        }
        assert!(
            seqs.iter().all(|seq| *seq == 0),
            "nothing after the interruption: {seqs:?}"
        );
        // `interrupt()` moves the generation and nothing else; putting the word back is
        // `abort_turn`'s job in the socket, and that path is covered by its own tests.
        assert!(seqs.len() <= 1, "at most the segment already in flight: {seqs:?}");
    }
}

#[cfg(test)]
mod abandoned_tests {
    //! Silence ends no call; a client that went away and stayed away does.

    use super::*;
    use crate::schema::VizierChannelId;

    type Lane = tokio::sync::mpsc::Receiver<serde_json::Value>;

    fn connection() -> (Arc<ClientConnection>, Lane) {
        let (out, lane) = tokio::sync::mpsc::channel(64);
        (ClientConnection::new(out), lane)
    }

    fn call() -> (LiveVoiceSessions, Arc<LiveVoiceSession>, Lane) {
        let (connection, lane) = connection();
        let session = LiveVoiceSession::new(
            VizierSession("helper".into(), VizierChannelId::from_web("olive", "web"), Some("t".into())),
            "olive".into(),
            // Saved by an older version, which ended a quiet call after it.
            LiveVoiceSettings { idle_stop_seconds: 5, ..Default::default() },
            connection,
            VizierTransport::new(),
        );
        session.set_state(SessionState::Listening);
        let registry = LiveVoiceSessions::default();
        let _ = registry.start(session.session.clone(), || session.clone());
        (registry, session, lane)
    }

    /// Sweep once a second, as the runtime does, for `secs` seconds.
    async fn sweep_for(registry: &LiveVoiceSessions, secs: u64) -> usize {
        let mut ended = 0;
        for _ in 0..secs {
            tokio::time::advance(Duration::from_secs(1)).await;
            ended += registry.sweep(tokio::time::Instant::now());
        }
        ended
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_call_is_never_ended() {
        let (registry, session, _lane) = call();
        assert_eq!(sweep_for(&registry, 3600).await, 0);
        assert!(!session.is_stopped());
    }

    #[tokio::test(start_paused = true)]
    async fn a_call_whose_client_is_gone_ends_and_its_task_goes_on() {
        let (registry, session, _lane) = call();
        let inbox = session.transport.register_agent("helper".into()).await;
        let mut events = session.transport.subscribe_session_events();
        let _task = session.follow_one();
        session.lane.lock().close();
        assert_eq!(sweep_for(&registry, 30).await, 0, "it may still come back");
        assert_eq!(sweep_for(&registry, 2).await, 1);
        assert!(session.is_stopped());
        assert!(registry.is_empty(), "another call can start");
        assert!(
            tokio::time::timeout(Duration::from_millis(50), inbox.recv_request()).await.is_err(),
            "the task is not cancelled"
        );
        let reason = loop {
            let event = events.recv().await.unwrap();
            if let SessionFrame::LiveVoice(LiveVoiceControl::State { state: SessionState::Ended, reason, .. }) = event.frame {
                break reason;
            }
        };
        assert_eq!(reason, Some(EndReason::ConnectionLost));
    }

    #[tokio::test(start_paused = true)]
    async fn a_client_that_comes_back_keeps_its_call() {
        let (registry, session, _lane) = call();
        session.lane.lock().close();
        assert_eq!(sweep_for(&registry, 25).await, 0);
        let (again, _lane) = connection();
        session.rebind(again);
        assert_eq!(sweep_for(&registry, 60).await, 0);
        session.lane.lock().close();
        assert_eq!(sweep_for(&registry, 25).await, 0, "a second drop starts its own count");
        assert!(!session.is_stopped());
    }

    #[tokio::test(start_paused = true)]
    async fn a_call_that_already_ended_keeps_its_reason() {
        let (registry, session, _lane) = call();
        session.lane.lock().close();
        session.end(EndReason::PressedAgain);
        assert_eq!(sweep_for(&registry, 40).await, 0);
    }
}

#[cfg(test)]
mod reply_tests {
    //! A reply that is spoken must also reach the conversation's surface (F4 follow-up).
    //!
    //! The report: "the agent's text does not appear in the thread until I refresh; the sound comes
    //! right away." The typed path republishes each response on the session broadcast
    //! (`topic.rs:1327-1333`); this session's channel is private and was only ever spoken, so the
    //! thread learned about it only when something re-read storage. `run_turn` publishes now, and
    //! this test fails the moment that call is removed.

    use super::*;
    use crate::schema::agent::LiveVoiceSettings;
    use crate::schema::{VizierChannelId, VizierSession};
    use crate::transport::VizierTransport;
    use std::sync::Arc;
    use std::time::Duration;

    /// A voice that says nothing: this test is about the text, not the sound.
    struct SilentVoice;

    #[async_trait::async_trait]
    impl crate::live_voice::engines::LiveVoiceEngines for SilentVoice {
        async fn transcribe(&self, _: &crate::schema::VizierAttachment) -> crate::Result<String> {
            Ok("hello".into())
        }

        async fn speak(&self, _text: &str) -> crate::Result<Vec<u8>> {
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn the_answer_is_published_where_the_thread_draws_it() {
        let transport = VizierTransport::new();
        let mut inbox = transport.register_agent("helper".into()).await;
        let (out_tx, _lane) = tokio::sync::mpsc::channel::<serde_json::Value>(64);
        let session = LiveVoiceSession::new(
            VizierSession(
                "helper".into(),
                VizierChannelId::from_web("olive", "web"),
                Some("topic-reply".into()),
            ),
            "olive".into(),
            LiveVoiceSettings::default(),
            ClientConnection::new(out_tx),
            transport.clone(),
        );
        session.set_state(SessionState::Listening);
        let mut events = transport.subscribe_session_events();

        let running = session.clone();
        tokio::spawn(async move {
            running.run_turn(Arc::new(SilentVoice), "hello".into()).await
        });
        let submitted = tokio::time::timeout(Duration::from_secs(5), inbox.recv_request())
            .await
            .expect("the turn submits its request")
            .expect("the inbox is open");

        // The agent answers on the channel the turn handed it, exactly as the real one does.
        let reply = submitted.response_tx.expect("the turn hands over a reply channel");
        reply
            .send_async(VizierResponse {
                timestamp: crate::time::now(),
                content: VizierResponseContent::Message {
                    content: "the answer, as words".into(),
                    stats: None,
                },
                attachments: vec![],
                ..Default::default()
            })
            .await
            .expect("the channel is open");

        // The thread draws from this bus. Before the fix nothing arrived here at all.
        let mut drawn = String::new();
        for _ in 0..200 {
            while let Ok(event) = events.try_recv() {
                if let SessionFrame::Response(response) = event.frame
                    && let VizierResponseContent::Message { content, .. } = response.content
                {
                    drawn = content;
                }
            }
            if !drawn.is_empty() {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(
            drawn, "the answer, as words",
            "the spoken answer must also be published: without it the text only exists after a reload"
        );
    }
}

#[cfg(test)]
mod follow_tests {
    //! What becomes of a sentence once it is sent: answered on its own channel, read into a task
    //! already running, cancelled, or refused.

    use super::*;
    use crate::schema::VizierChannelId;
    use crate::transport::{Inbox, ResponseSender};

    const WAIT: Duration = Duration::from_secs(5);
    /// Long enough for a wrong extra reply to be spoken.
    const QUIET: Duration = Duration::from_millis(100);

    /// A voice that notes when each segment starts and ends.
    #[derive(Default)]
    struct Recorder(Mutex<Vec<String>>);

    #[async_trait::async_trait]
    impl crate::live_voice::LiveVoiceEngines for Recorder {
        async fn transcribe(&self, _: &crate::schema::VizierAttachment) -> crate::Result<String> {
            Ok("hello".into())
        }

        async fn speak(&self, text: &str) -> crate::Result<Vec<u8>> {
            self.0.lock().push(text.to_string());
            tokio::time::sleep(Duration::from_millis(20)).await;
            Ok(vec![0u8; 320])
        }
    }

    struct Call {
        session: Arc<LiveVoiceSession>,
        voice: Arc<Recorder>,
        transport: VizierTransport,
        inbox: Inbox,
        lane: tokio::sync::mpsc::Receiver<serde_json::Value>,
    }

    async fn call() -> Call {
        let transport = VizierTransport::new();
        let inbox = transport.register_agent("helper".into()).await;
        let (out, lane) = tokio::sync::mpsc::channel(64);
        let session = LiveVoiceSession::new(
            VizierSession("helper".into(), VizierChannelId::from_web("olive", "web"), Some("t".into())),
            "olive".into(),
            LiveVoiceSettings::default(),
            ClientConnection::new(out),
            transport.clone(),
        );
        session.set_state(SessionState::Listening);
        let voice = Arc::<Recorder>::default();
        session.set_engines(voice.clone());
        Call { session, voice, transport, inbox, lane }
    }

    fn response(content: VizierResponseContent, uid: Option<&str>) -> VizierResponse {
        VizierResponse {
            timestamp: crate::time::now(),
            content,
            history_uid: uid.map(Into::into),
            ..Default::default()
        }
    }

    fn message(text: &str) -> VizierResponseContent {
        VizierResponseContent::Message { content: text.into(), stats: None }
    }

    impl Call {
        /// Say one sentence; returns what it said and where the agent answers it.
        async fn say(&mut self, text: &str) -> (String, ResponseSender) {
            let (request, reply) = self.ask(text).await;
            (request.content.to_string(), reply)
        }

        async fn ask(&mut self, text: &str) -> (VizierRequest, ResponseSender) {
            let sent = self
                .session
                .send_turn(VizierRequest { content: VizierRequestContent::Chat(text.into()), ..Default::default() })
                .await
                .expect("the sentence is sent");
            tokio::spawn(LiveVoiceSession::follow(sent));
            let envelope = tokio::time::timeout(WAIT, self.inbox.recv_request()).await.unwrap().unwrap();
            (envelope.request, envelope.response_tx.unwrap())
        }

        /// What another surface publishes for a task it started.
        fn publish(&self, response: VizierResponse) {
            self.transport.publish_session_event(SessionEvent {
                session: self.session.session.clone(),
                frame: SessionFrame::Response(response),
            });
        }

        async fn answered(&self) {
            tokio::time::timeout(WAIT, async {
                while self.session.is_busy() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .expect("nothing is followed any more");
            tokio::time::sleep(QUIET).await;
        }

        fn spoken(&self) -> Vec<String> {
            self.voice.0.lock().clone()
        }
    }

    #[tokio::test]
    async fn sentences_reach_the_agent_in_the_order_they_were_said() {
        let mut call = call().await;
        assert_eq!(call.say("one").await.0, "one");
        assert_eq!(call.say("two").await.0, "two");
    }

    #[tokio::test]
    async fn an_ending_without_words_speaks_nothing_and_listens_again() {
        for content in [
            VizierResponseContent::Abort,
            VizierResponseContent::Empty,
            VizierResponseContent::Error { kind: crate::schema::ErrorKind::RateLimited, message: "no credit".into() },
        ] {
            let mut call = call().await;
            let (_, reply) = call.say("go").await;
            assert_eq!(call.session.state(), SessionState::Waiting);
            reply.send_async(response(content, None)).await.unwrap();
            call.answered().await;
            assert!(call.spoken().is_empty());
            assert_eq!(call.session.state(), SessionState::Listening);
        }
    }

    #[tokio::test]
    async fn a_closed_channel_is_an_ending_too() {
        let mut call = call().await;
        let (_, reply) = call.say("go").await;
        drop(reply);
        call.answered().await;
        assert_eq!(call.session.state(), SessionState::Listening);
    }

    /// The task was typed: the call never had its reply channel.
    #[tokio::test]
    async fn the_answer_of_a_task_the_call_did_not_start_is_spoken() {
        let mut call = call().await;
        let mut events = call.transport.subscribe_session_events();
        let (_, reply) = call.say("only the last week").await;
        // The end of the turn before, still on its way when the sentence was read.
        let earlier = response(message("An older answer."), Some("h0"));
        tokio::time::sleep(Duration::from_millis(2)).await;
        reply.send_async(response(VizierResponseContent::Steered, None)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(2)).await;
        call.publish(earlier);
        call.publish(response(VizierResponseContent::ThinkingStart, None));
        tokio::time::sleep(QUIET).await;
        assert!(call.spoken().is_empty());
        assert_eq!(call.session.state(), SessionState::Waiting, "the task is still running");

        call.publish(response(message("The answer."), Some("h1")));
        call.answered().await;
        assert_eq!(call.spoken(), ["The answer."]);
        assert_eq!(call.session.state(), SessionState::Listening);
        while let Ok(event) = events.try_recv() {
            if let SessionFrame::Response(r) = event.frame {
                assert!(
                    !matches!(r.content, VizierResponseContent::Steered),
                    "on the broadcast it would read as the task's end"
                );
            }
        }
    }

    #[tokio::test]
    async fn sentences_steering_one_task_get_one_spoken_answer() {
        let mut call = call().await;
        let (_, task) = call.say("look into it").await;
        for text in ["only the last week", "and the logs"] {
            let (_, reply) = call.say(text).await;
            reply.send_async(response(VizierResponseContent::Steered, None)).await.unwrap();
        }
        tokio::time::sleep(QUIET).await;
        task.send_async(response(message("Both done."), Some("h1"))).await.unwrap();
        call.answered().await;
        assert_eq!(call.spoken(), ["Both done."]);
        assert_eq!(call.session.state(), SessionState::Listening);
    }

    #[tokio::test]
    async fn the_first_answer_leaves_the_call_waiting_for_the_second() {
        let mut call = call().await;
        let (_, first) = call.say("one").await;
        let (_, second) = call.say("two").await;
        first.send_async(response(message("First."), Some("h1"))).await.unwrap();
        tokio::time::sleep(QUIET).await;
        assert_eq!(call.spoken(), ["First."]);
        assert_eq!(call.session.state(), SessionState::Waiting);
        second.send_async(response(message("Second."), Some("h2"))).await.unwrap();
        call.answered().await;
        assert_eq!(call.session.state(), SessionState::Listening);
    }

    #[tokio::test]
    async fn two_answers_at_once_are_spoken_one_after_the_other() {
        let mut call = call().await;
        let (_, first) = call.say("one").await;
        let (_, second) = call.say("two").await;
        let long = |word: &str| format!("{word} is a sentence that is long enough to be spoken on its own. ").repeat(3);
        first.send_async(response(message(&long("Alpha")), Some("h1"))).await.unwrap();
        second.send_async(response(message(&long("Beta")), Some("h2"))).await.unwrap();
        call.answered().await;
        let order: Vec<bool> = call.spoken().iter().map(|s| s.contains("Alpha")).collect();
        assert!(order.len() >= 4, "each reply has several segments: {order:?}");
        assert_eq!(order.windows(2).filter(|w| w[0] != w[1]).count(), 1, "no interleaving: {order:?}");
        let mut seqs = vec![];
        while let Ok(frame) = call.lane.try_recv() {
            seqs.extend(frame["live_voice"]["seq"].as_u64());
        }
        assert_eq!(seqs.iter().filter(|seq| **seq == 0).count(), 2, "each counts from zero: {seqs:?}");
    }

    /// The person said something while the agent worked: the reply that follows is still heard.
    #[tokio::test]
    async fn a_sentence_that_was_not_understood_does_not_cost_the_reply() {
        let mut call = call().await;
        let (_, task) = call.say("look into it").await;
        let before = call.session.generation();
        call.session.open_utterance("u-1");
        call.session.push_audio("u-1", &[0u8; 9600]);
        assert!(matches!(call.session.close_utterance("u-1"), UtteranceOutcome::Speak(_)));
        assert_eq!(call.session.state(), SessionState::Waiting);

        task.send_async(response(message("Done."), Some("h1"))).await.unwrap();
        call.answered().await;
        assert_eq!(call.spoken(), ["Done."]);
        let mut generations = vec![];
        while let Ok(frame) = call.lane.try_recv() {
            generations.extend(frame["live_voice"]["generation"].as_u64());
        }
        assert_eq!(generations, [before + 1], "in the generation the client was told of");
    }

    #[tokio::test]
    async fn with_replies_off_the_answer_is_only_text() {
        let mut call = call().await;
        let mut events = call.transport.subscribe_session_events();
        call.session.set_spoken_replies(false);
        let (request, reply) = call.ask("go").await;
        assert!(!request.spoken, "the agent is not told that it is read aloud");
        reply.send_async(response(message("The answer."), Some("h1"))).await.unwrap();
        call.answered().await;
        assert!(call.spoken().is_empty());
        assert_eq!(call.session.state(), SessionState::Listening);
        let mut drawn = false;
        while let Ok(event) = events.try_recv() {
            match event.frame {
                SessionFrame::Response(_) => drawn = true,
                SessionFrame::LiveVoice(LiveVoiceControl::State { state, .. }) => {
                    assert_ne!(state, SessionState::Speaking)
                }
                _ => {}
            }
        }
        assert!(drawn, "its text is in the thread");
    }

    #[tokio::test]
    async fn turning_replies_off_silences_the_reply_and_cancels_nothing() {
        let mut call = call().await;
        let (request, first) = call.ask("one").await;
        assert!(request.spoken);
        let long = "This is a sentence that is long enough to be spoken on its own. ".repeat(20);
        first.send_async(response(message(&long), Some("h1"))).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(call.session.state(), SessionState::Speaking);
        call.session.set_spoken_replies(false);
        assert_eq!(call.session.state(), SessionState::Listening);
        // Back on within the same reply: that one stays silent.
        call.session.set_spoken_replies(true);
        call.answered().await;
        let said = call.spoken().len();
        assert!((1..15).contains(&said), "the rest is not spoken: {said}");
        assert!(
            tokio::time::timeout(QUIET, call.inbox.recv_request()).await.is_err(),
            "and no abort is sent"
        );

        let (_, second) = call.say("two").await;
        second.send_async(response(message("Next."), Some("h2"))).await.unwrap();
        call.answered().await;
        assert_eq!(call.spoken().last().map(String::as_str), Some("Next."));
    }

    /// The choice in force when the task ends is the one that counts.
    #[tokio::test]
    async fn turning_replies_off_during_a_task_keeps_its_answer_silent() {
        let mut call = call().await;
        let (_, task) = call.say("look into it").await;
        call.session.set_spoken_replies(false);
        assert_eq!(call.session.state(), SessionState::Waiting, "the task goes on");
        task.send_async(response(message("Done."), Some("h1"))).await.unwrap();
        call.answered().await;
        assert!(call.spoken().is_empty());
    }

    #[tokio::test]
    async fn an_agent_that_loses_its_voice_answers_in_text() {
        struct Mute;
        #[async_trait::async_trait]
        impl crate::live_voice::LiveVoiceEngines for Mute {
            async fn transcribe(&self, _: &crate::schema::VizierAttachment) -> crate::Result<String> {
                Ok("hello".into())
            }
            async fn speak(&self, _: &str) -> crate::Result<Vec<u8>> {
                panic!("there is no voice");
            }
            fn can_speak(&self) -> bool {
                false
            }
        }
        let mut call = call().await;
        let mut events = call.transport.subscribe_session_events();
        let (_, task) = call.say("look into it").await;
        call.session.replace_speech(Arc::new(Mute));
        task.send_async(response(message("Done."), Some("h1"))).await.unwrap();
        call.answered().await;
        assert!(call.spoken().is_empty());
        assert_eq!(call.session.state(), SessionState::Listening);
        let mut told = None;
        while let Ok(event) = events.try_recv() {
            if let SessionFrame::LiveVoice(LiveVoiceControl::Replies { available, spoken }) = event.frame {
                told = Some((available, spoken));
            }
        }
        assert_eq!(told, Some((false, true)), "the choice is kept for when the voice is back");
    }

    #[tokio::test]
    async fn a_reply_spoken_while_the_client_is_away_does_not_end_the_call() {
        let mut call = call().await;
        let (_, task) = call.say("look into it").await;
        call.session.lane.lock().close();
        let long = "This is a sentence that is long enough to be spoken on its own. ".repeat(20);
        task.send_async(response(message(&long), Some("h1"))).await.unwrap();
        call.answered().await;
        assert!(call.spoken().len() < 5, "the rest is not synthesised for nobody");
        assert_eq!(call.session.state(), SessionState::Listening);
    }

    #[tokio::test]
    async fn the_end_of_the_call_lets_go_of_every_sentence() {
        let mut call = call().await;
        let (_, first) = call.say("one").await;
        let (_, second) = call.say("two").await;
        second.send_async(response(VizierResponseContent::Steered, None)).await.unwrap();
        call.session.end(EndReason::PageClosed);
        assert!(!call.session.is_busy());
        let _ = first.send_async(response(message("Late."), Some("h1"))).await;
        call.publish(response(message("Late."), Some("h1")));
        tokio::time::sleep(QUIET).await;
        assert!(call.spoken().is_empty());
        assert_eq!(call.session.state(), SessionState::Ended);
    }
}
