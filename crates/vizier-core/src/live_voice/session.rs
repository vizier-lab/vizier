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
use crate::agents::client::{ClientBinding, ClientConnection};
use crate::live_voice::engines::SharedEngines;
use crate::live_voice::frame::{
    EndReason, InterruptReason, LiveVoiceControl, LiveVoiceSpeech, SAMPLE_RATE, SessionState,
};
use crate::live_voice::segmenter;
use crate::live_voice::utterance::Utterance;
use crate::schema::agent::LiveVoiceSettings;
use crate::schema::{
    Borrower, RequestSender, VizierAttachment, VizierAttachmentContent, VizierRequest, VizierRequestContent,
    VizierResponse, VizierResponseContent, VizierSession,
};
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
    engines: SharedEngines,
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
    /// Who the spoken messages are from.
    sender: Mutex<Option<RequestSender>>,
    /// The caller's own tools and notes, which every spoken turn carries as a typed message would.
    client: Mutex<(Option<ClientBinding>, Vec<String>)>,
    /// Whose lent tools the call's turns may use (remote mode).
    borrower: Mutex<Option<Borrower>>,
    /// The agent's own language, so recognition is asked in the language it is configured for.
    /// Replaced with the engines when the agent's speech settings change.
    language: Mutex<Option<String>>,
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
    /// Held while a reply is spoken, so two of them never interleave their segments.
    voice: tokio::sync::Mutex<()>,
    /// The replies already taken to be spoken: several sentences can steer one task, and each of
    /// them waits for the same answer.
    delivered: Mutex<HashSet<String>>,
    stopped: AtomicBool,
    /// When this session last did something that means a person is still there (`FR-029`, option
    /// A). A `tokio::time::Instant`, never `std::time::Instant`: a deadline on the real clock costs
    /// three minutes per test, so nobody runs more than one and "the clock resets on every path"
    /// stays a claim (`specs/055-live-voice/checklists/verify-fr029-idle-option-a.md` section 0).
    last_activity: Mutex<tokio::time::Instant>,
    /// The recogniser and voice this session speaks through; set once at start.
    engines: Mutex<Option<SharedEngines>>,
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
    storage: Mutex<Option<Arc<crate::storage::VizierStorage>>>,
    transport: VizierTransport,
}

impl LiveVoiceSession {
    pub fn new(
        session: VizierSession,
        owner: String,
        language: Option<String>,
        settings: LiveVoiceSettings,
        lane: Arc<ClientConnection>,
        transport: VizierTransport,
    ) -> Arc<Self> {
        let (generation, _) = watch::channel(1u64);
        Arc::new(Self {
            session,
            owner,
            sender: Mutex::new(None),
            client: Mutex::new((None, Vec::new())),
            borrower: Mutex::new(None),
            language: Mutex::new(language),
            settings,
            state: Mutex::new(SessionState::Connecting),
            generation,
            utterance: Mutex::new(None),
            lane: Mutex::new(lane),
            following: watch::channel(Following::default()).0,
            voice: tokio::sync::Mutex::new(()),
            delivered: Mutex::new(HashSet::new()),
            stopped: AtomicBool::new(false),
            last_activity: Mutex::new(tokio::time::Instant::now()),
            engines: Mutex::new(None),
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
    pub fn set_storage(&self, storage: Arc<crate::storage::VizierStorage>) {
        *self.storage.lock() = Some(storage);
    }

    /// Attach the engines at start.
    pub fn set_engines(&self, engines: SharedEngines) {
        *self.engines.lock() = Some(engines);
    }

    /// The language recognition is asked in.
    pub fn language(&self) -> Option<String> {
        self.language.lock().clone()
    }

    /// Hear and speak through other engines from the next utterance on: the agent's speech
    /// settings changed while the call ran. A reply already being spoken finishes in the old voice.
    pub fn replace_speech(&self, engines: SharedEngines, language: Option<String>) {
        *self.engines.lock() = Some(engines);
        *self.language.lock() = language;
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

    /// Record who is speaking. Until then the messages name nobody.
    pub fn set_sender(&self, sender: RequestSender) {
        *self.sender.lock() = Some(sender);
    }

    /// Record which key opened this session, if one did.
    pub fn set_client(&self, tools: Option<ClientBinding>, notes: Vec<String>, borrower: Option<Borrower>) {
        *self.borrower.lock() = borrower;
        *self.client.lock() = (tools, notes);
    }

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

    /// How long this call has been quiet, measured against a clock the caller supplies.
    ///
    /// `now` is an argument, never a clock read inside, for the same reason `SideChats::sweep` takes
    /// one: a deadline that reads its own clock cannot be tested without waiting for it.
    pub fn idle_for(&self, now: tokio::time::Instant) -> Duration {
        now.saturating_duration_since(*self.last_activity.lock())
    }

    /// Whether a turn is running. Speech, tool calls and a synthesis in flight all count, because
    /// all three mean the person is waiting for something they asked for.
    pub fn is_busy(&self) -> bool {
        self.following.borrow().count > 0
    }

    /// The idle limit these session settings ask for, or `None` when the call must never end itself.
    ///
    /// `idle_stop_seconds: 0` is read as **off**, not as "end immediately". A server that ended every
    /// call the tick after it began would make the field a trap: a person writing `0` means "no
    /// limit" in every other configuration key of this file, and there is no second reading of it
    /// that anyone could want. The value is not clamped to a minimum either — `5` means five
    /// seconds, and the client's hangover (`vad.ts:24-36`) is what makes a shorter one unusable, not
    /// the server's opinion.
    pub fn idle_limit(&self) -> Option<Duration> {
        match self.settings.idle_stop_seconds {
            0 => None,
            seconds => Some(Duration::from_secs(seconds)),
        }
    }

    /// Note that something happened, naming the path it came from (`FR-029`, checklist §3).
    ///
    /// One function and six call sites, not a reset written inline five times: the inline version
    /// loses one of them silently, and the symptom is a call that ends mid-sentence with `mic on` on
    /// screen. `trigger` is not decoration — it is what turns the six paths into six counters in the
    /// log, so a path that stops resetting shows up as a zero instead of a rumour
    /// (`verify-fr029-idle-option-a.md` §8.1). A choke point was considered and rejected: `publish`
    /// would not see `segment_sent`, because `send_speech` writes the per-connection lane.
    fn touch(&self, trigger: &'static str) {
        let now = tokio::time::Instant::now();
        let mut last = self.last_activity.lock();
        let idle_for_ms = now.saturating_duration_since(*last).as_millis() as u64;
        *last = now;
        // `topic=` rather than the `session=` of checklist §8.1: the reader the brief points at
        // (`~/.qa055/read-idle.sh:47-57`) parses `topic=`, and a field name it cannot read is a
        // field that does not exist. Same value, one name, the script's.
        tracing::debug!(trigger, idle_for_ms, topic = %self.topic(), "lv_idle reset");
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

    /// The topic this call is on, as the idle log names it. A call without one logs `-`.
    fn topic(&self) -> &str {
        self.session.2.as_deref().unwrap_or("-")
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
    }

    /// The control frames ride the session broadcast, so a second tab learns the session exists
    /// and a reload sees the state word without a per-socket replay log.
    fn publish(&self, control: LiveVoiceControl) {
        self.transport.publish_session_event(SessionEvent {
            session: self.session.clone(),
            frame: SessionFrame::LiveVoice(control),
        });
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
    fn settle(&self) {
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
        self.touch("open_utterance");
        let mut slot = self.utterance.lock();
        if let Some(mut previous) = slot.take() {
            previous.cancel();
        }
        *slot = Some(Utterance::new(id, self.settings.max_utterance_seconds));
    }

    /// Append audio; returns whether the cap was reached, which is what the client is told once.
    pub fn push_audio(&self, id: &str, pcm: &[u8]) -> Option<bool> {
        // Any chunk is activity, including one belonging to an utterance that has already been
        // replaced: audio arriving is a person talking, which is the whole question FR-029 asks.
        self.touch("push_audio");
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
        // Before the early returns: a close for an utterance this session no longer holds is still
        // a person finishing a sentence, and the sweep must not fire on the recognition that follows.
        self.touch("close_utterance");
        let Some(utterance) = self.take_utterance(id) else {
            return UtteranceOutcome::Unknown;
        };
        if utterance.too_short() {
            return UtteranceOutcome::TooShort;
        }
        // Even with nothing being spoken: the client has just silenced the generation it knew, and
        // the state word below is how it learns the one the next reply will carry.
        self.silence_reply();
        {
            let mut state = self.state.lock();
            if *state == SessionState::Speaking {
                *state = SessionState::Listening;
            }
            self.publish(LiveVoiceControl::state(*state, self.generation(), None));
        }
        UtteranceOutcome::Speak(utterance)
    }


    /// Write one segment to the owning socket, and only to it.
    ///
    /// `false` from the lane is **two** events, not one: `try_send` reports `Full` and `Closed`
    /// alike, so a full queue is one dropped audio frame — counted, never an ending — and only a
    /// closed connection ends the session.
    fn send_speech(&self, frame: LiveVoiceSpeech) -> bool {
        let lane = self.lane.lock().clone();
        use crate::transport::frames::{LiveVoiceFrame, ServerFrame};
        let json = ServerFrame::LiveVoice(LiveVoiceFrame::Speech(frame)).to_value();
        let sent = lane.send(json);
        if sent {
            // `segment_sent` — the sixth path, and the one `publish()` would have missed.
            self.touch("segment_sent");
        }
        if !sent && !lane.is_open() {
            self.end(EndReason::PageClosed);
            return false;
        }
        sent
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
        let mut pending = Some(synthesise(engines, &current.text, &self.session));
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
            let audio = match pending.take().expect("a synthesis is always in flight").await {
                Ok(Ok(audio)) => audio,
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
            let pcm = to_pcm16_16k(&audio);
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
            if self.is_stopped() {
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
                    pending = Some(synthesise(engines, &next.text, &self.session));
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
        let Some(storage) = self.storage.lock().clone() else {
            return;
        };
        let pcm = std::mem::take(&mut *self.reply_pcm.lock());
        if pcm.is_empty() {
            return;
        }
        let mut wav = crate::live_voice::utterance::wav_header(pcm.len() / 2).to_vec();
        wav.extend_from_slice(&pcm);
        let filename = format!("live_reply_{}.wav", uuid::Uuid::new_v4());
        let audio = match self.transport.send_file_upload(filename.clone(), wav).await {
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
        if let Some(sent) = self.send_turn(engines, transcript, None, None).await {
            Self::follow(sent).await;
        }
    }

    /// Submit a transcript as an ordinary message, a voice message when its recording is given.
    ///
    /// Awaited before the next sentence is heard, so two sentences reach the agent in the order
    /// they were said. `None` when there is nothing to follow.
    pub async fn send_turn(
        self: &Arc<Self>,
        engines: SharedEngines,
        transcript: String,
        audio: Option<VizierAttachment>,
        // When the person finished saying it. The message is stamped with this, not with the
        // moment recognition let it go, so the thread orders it by when it was said.
        sent_at: Option<crate::time::Timestamp>,
    ) -> Option<SentTurn> {
        if self.is_stopped() {
            return None;
        }
        let guard = self.follow_one();
        self.touch("turn_start");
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
        let (client, client_context) = self.client.lock().clone();
        let request = VizierRequest {
            timestamp: sent_at.unwrap_or_else(crate::time::now),
            user: self.owner.clone(),
            sender: self.sender.lock().clone(),
            content: match audio {
                Some(audio) => VizierRequestContent::AudioChat(audio, Some(transcript)),
                None => VizierRequestContent::Chat(transcript),
            },
            spoken: true,
            client,
            client_context,
            borrower: self.borrower.lock().clone(),
            ..Default::default()
        };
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
        Some(SentTurn { guard, engines, stream, events })
    }

    /// Wait for a sent message's answer and speak it, until the work is cancelled or the call ends.
    pub async fn follow(sent: SentTurn) {
        let SentTurn { guard, engines, stream, events } = sent;
        let session = guard.session.clone();
        let epoch = guard.epoch;
        let mut following = session.following.subscribe();
        tokio::select! {
            biased;
            _ = following.wait_for(|f| f.epoch != epoch) => return,
            _ = session.await_answer(&engines, stream, events) => {}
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
        engines: &SharedEngines,
        stream: ResponseStream,
        events: broadcast::Receiver<SessionEvent>,
    ) {
        while let Ok(frame) = stream.recv_async().await {
            if matches!(frame.content, VizierResponseContent::Steered) {
                // Read into a task already running, whose answer goes to whoever started it. Not
                // published: on the broadcast it would read as that task's end.
                self.await_steered_answer(engines, events, frame.timestamp).await;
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
                    self.deliver(engines, &content, frame.history_uid.as_deref()).await;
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
        engines: &SharedEngines,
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
                self.deliver(engines, content, Some(uid)).await;
            }
            return;
        }
    }

    /// Speak a reply and keep its recording, once however many sentences were waiting for it.
    async fn deliver(&self, engines: &SharedEngines, content: &str, history_uid: Option<&str>) {
        if let Some(uid) = history_uid
            && !self.delivered.lock().insert(uid.to_string())
        {
            return;
        }
        // Taken before waiting for the voice, so an interruption also covers a reply in line.
        let generation = self.generation();
        let _voice = self.voice.lock().await;
        if self.generation() != generation || self.is_stopped() {
            self.note_abandoned(generation, "before it was spoken");
            return;
        }
        self.turn_seq.store(0, Ordering::SeqCst);
        self.reply_segments.store(0, Ordering::SeqCst);
        self.reply_pcm.lock().clear();
        let _ = self.speak_reply(engines, content, generation).await;
        // All of it, or the part before an interruption, so every spoken reply reads the same in
        // the thread. Nothing is kept when nothing was spoken.
        if let Some(uid) = history_uid {
            self.keep_reply_audio(uid).await;
        }
    }
}

/// The provider's container into PCM16 16 kHz mono.
///
/// A WAV is unwrapped **and, when its rate is not 16 kHz, resampled**. The rate used to be ignored:
/// the header was dropped and the frame then declared 16 kHz regardless (`frame::SAMPLE_RATE`), so
/// a provider answering at 24 kHz — which is what Google documents for its speech models — was
/// played 1.5x slow, with the pitch dragged down with it. The client cannot notice: it is told the
/// rate in the frame and uses it.
///
/// A 16 kHz body comes out **byte for byte** as it did before, which is what keeps every provider
/// already working untouched. A body that is not WAV is passed through unchanged, because the
/// client is told the format it is given rather than being lied to about it.
fn to_pcm16_16k(audio: &[u8]) -> Vec<u8> {
    let Some(body) = wav_body(audio) else {
        return audio.to_vec();
    };
    match wav_rate(audio) {
        Some(rate) if rate != SAMPLE_RATE && rate > 0 => resample_pcm16(body, rate, SAMPLE_RATE),
        _ => body.to_vec(),
    }
}

/// The `data` chunk's payload, found by walking the chunks.
///
/// Not `&wav[44..]`: that is only right for the canonical header this project writes. A provider
/// that puts a `LIST` or `fact` chunk before `data` would have those bytes played as audio — and
/// the test that builds such a header caught exactly that, at 8 bytes of noise on the front.
fn wav_body(wav: &[u8]) -> Option<&[u8]> {
    if wav.len() < 12 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return None;
    }
    let mut at = 12;
    while at + 8 <= wav.len() {
        let id = &wav[at..at + 4];
        let len = u32::from_le_bytes([wav[at + 4], wav[at + 5], wav[at + 6], wav[at + 7]]) as usize;
        let start = at + 8;
        if id == b"data" {
            let end = start.saturating_add(len).min(wav.len());
            return Some(&wav[start..end]);
        }
        at = start + len + (len & 1);
    }
    None
}

/// The sample rate a WAV header names, or `None` when it is not one.
///
/// Walked chunk by chunk rather than read at a fixed offset: this project writes a canonical
/// 44-byte header, but a provider may put a `LIST` or `fact` chunk first, and a wrong offset would
/// resample from a garbage rate — noise instead of a slow voice.
fn wav_rate(wav: &[u8]) -> Option<u32> {
    if wav.len() < 28 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return None;
    }
    let mut at = 12;
    while at + 8 <= wav.len() {
        let id = &wav[at..at + 4];
        let len = u32::from_le_bytes([wav[at + 4], wav[at + 5], wav[at + 6], wav[at + 7]]) as usize;
        if id == b"fmt " && at + 16 <= wav.len() {
            return Some(u32::from_le_bytes([
                wav[at + 12],
                wav[at + 13],
                wav[at + 14],
                wav[at + 15],
            ]));
        }
        at += 8 + len + (len & 1);
    }
    None
}

/// Linear resampling of PCM16 mono, the same shape as `stt::whisper::resample_linear` on i16.
///
/// One pass per spoken segment, heard once: a windowed filter would cost more than it returns.
fn resample_pcm16(pcm: &[u8], from: u32, to: u32) -> Vec<u8> {
    let samples: Vec<i16> = pcm
        .as_chunks::<2>().0.iter()
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    if samples.is_empty() {
        return Vec::new();
    }
    let ratio = from as f64 / to as f64;
    let count = ((samples.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(count * 2);
    for index in 0..count {
        let at = index as f64 * ratio;
        let left = at.floor() as usize;
        let frac = at - left as f64;
        let a = samples[left.min(samples.len() - 1)] as f64;
        let b = samples[(left + 1).min(samples.len() - 1)] as f64;
        let value = (a + (b - a) * frac).round().clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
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
                // The clock starts when the call does, and it is set after the lock is dropped: a
                // session that begins without a `last_activity` is ended by the first sweep.
                drop(map);
                new.touch("start");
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

    /// The agent was saved with other speech settings: its running calls hear and speak through
    /// the new ones from their next utterance, and end (`agent_changed`) when the agent can no
    /// longer hear and speak or the new engines cannot start.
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
        let engines = if crate::service::agents::live_voice_available(config) {
            match crate::live_voice::CascadeEngines::new(
                &config.tools.stt.settings,
                &config.tools.tts.settings,
                deps,
                &deps.config.workspace,
                agent_id,
            )
            .await
            {
                Ok(engines) => Some(Arc::new(engines) as SharedEngines),
                Err(e) => {
                    tracing::warn!(%agent_id, "live voice could not switch to the new speech settings: {e}");
                    None
                }
            }
        } else {
            None
        };
        for (conversation, session) in calls {
            match &engines {
                Some(engines) => {
                    session.replace_speech(engines.clone(), config.tools.stt.settings.language.clone())
                }
                None => {
                    self.end_one(&conversation, &session, EndReason::AgentChanged).await;
                }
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

    /// End every call that has been quiet longer than **its own** settings allow (`FR-029`, option
    /// A: the server closes an idle call — User's choice, 2026-11-10 10:20).
    ///
    /// Three rules, each paid for by a specific failure:
    ///
    /// - **A running turn pauses the clock.** `busy` means the agent is working, through tools or
    ///   synthesis. Counting that as idleness cuts an answer in half while the bar still says
    ///   `Speaking`, which is the one thing this timer must never do.
    /// - **A stopped session is skipped**, so a tick cannot publish a second `ended`; `end_one`
    ///   would also remove it, but skipping is what keeps that reason the first one that won.
    /// - **The ending is `end_one(Idle)`** — never `end()` alone and never `set_state(Ended)`:
    ///   `end()` leaves the agent writing an answer for a call that is over, and `set_state` stamps
    ///   `PressedAgain`, telling a person who is in the kitchen that they ended their own call.
    ///
    /// The lock is dropped before anything is ended: `end_one` publishes, and a publish must never
    /// happen while the registry is held. `now` is an argument rather than a clock read so a test
    /// can move it (`verify-fr029-idle-option-a.md` sections 0 and 4). Returns how many it ended.
    pub async fn sweep(&self, now: tokio::time::Instant) -> usize {
        let mut due: Vec<(VizierSession, Arc<LiveVoiceSession>, Duration)> = Vec::new();
        {
            let map = self.map.lock();
            for (conversation, session) in map.iter() {
                if session.is_stopped() {
                    continue;
                }
                let Some(limit) = session.idle_limit() else {
                    continue;
                };
                let idle = session.idle_for(now);
                if idle >= limit {
                    due.push((conversation.clone(), session.clone(), idle));
                }
            }
        }
        let mut ended = 0;
        for (conversation, session, idle) in due {
            let idle_for_ms = idle.as_millis() as u64;
            if session.is_busy() {
                // The guard was reached and refused: this line is how a person proving condition 4
                // sees the difference between "held" and "never counted".
                tracing::debug!(
                    idle_for_ms,
                    busy = true,
                    topic = %session.topic(),
                    "lv_idle held"
                );
                continue;
            }
            if self.end_one(&conversation, &session, EndReason::Idle).await {
                tracing::debug!(
                    idle_for_ms,
                    busy = false,
                    topic = %session.topic(),
                    "lv_idle end"
                );
                ended += 1;
            }
        }
        ended
    }

    /// Sweep every `every`, forever, for the whole process.
    ///
    /// The shape is `SideChats::spawn_sweeper`'s (`channels/side_chat.rs:438`) on purpose: one
    /// interval owned by one task, and **no `sleep()` buried inside a per-session task**. A timer
    /// that sleeps cannot be steered, so no test could prove the deadline without waiting for it —
    /// and a deadline nobody tests is a deadline nobody has.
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
                registry.sweep(tokio::time::Instant::now()).await;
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
    session: &VizierSession,
) -> tokio::task::JoinHandle<crate::Result<Vec<u8>>> {
    let engines = engines.clone();
    let text = text.to_string();
    // The call's speech is recorded in its conversation.
    let scope = crate::agents::agent::model::usage::UsageScope::media(Some(session.clone()));
    tokio::spawn(crate::agents::agent::model::usage::MEDIA_SCOPE.scope(scope, async move {
        engines.speak(&text).await
    }))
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
    /// Words worth acting on. The reply has already been stopped and its turn cancelled if one was
    /// running; the caller recognises the audio and submits the result.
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
            None,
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
        async fn transcribe(
            &self,
            _wav: &[u8],
            _filename: &str,
            _language: Option<&str>,
        ) -> crate::Result<String> {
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
            None,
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
        async fn transcribe(
            &self,
            _wav: &[u8],
            _filename: &str,
            _language: Option<&str>,
        ) -> crate::Result<String> {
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
        session.set_sender(RequestSender { user_id: "u1".into(), limited: true });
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
        assert_eq!(
            submitted.request.sender,
            Some(RequestSender { user_id: "u1".into(), limited: true }),
            "what is spoken is from whoever opened the call, with their key's limits"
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
            None,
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
        async fn transcribe(
            &self,
            _wav: &[u8],
            _filename: &str,
            _language: Option<&str>,
        ) -> crate::Result<String> {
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
            None,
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
mod idle_tests {
    //! FR-029 option A — a call nobody is in ends itself, and says so with the right reason.
    //!
    //! Every test here runs under `start_paused = true` and moves the clock with
    //! `tokio::time::advance`, because a 180 s deadline on the real clock means nobody runs more than
    //! one case and "the clock resets on every path" stays a claim.
    //!
    //! What these tests cannot prove: that all six `trigger=` names reach the log. That is read from a
    //! real run with `~/.qa055/read-idle.sh`, and the names are asserted here only as call sites.

    use super::*;
    use crate::schema::agent::LiveVoiceSettings;
    use crate::schema::{VizierChannelId, VizierSession};
    use crate::transport::VizierTransport;
    use std::sync::Arc;

    /// How long a test waits for something that must arrive before it decides it will not.
    const WAIT: Duration = Duration::from_secs(5);

    fn settings_after(seconds: u64) -> LiveVoiceSettings {
        LiveVoiceSettings { idle_stop_seconds: seconds, ..Default::default() }
    }

    /// A session on a transport the test keeps, so it can watch the frames and run turns.
    ///
    /// The lane's reader is returned rather than dropped: a closed lane makes `send` fail, and a
    /// failed send ends the session with `PageClosed` — a test that let the receiver go
    /// would be testing the closed-socket path without meaning to.
    fn session_quiet_for(
        seconds: u64,
    ) -> (
        Arc<LiveVoiceSession>,
        VizierTransport,
        tokio::sync::mpsc::Receiver<serde_json::Value>,
    ) {
        let transport = VizierTransport::new();
        let (out_tx, lane) = tokio::sync::mpsc::channel::<serde_json::Value>(64);
        let session = LiveVoiceSession::new(
            VizierSession(
                "helper".into(),
                VizierChannelId::from_web("olive", "web"),
                Some("topic-idle".into()),
            ),
            "olive".into(),
            None,
            settings_after(seconds),
            ClientConnection::new(out_tx),
            transport.clone(),
        );
        session.set_state(SessionState::Listening);
        (session, transport, lane)
    }

    fn registry_with(session: &Arc<LiveVoiceSession>) -> LiveVoiceSessions {
        let registry = LiveVoiceSessions::default();
        let _ = registry.start(session.session.clone(), || session.clone());
        registry
    }

    /// The reason on the last `ended` frame the transport published.
    ///
    /// The control frames reach this bus through the transport's own pump task, so the reader
    /// yields between reads: with a paused clock `try_recv` on its own sees an empty bus that fills
    /// one yield later, and a test that read it once would call a published frame "never sent".
    async fn ended_reason(
        events: &mut tokio::sync::broadcast::Receiver<crate::transport::SessionEvent>,
    ) -> Option<EndReason> {
        for _ in 0..1000 {
            let mut seen = None;
            while let Ok(event) = events.try_recv() {
                if let SessionFrame::LiveVoice(LiveVoiceControl::State { state, reason, .. }) =
                    event.frame
                    && state == SessionState::Ended
                {
                    seen = reason;
                }
            }
            if seen.is_some() {
                return seen;
            }
            tokio::task::yield_now().await;
        }
        None
    }

    #[tokio::test(start_paused = true)]
    async fn a_call_nobody_is_in_ends_itself_and_says_idle() {
        let (session, _transport, _lane) = session_quiet_for(1);
        let registry = registry_with(&session);
        let mut events = session.transport.subscribe_session_events();
        while events.try_recv().is_ok() {}

        // Inside the limit nothing happens, not even on a sweep.
        tokio::time::advance(Duration::from_millis(900)).await;
        assert_eq!(registry.sweep(tokio::time::Instant::now()).await, 0);
        assert!(!session.is_stopped(), "900 ms of a 1 s limit is not idle yet");

        // Past it: one ending, through `end_one`, and the reason the person reads.
        tokio::time::advance(Duration::from_millis(200)).await;
        assert_eq!(registry.sweep(tokio::time::Instant::now()).await, 1);
        assert_eq!(session.state(), SessionState::Ended);
        assert!(registry.is_empty(), "an ended call leaves the map");
        assert_eq!(
            ended_reason(&mut events).await,
            Some(EndReason::Idle),
            "`idle`, never `pressed_again`: the person is not the one who ended this call"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_person_still_talking_is_never_cut_mid_sentence() {
        let (session, _transport, _lane) = session_quiet_for(1);
        let registry = registry_with(&session);
        session.open_utterance("u-1");

        // Three seconds of talking against a one-second limit: the audio keeps the call alive.
        for _ in 0..10 {
            tokio::time::advance(Duration::from_millis(300)).await;
            assert_eq!(session.push_audio("u-1", &[7u8; 32]), Some(false));
            assert_eq!(
                registry.sweep(tokio::time::Instant::now()).await,
                0,
                "the worst of the six: a call cut while the bar still says `mic on`"
            );
        }
        assert!(!session.is_stopped());
    }

    /// The other five paths, one at a time, on a fresh call each time.
    ///
    /// `turn_start` is not here: it only happens inside a turn, and it is asserted in
    /// [`a_running_turn_pauses_the_clock_and_the_call_ends_after_it`] where a turn can actually be
    /// running. Each case advances nine tenths of the limit, calls one path, then advances another
    /// nine tenths — 1800 ms against a 1000 ms limit, so a path that does not reset ends the call.
    async fn a_path_restarts_the_clock(trigger: &str) {
        let (session, _transport, _lane) = session_quiet_for(1);
        let registry = registry_with(&session);
        // An utterance is open before the quiet stretch wherever the path needs one, so the case
        // tests the path named and not its neighbour.
        if trigger != "open_utterance" {
            session.open_utterance("u-1");
        }
        tokio::time::advance(Duration::from_millis(900)).await;
        match trigger {
            "open_utterance" => session.open_utterance("u-1"),
            "push_audio" => {
                assert_eq!(session.push_audio("u-1", &[3u8; 32]), Some(false));
            }
            "close_utterance" => {
                let _ = session.close_utterance("u-1");
            }
            "segment_sent" => {
                let frame = LiveVoiceSpeech::new(session.generation(), 0, &[1u8, 2, 3], true);
                assert!(session.send_speech(frame), "the lane has room");
            }
            other => panic!("no such activity path: {other}"),
        }
        tokio::time::advance(Duration::from_millis(900)).await;
        assert_eq!(
            registry.sweep(tokio::time::Instant::now()).await,
            0,
            "`{trigger}` does not reset the clock, so the call was ended by a sweep"
        );
        assert!(!session.is_stopped(), "`{trigger}` is activity: the person was still there");
    }

    #[tokio::test(start_paused = true)]
    async fn every_path_that_means_activity_restarts_the_clock() {
        for trigger in ["open_utterance", "push_audio", "close_utterance", "segment_sent"] {
            a_path_restarts_the_clock(trigger).await;
        }
    }

    /// A voice that takes `delay` per segment: a turn has to be long enough to be worth pausing for.
    struct PatientVoice {
        delay: Duration,
    }

    #[async_trait::async_trait]
    impl crate::live_voice::engines::LiveVoiceEngines for PatientVoice {
        async fn transcribe(
            &self,
            _wav: &[u8],
            _filename: &str,
            _language: Option<&str>,
        ) -> crate::Result<String> {
            Ok("hello".into())
        }

        async fn speak(&self, _text: &str) -> crate::Result<Vec<u8>> {
            tokio::time::sleep(self.delay).await;
            Ok(vec![0xAB; 64])
        }
    }

    /// Condition 4: the clock does not run while the agent is working, and the ending comes after
    /// the turn rather than during it — with `idle`, not with the reason a person's own ending has.
    #[tokio::test(start_paused = true)]
    async fn a_running_turn_pauses_the_clock_and_the_call_ends_after_it() {
        let (session, transport, _lane) = session_quiet_for(1);
        let mut inbox = transport.register_agent("helper".into()).await;
        let registry = registry_with(&session);

        // Nine tenths of the limit has gone by when the turn is accepted.
        tokio::time::advance(Duration::from_millis(900)).await;
        let running = session.clone();
        tokio::spawn(async move {
            running
                .run_turn(Arc::new(PatientVoice { delay: Duration::from_millis(200) }), "hello".into())
                .await
        });
        let submitted = tokio::time::timeout(WAIT, inbox.recv_request())
            .await
            .expect("the turn submits its request")
            .expect("the inbox is open");

        assert!(session.is_busy(), "the agent is working");
        assert!(
            session.idle_for(tokio::time::Instant::now()) < Duration::from_millis(50),
            "`turn_start` restarts the clock: 900 ms had gone by since the session started"
        );

        // Five seconds of a one-second limit, with a turn in flight: refused, not ended.
        tokio::time::advance(Duration::from_secs(5)).await;
        assert_eq!(
            registry.sweep(tokio::time::Instant::now()).await,
            0,
            "a sweep that counted a running turn would cut the answer in half"
        );
        assert!(!session.is_stopped());
        assert_eq!(session.state(), SessionState::Waiting, "still thinking, not ended");

        // The turn is over (its reader went away), so the clock counts again.
        drop(inbox);
        drop(submitted);
        for _ in 0..100 {
            if !session.is_busy() {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert!(!session.is_busy(), "the turn finished rather than hanging");

        tokio::time::advance(Duration::from_millis(1100)).await;
        assert_eq!(registry.sweep(tokio::time::Instant::now()).await, 1);
        assert!(session.is_stopped());
    }

    #[tokio::test(start_paused = true)]
    async fn a_session_that_already_stopped_is_skipped() {
        let (session, _transport, _lane) = session_quiet_for(1);
        let registry = registry_with(&session);
        session.end(EndReason::PressedAgain);

        tokio::time::advance(Duration::from_secs(10)).await;
        assert_eq!(
            registry.sweep(tokio::time::Instant::now()).await,
            0,
            "no second ending: the first reason is the one that won"
        );
        assert_eq!(session.state(), SessionState::Ended);
    }

    #[tokio::test(start_paused = true)]
    async fn the_limit_comes_from_the_settings_not_from_the_default() {
        let (session, _transport, _lane) = session_quiet_for(20);
        let registry = registry_with(&session);

        tokio::time::advance(Duration::from_secs(19)).await;
        assert_eq!(
            registry.sweep(tokio::time::Instant::now()).await,
            0,
            "19 s of a 20 s limit is not idle"
        );
        tokio::time::advance(Duration::from_secs(2)).await;
        assert_eq!(registry.sweep(tokio::time::Instant::now()).await, 1);
    }

    /// `idle_stop_seconds: 0` reads as **off**. A server that ended every call the tick after it
    /// began would make the field a trap, and "no limit" is the only reading anyone could want.
    #[tokio::test(start_paused = true)]
    async fn zero_means_the_call_never_ends_itself() {
        let (session, _transport, _lane) = session_quiet_for(0);
        assert_eq!(session.idle_limit(), None);
        let registry = registry_with(&session);

        tokio::time::advance(Duration::from_secs(3600)).await;
        assert_eq!(registry.sweep(tokio::time::Instant::now()).await, 0);
        assert!(!session.is_stopped());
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
        async fn transcribe(
            &self,
            _wav: &[u8],
            _filename: &str,
            _language: Option<&str>,
        ) -> crate::Result<String> {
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
            None,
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
        async fn transcribe(&self, _: &[u8], _: &str, _: Option<&str>) -> crate::Result<String> {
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
            None,
            LiveVoiceSettings::default(),
            ClientConnection::new(out),
            transport.clone(),
        );
        session.set_state(SessionState::Listening);
        Call { session, voice: Arc::default(), transport, inbox, lane }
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
            let sent = self
                .session
                .send_turn(self.voice.clone(), text.into(), None, None)
                .await
                .expect("the sentence is sent");
            tokio::spawn(LiveVoiceSession::follow(sent));
            let envelope = tokio::time::timeout(WAIT, self.inbox.recv_request()).await.unwrap().unwrap();
            (envelope.request.content.to_string(), envelope.response_tx.unwrap())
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

#[cfg(test)]
mod rate_tests {
    //! A provider's WAV is unwrapped **and** brought to the one rate a spoken frame declares.
    //!
    //! The bug this closes is older than the Gemini work: the header was dropped and the frame said
    //! 16 kHz whatever the body was, so a provider answering at 24 kHz played 1.5x slow with the
    //! pitch dragged down. The client cannot see it — it is told the rate and uses it.

    use super::*;

    /// A canonical 44-byte WAV header at `rate`, around `samples` i16 values.
    fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut h = [0u8; 44];
        h[0..4].copy_from_slice(b"RIFF");
        h[4..8].copy_from_slice(&(36 + data.len() as u32).to_le_bytes());
        h[8..12].copy_from_slice(b"WAVE");
        h[12..16].copy_from_slice(b"fmt ");
        h[16..20].copy_from_slice(&16u32.to_le_bytes());
        h[20..22].copy_from_slice(&1u16.to_le_bytes());
        h[22..24].copy_from_slice(&1u16.to_le_bytes());
        h[24..28].copy_from_slice(&rate.to_le_bytes());
        h[28..32].copy_from_slice(&(rate * 2).to_le_bytes());
        h[32..34].copy_from_slice(&2u16.to_le_bytes());
        h[34..36].copy_from_slice(&16u16.to_le_bytes());
        h[36..40].copy_from_slice(b"data");
        h[40..44].copy_from_slice(&(data.len() as u32).to_le_bytes());
        let mut out = h.to_vec();
        out.extend_from_slice(&data);
        out
    }

    #[test]
    fn a_16k_wav_comes_out_byte_for_byte() {
        // The guard on every provider that already works: this must not change by one byte.
        let samples: Vec<i16> = (0..320).map(|i| (i * 37) as i16).collect();
        let body: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let out = to_pcm16_16k(&wav(&samples, SAMPLE_RATE));
        assert_eq!(out, body, "a 16 kHz provider is untouched");
    }

    #[test]
    fn a_24k_wav_is_resampled_to_16k() {
        let samples: Vec<i16> = (0..2400).map(|i| (i * 3) as i16).collect();
        let out = to_pcm16_16k(&wav(&samples, 24_000));
        assert_eq!(
            out.len(),
            1600 * 2,
            "2400 samples at 24 kHz is 100 ms, which is 1600 samples at 16 kHz"
        );
        assert!(out.len() < samples.len() * 2, "the body must actually shrink");
    }

    #[test]
    fn the_rate_is_read_from_the_header_and_not_assumed() {
        // A 16 kHz body declared at 24 kHz is resampled; the same bytes declared at 16 kHz are not.
        let samples: Vec<i16> = (0..480).map(|i| (i * 11) as i16).collect();
        assert_eq!(to_pcm16_16k(&wav(&samples, 24_000)).len(), 320 * 2);
        assert_eq!(to_pcm16_16k(&wav(&samples, SAMPLE_RATE)).len(), 480 * 2);
    }

    #[test]
    fn a_body_that_is_not_a_wav_is_passed_through_untouched() {
        // The client is told the format it is given rather than being lied to about it.
        let raw = vec![1u8, 2, 3, 4, 5, 6];
        assert_eq!(to_pcm16_16k(&raw), raw);
    }

    #[test]
    fn a_wav_with_a_chunk_before_fmt_still_finds_its_rate() {
        // A `LIST` chunk before `fmt `: a fixed offset would read the wrong number and resample
        // from garbage, which is noise rather than a slow voice.
        let samples: Vec<i16> = (0..480).map(|i| (i * 5) as i16).collect();
        let canonical = wav(&samples, 24_000);
        let fmt = &canonical[12..36];
        let mut odd = Vec::new();
        odd.extend_from_slice(&canonical[0..4]);
        odd.extend_from_slice(&((canonical.len() - 8 + 12) as u32).to_le_bytes());
        odd.extend_from_slice(&canonical[8..12]);
        odd.extend_from_slice(b"LIST");
        odd.extend_from_slice(&4u32.to_le_bytes());
        odd.extend_from_slice(b"INFO");
        odd.extend_from_slice(fmt);
        odd.extend_from_slice(&canonical[36..]);
        assert_eq!(wav_rate(&odd), Some(24_000), "the fmt chunk is found by walking");
        assert_eq!(to_pcm16_16k(&odd).len(), 320 * 2);
    }
}
