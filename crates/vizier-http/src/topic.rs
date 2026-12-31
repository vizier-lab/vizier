//! One person's live connection to one conversation, independent of how frames travel.
//!
//! The WebSocket handler and the desktop app's IPC both drive a [`TopicConnection`]: frames
//! the client sends go to [`TopicConnection::handle_inbound`], and everything the engine
//! pushes (a turn's frames, detached scripts, reactions, client tool calls) arrives on the
//! `out` channel given to [`TopicConnection::open`].

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use tokio::sync::{broadcast, mpsc};
use vizier_core::{
    agents::client::{
        ClientConnection, declare,
        host::{ClientHosts, HostError, HostRecord},
    },
    auth::Principal,
    live_voice::frame::{CallClient, SentenceExtras},
    schema::{
        Borrower, VizierAttachmentContent, VizierChannelId, VizierRequest, VizierRequestContent, VizierSession,
    },
    service::{ServiceError, files},
    speech::{self, SpeechPlace},
    storage::agent::AgentStorage,
    storage::user::UserStorage,
    transport::{
        SessionEvent, SessionFrame, VizierTransport,
        frames::{ClientToolCall, LiveVoiceFrame, ServerFrame, TopicFrame},
    },
};

use crate::{
    api::v1::agents::channel::{
        ClientLimits, WebSocketReactionMessage, answer_turn, bind_client_tools, check_client_context,
        check_client_event, client_call_state, client_error, client_tool_result, question_error, spawn_delivery, takes_client_tools, ui_page_state, webui_reaction,
    },
    state::HTTPState,
};

/// What the server decides about a person's message, whatever the client sent.
///
/// A message starts a fresh background chain, so the depth is never the client's to set. Its time is
/// the server's clock on receipt, on every channel: a client's own value would misorder history and
/// move the cutoff it is compared with. The field stays required
/// on input so existing clients keep working. So does `user`: the agent is told that name and history
/// keeps it, so it is always the signed-in person's.
fn stamp_on_receipt(request: &mut vizier_core::schema::VizierRequest, principal: &Principal) {
    request.user = principal.username.clone();
    request.sender = Some(principal.as_sender());
    request.background_depth = 0;
    request.timestamp = vizier_core::time::now();
    // Set by the caller from the frame itself, never read out of it.
    request.client_timestamp = None;
    // Only a running turn's round boundary marks a message as read mid-turn.
    request.mid_turn = false;
    // Only a consultation request carries a chain of consulting agents.
    request.consultation_chain.clear();
    // Only the trigger service starts a trigger run.
    request.trigger = None;
    request.scheduled_task = None;
    // Only a live voice session marks a message as spoken; a typed one never is.
    request.spoken = false;
    // Only a platform reader says whether a sender is proven.
    request.verified = None;
    request.app_origin = None;
    // Set by the socket from its own caller.
    request.borrower = None;
}

/// The words of a `client_error` frame, for a call: it has no message in the thread to mark.
fn refusal_words(refused: &serde_json::Value) -> String {
    refused["client_error"]["message"].as_str().unwrap_or("the message was refused").to_string()
}

/// Whether this caller is a person on a device of their own, who may lend that device's tools to
/// their conversation and borrow another's. An API key speaks for a program, so it does neither.
fn on_own_device(principal: &Principal) -> bool {
    use vizier_core::auth::AuthMethod;
    matches!(principal.method, AuthMethod::Jwt | AuthMethod::Desktop)
}

/// What a device says about lending its tools (`client_host`).
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum HostRequest {
    On(HostOn),
    Beat { host_id: String },
    Off { host_id: String },
}

#[derive(serde::Deserialize)]
struct HostOn {
    host_id: String,
    name: String,
    lends: Vec<String>,
    client_tools: Vec<declare::ClientToolDeclaration>,
    #[serde(default)]
    client_categories: Vec<declare::ClientCategoryDeclaration>,
    /// Take over from another device.
    #[serde(default)]
    replace: bool,
}

fn host_refusal(refused: HostError) -> serde_json::Value {
    match refused {
        HostError::Invalid(message) => client_error("invalid_host", None, message),
        HostError::Taken(name) => {
            client_error("host_taken", None, format!("remote mode is on for this conversation on {name}"))
        }
        HostError::Unknown => client_error("host_unknown", None, "this device is not the conversation's host"),
        HostError::State(e) => {
            tracing::warn!("remote mode could not be changed: {e}");
            client_error("host_failed", None, "remote mode could not be changed; try again")
        }
    }
}

/// The conversation this caller means by `channel_id`.
///
/// It is the person's, whether they signed in or sent an API key. A scoped key is handed to an
/// outside system, so it must not open its owner's other conversations: it gets channels of its
/// own, still listed as the owner's.
fn conversation_channel(principal: &Principal, channel_id: &str) -> VizierChannelId {
    match &principal.method {
        vizier_core::auth::AuthMethod::ApiKey { scoped: true, key_id, .. } => VizierChannelId::from_web(
            &principal.username,
            &format!("key-{}-{channel_id}", key_id.as_deref().unwrap_or_default()),
        ),
        _ => VizierChannelId::from_web(&principal.username, channel_id),
    }
}

/// Whether this caller owns that call.
///
/// The name alone is not enough: an API key carries its owner's username, so two keys of one person
/// would look like the same owner and could interrupt and end each other's session in a shared
/// conversation. The key id is what separates them, and a person signed
/// in normally has none, so a person's session and a key's session can never be confused either way
/// round. Extracted from the socket arm so this rule can be asserted without an `HTTPState`.
fn owns_session(
    session: &vizier_core::live_voice::LiveVoiceSession,
    principal: &vizier_core::auth::Principal,
) -> bool {
    session.owner == principal.username
        && session.key_origin().map(|origin| origin.key_id)
            == principal.method.key_id().map(str::to_string)
}

/// Whether the key behind this caller has passed its expiry.
///
/// Only an API key can lapse; a person's session has no expiry to pass.
fn key_lapsed(principal: &vizier_core::auth::Principal) -> bool {
    match &principal.method {
        vizier_core::auth::AuthMethod::ApiKey { expires_at, .. } => {
            expires_at.is_some_and(|at| at <= vizier_core::time::now())
        }
        _ => false,
    }
}

pub struct TopicConnection {
    session: VizierSession,
    /// The caller and the service layer, for what a single turn has to be allowed again.
    principal: Principal,
    services: vizier_core::service::Services,
    transport: VizierTransport,
    storage: Arc<vizier_core::storage::VizierStorage>,
    limits: ClientLimits,
    connection: Arc<ClientConnection>,
    /// The call this socket ended last, which may still be owed the words of what was just said.
    ended_call: std::sync::Mutex<Option<Arc<vizier_core::live_voice::LiveVoiceSession>>>,
    /// Where this process finds the socket a request names; the binding holds only its id.
    connections: vizier_core::agents::client::ClientConnections,
    /// Which device lends its tools to which conversation.
    hosts: ClientHosts,
    /// This socket is the conversation's host, as far as it knows: its close is then told.
    hosting: AtomicBool,
    /// The shared question service: a submission is validated
    /// and claimed through it before a turn is queued.
    questions: Arc<vizier_core::questions::Questions>,
    client_rx: Option<mpsc::Receiver<serde_json::Value>>,
    events: Option<broadcast::Receiver<SessionEvent>>,
    out: flume::Sender<serde_json::Value>,
    /// This socket's answer to the conversation's page checks (spec 063, contracts/
    /// verify-protocol.md): subscribed while the socket is open.
    verifier: Option<vizier_core::ui_pages::verify::VerifyResponder>,
}

/// The engine-to-client half of a [`TopicConnection`]; `run` ends when `out` is dropped.
pub struct TopicOutbound {
    session: VizierSession,
    transport: VizierTransport,
    storage: Arc<vizier_core::storage::VizierStorage>,
    limits: ClientLimits,
    connection: Arc<ClientConnection>,
    client_rx: mpsc::Receiver<serde_json::Value>,
    events: broadcast::Receiver<SessionEvent>,
    out: flume::Sender<serde_json::Value>,
}

impl TopicConnection {
    pub async fn open(
        state: &HTTPState,
        principal: &Principal,
        agent_id: &str,
        channel_id: &str,
        topic_id: &str,
        out: flume::Sender<serde_json::Value>,
    ) -> Result<Self, ServiceError> {
        let limits = ClientLimits {
            events: state.client_events.clone(),
            state_saves: state.client_state_saves.clone(),
        };
        Self::open_on(&state.deps, limits, principal, agent_id, channel_id, topic_id, out).await
    }

    /// [`TopicConnection::open`] on the engine's dependencies, for a gateway without the HTTP
    /// state; `limits` are that gateway's.
    pub async fn open_on(
        deps: &vizier_core::dependencies::VizierDependencies,
        limits: ClientLimits,
        principal: &Principal,
        agent_id: &str,
        channel_id: &str,
        topic_id: &str,
        out: flume::Sender<serde_json::Value>,
    ) -> Result<Self, ServiceError> {
        let services = vizier_core::service::Services::new(deps.clone());
        vizier_core::service::topics::authorize_topic(&services, principal, agent_id, channel_id)
            .await?;

        let session = VizierSession(
            agent_id.to_string(),
            conversation_channel(principal, channel_id),
            Some(topic_id.to_string()),
        );
        // The client tool calls' frames, as JSON values: the engine has no socket types.
        let (client_tx, client_rx) = mpsc::channel::<serde_json::Value>(64);
        // This connection's end of the client tool calls made to it. Closed with the
        // connection, which fails every call still waiting on it with `client_disconnected`.
        let connection = ClientConnection::new(client_tx);

        // Calls deferred while no client was here are this connection's to deliver first.
        spawn_delivery(&deps.storage, &deps.transport, &session, &connection, None);

        // A dialog still open survives a reload or a second tab: the asks are replayed from
        // storage, so nothing about a live ask is held only in the process that asked.
        if let Ok(asks) = vizier_core::storage::question::SensitiveAskStorage::sensitive_asks(
            &*deps.storage,
            &session,
            vizier_core::questions::model::AskState::Open,
        )
        .await
        {
            for ask in asks {
                deps
                    .transport
                    .publish_session_event(vizier_core::transport::SessionEvent {
                        session: session.clone(),
                        frame: vizier_core::transport::SessionFrame::SensitiveAsk(ask),
                    });
            }
        }

        // Background job changes, reactions, and the frames of every turn on this session: the
        // ones a background report woke and the ones a person started from any connection,
        // this one included. A turn's frames are published only there, so nothing arrives twice.
        let events = deps.transport.subscribe_session_events();

        // Which device lends its tools here, if any. Read after subscribing, so no change between
        // the two is missed.
        let hosts = ClientHosts::new(deps.transport.bus());
        if let Some(host) = hosts.get(&session).await {
            connection.send(ServerFrame::ClientHost(host.view()).to_value());
        }

        // A check is sent to this socket only (the bus request reached it), never published.
        let verifier = {
            let out = out.clone();
            vizier_core::ui_pages::verify::VerifyResponder::start(&deps.transport, &session, move |frame| {
                out.try_send(frame).is_ok()
            })
            .await
        };

        Ok(Self {
            session,
            principal: principal.clone(),
            services,
            transport: deps.transport.clone(),
            storage: deps.storage.clone(),
            limits,
            connection,
            ended_call: Default::default(),
            connections: deps.client_connections.clone(),
            hosts,
            hosting: AtomicBool::new(false),
            questions: deps.questions.clone(),
            client_rx: Some(client_rx),
            events: Some(events),
            out,
            verifier,
        })
    }

    /// Takes the outbound half; call once, then drive `run()` next to `handle_inbound`.
    pub fn outbound(&mut self) -> Option<TopicOutbound> {
        Some(TopicOutbound {
            session: self.session.clone(),
            transport: self.transport.clone(),
            storage: self.storage.clone(),
            limits: self.limits.clone(),
            connection: self.connection.clone(),
            client_rx: self.client_rx.take()?,
            events: self.events.take()?,
            out: self.out.clone(),
        })
    }

    pub fn close(&self) {
        self.connection.close();
        self.connections.remove(&self.connection.id);
        if self.hosting.swap(false, Ordering::SeqCst)
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let (hosts, transport) = (self.hosts.clone(), self.transport.clone());
            let (session, connection) = (self.session.clone(), self.connection.id.clone());
            runtime.spawn(async move {
                if let Some(host) = hosts.offline(&session, &connection).await {
                    transport.publish_session_event(SessionEvent {
                        session,
                        frame: SessionFrame::ClientHost(host.view()),
                    });
                }
            });
        }
        if let Some(verifier) = &self.verifier {
            verifier.close();
        }
    }

    /// Whose lent tools a message from this socket may use.
    fn borrower(&self) -> Option<Borrower> {
        on_own_device(&self.principal).then(|| Borrower {
            user_id: self.principal.user_id.clone(),
            connection_id: self.connection.id.clone(),
        })
    }

    /// A `client_host` frame: this device starts, keeps up or stops lending its tools to the
    /// conversation. `Err` is the `client_error` frame to send back.
    async fn client_host(&self, payload: &serde_json::Value) -> Result<(), serde_json::Value> {
        if !on_own_device(&self.principal) {
            return Err(client_error("host_forbidden", None, "only a person signed in on their own device can use remote mode"));
        }
        let host = match serde_json::from_value::<HostRequest>(payload.clone()) {
            Ok(HostRequest::On(on)) => self.start_hosting(on).await?.view(),
            Ok(HostRequest::Beat { host_id }) => {
                self.hosts.beat(&self.session, &host_id, &self.connection.id).await.map_err(host_refusal)?.view()
            }
            Ok(HostRequest::Off { host_id }) => {
                let ended = self
                    .hosts
                    .release(&self.session, &host_id, &self.principal.user_id)
                    .await
                    .map_err(host_refusal)?;
                let Some(ended) = ended else { return Ok(()) };
                self.revoke(&ended).await;
                ended.view_off()
            }
            Err(e) => return Err(client_error("invalid_host", None, format!("the frame is not a client_host frame: {e}"))),
        };
        self.transport.publish_session_event(SessionEvent {
            session: self.session.clone(),
            frame: SessionFrame::ClientHost(host),
        });
        Ok(())
    }

    async fn start_hosting(&self, on: HostOn) -> Result<HostRecord, serde_json::Value> {
        let mut tools = on.client_tools;
        declare::drop_retired(&mut tools);
        declare::validate(&tools, &on.client_categories).map_err(|e| e.frame())?;
        let binding = self.connections.bind(&self.connection, tools, on.client_categories);
        let record = HostRecord::new(on.host_id, self.principal.user_id.clone(), on.name, on.lends, binding)
            .map_err(host_refusal)?;
        // Before the record is there: a turn that finds it may call at once.
        self.connection.lend();
        match self.hosts.claim(&self.session, record.clone(), on.replace).await {
            Ok(before) => {
                self.hosting.store(true, Ordering::SeqCst);
                if let Some(before) = before.filter(|b| b.binding.connection_id != self.connection.id) {
                    self.revoke(&before).await;
                }
                Ok(record)
            }
            Err(refused) => {
                self.connection.revoke();
                Err(host_refusal(refused))
            }
        }
    }

    /// End what a host still does for other devices, wherever its socket is.
    async fn revoke(&self, host: &HostRecord) {
        if let Some(link) = self.connections.link(&host.binding, self.transport.bus()) {
            link.revoke().await;
        }
    }

    /// One live voice action.
    ///
    /// Everything here is authorised exactly like a chat message on the same socket: the session
    /// belongs to the principal that started it, and everybody else is told it is active rather
    /// than being allowed to end it.
    pub async fn handle_live_voice(&self, key: &str, frame: serde_json::Value) {
        use vizier_core::live_voice::frame::{ClientAction, EndReason, LiveVoiceControl, SessionState};

        let Some(action) = ClientAction::parse(key, &frame) else {
            self.send_live_voice(LiveVoiceControl::Error {
                kind: EndReason::ProviderFailed,
                message: "the frame did not match the live voice contract".into(),
            });
            return;
        };
        let sessions = self.services.deps().live_voice.clone();

        // Every action but `start` needs the session the caller owns.
        // Who owns this call. The name alone is not enough: an API key carries its owner's
        // username, so two keys of one person would look like the same owner and could interrupt
        // and end each other's session in a shared conversation.
        // The key id is what separates them, and a person signed in normally has none, so their
        // session and a key's session can never be confused either way round.
        let owned = |session: &vizier_core::live_voice::LiveVoiceSession| {
            owns_session(session, &self.principal)
        };

        // T110/FR-063: a key past its expiry ends the call it opened. The door already refuses an
        // expired key — the storage lookup filters them — so what is left is a session opened while
        // the key was valid and still running when it lapses. Checked when a frame arrives rather
        // than by a timer, so the call ends at the next frame rather than on the exact second: the
        // alternative is a timer per session for a rare event, and a client that has gone quiet is
        // not talking to anyone anyway.
        if key_lapsed(&self.principal)
            && let Some(session) = sessions.get(&self.session).filter(|s| owned(s))
                && session.key_origin().is_some() {
                    // The same ending the revoke hook uses (T110 round 1): `end_one` cancels the
                    // running turn before it stops the session. Twice now this path has been the
                    // one that forgot a step, so it no longer steps at all — it calls the one
                    // function both endings share.
                    sessions.end_one(&self.session, &session, EndReason::KeyExpired).await;
                }

        match action {
            ClientAction::Start(start) => {
                // FR-064, first: a key that no longer exists may not start anything.
                //
                // `key_lapsed` above reads the principal, and the principal is stamped once when
                // the socket opens - so a key revoked while this socket stayed open still looks
                // like a caller here. Without this, revoke then start on the same socket builds a new
                // call out of a credential that is gone.
                //
                // Checked in the `start` arm and not per frame: `key_lapsed` runs on every audio
                // frame (one every 20 ms) and a storage read there would put the database in the
                // audio path. A running call whose key is revoked already has its own path -
                // `end_owned_by_key`, from `delete_api_key`.
                //
                // A failed lookup refuses: an unreadable key list is not proof the key is there.
                if let vizier_core::auth::AuthMethod::ApiKey {
                    key_id: Some(key_id),
                    ..
                } = &self.principal.method
                {
                    let still_there = self
                        .storage
                        .list_api_keys(&self.principal.user_id)
                        .await
                        .map(|keys| keys.iter().any(|key| &key.id == key_id))
                        .unwrap_or(false);
                    if !still_there {
                        // The reason the scoped-key refusal uses: what is gone is the permission,
                        // not the provider.
                        self.send_live_voice(LiveVoiceControl::Error {
                            kind: EndReason::PermissionWithdrawn,
                            message: "this key is no longer valid, so it cannot start a call"
                                .into(),
                        });
                        return;
                    }
                }
                // T102: the audio description is asked for, not assumed. This runs before the
                // registry is read or written and before any state changes, so a client asking for
                // a carrier this release does not speak leaves nothing behind — no session, no
                // half-open microphone, no state word.
                //
                // The kind is `ProviderFailed` for consistency with the other refusals in this
                // file, all of which are contract violations. It is a poor name for this one; a
                // dedicated `unsupported_audio` variant is the honest fix and is not added here
                // without the Lead's word.
                let description = start.description();
                if let Err(reason) = description.check() {
                    self.send_live_voice(LiveVoiceControl::Error {
                        kind: EndReason::UnsupportedAudio,
                        message: reason,
                    });
                    return;
                }
                let client = match self.check_client(start.client) {
                    Ok(said) => said,
                    Err(message) => {
                        self.send_live_voice(LiveVoiceControl::Error { kind: EndReason::ProviderFailed, message });
                        return;
                    }
                };
                let config = self.services.deps().storage.get_agent(&self.session.0).await.ok().flatten();
                let local_speech = self.services.deps().config.local_speech;
                let places = config
                    .as_ref()
                    .map(|config| (speech::hears(config, local_speech), speech::speaks(config, local_speech)));
                if places.is_some_and(|(hears, _)| hears == SpeechPlace::Device) && !start.device.hears {
                    self.send_live_voice(LiveVoiceControl::Error {
                        kind: EndReason::OnDeviceOnly,
                        message: "this agent listens on your own computer; call it from the Vizier desktop app".into(),
                    });
                    return;
                }
                if let Some(existing) = sessions.get(&self.session).filter(|call| {
                    // One that ended without being cleared away is no reason to refuse a new one.
                    if call.is_stopped() {
                        sessions.remove(&self.session, call);
                    }
                    !call.is_stopped()
                }) {
                    if owned(&existing) {
                        // Idempotent: the same person pressing start on a reconnected socket
                        // re-binds the lane, which is what keeps the session from going silent.
                        existing.rebind(self.connection.clone());
                        existing.set_client(client);
                        if let Some((hears, speaks)) = places {
                            existing.share_with(start.device, hears, speaks);
                        }
                        existing.settle();
                        existing.set_spoken_replies(start.spoken_replies);
                        return;
                    }
                    self.send_live_voice(LiveVoiceControl::Error {
                        kind: EndReason::ProviderFailed,
                        message: "a live voice session is already active on this conversation".into(),
                    });
                    return;
                }

                let (Some(config), Some((hears, speaks))) = (config, places) else {
                    self.send_live_voice(LiveVoiceControl::Error {
                        kind: EndReason::AgentChanged,
                        message: "the agent is not available".into(),
                    });
                    return;
                };
                if hears == SpeechPlace::Off {
                    // An agent that cannot hear holds no call; the frame is ignored and the socket
                    // stays open.
                    return;
                }
                let settings = config.tools.live_voice.settings.clone();
                // A call hears and speaks through the agent's own Speech-to-Text and
                // Text-to-Speech settings, and logs which ones it runs with.
                let stt = config.tools.stt.settings.clone();
                let tts = config.tools.tts.settings.clone();
                tracing::info!(
                    agent_id = %self.session.0,
                    stt_provider = ?stt.provider,
                    stt_model = stt.model.as_deref().unwrap_or("-"),
                    hears = ?hears,
                    speaks = ?speaks,
                    tts_provider = ?tts.provider,
                    tts_model = tts.model.as_deref().unwrap_or("-"),
                    tts_voice = tts.voice.as_deref().unwrap_or("-"),
                    "live voice engines chosen for this call"
                );
                let engines =
                    vizier_core::live_voice::AgentSpeech::of_call(self.services.deps(), &self.session, &config);
                // T095-T097: one call per person, across conversations. Starting here
                // moves the one that is running elsewhere instead of leaving two behind. This runs
                // last, so a start that cannot begin does not kill a call that is already working.
                if let Some(previous) = sessions
                    .move_owned_elsewhere(
                        &self.session,
                        &self.principal.username,
                        self.principal.method.key_id(),
                    )
                    .await
                {
                    debug_assert_eq!(previous.state(), SessionState::Ended);
                }
                let session = sessions
                    .start(self.session.clone(), || {
                        vizier_core::live_voice::LiveVoiceSession::new(
                            self.session.clone(),
                            self.principal.username.clone(),
                            settings,
                            self.connection.clone(),
                            self.transport.clone(),
                        )
                    })
                    .unwrap_or_else(|existing| existing);
                session.set_engines(engines);
                session.set_storage(self.storage.clone(), self.services.deps().file_manager.clone());
                session.share_with(start.device, hears, speaks);
                session.set_description(description);
                session.set_client(client);
                // T110: remember which key opened this call, so revoking or lapsing it can end the
                // call later. `None` for a person signed in through the WebUI or the desktop app.
                session.set_key_origin(match &self.principal.method {
                    vizier_core::auth::AuthMethod::ApiKey { key_id, expires_at, .. } => {
                        Some(vizier_core::live_voice::KeyOrigin {
                            key_id: key_id.clone().unwrap_or_default(),
                            expires_at: *expires_at,
                        })
                    }
                    _ => None,
                });
                session.set_state(SessionState::Listening);
                session.set_spoken_replies(start.spoken_replies);
            }
            ClientAction::Audio(audio) => {
                let Some(session) = sessions.get(&self.session).filter(|s| owned(s)) else {
                    return;
                };
                // T015: a little over one chunk (~6.3 KB of base64) is the most a frame may carry.
                // Anything larger is refused outright rather than buffered, so a client cannot make
                // the server hold an unbounded utterance one frame at a time.
                // T102: a chunk that is not in the description the session declared is refused
                // rather than decoded as if it were. One bad frame is not a reason to take the
                // microphone away, so the session stays exactly as it was — listening.
                if let Err(reason) = session.description().accepts(audio.sample_rate, &audio.format)
                {
                    self.send_live_voice(LiveVoiceControl::Error {
                        kind: EndReason::UnsupportedAudio,
                        message: reason,
                    });
                    return;
                }
                if audio.base64.len() > vizier_core::live_voice::MAX_AUDIO_FRAME_BASE64 {
                    self.send_live_voice(LiveVoiceControl::Error {
                        kind: EndReason::ProviderFailed,
                        message: "an audio chunk was larger than one chunk of the contract".into(),
                    });
                    return;
                }
                let pcm = match base64::Engine::decode(
                    &base64::engine::general_purpose::STANDARD,
                    &audio.base64,
                ) {
                    Ok(pcm) => pcm,
                    Err(_) => return,
                };
                // The cap closes the utterance the way a spoken end would: the same decision runs,
                // so a long answer cannot leave the session capturing forever.
                if session.push_audio(&audio.utterance_id, &pcm) == Some(true)
                    && let vizier_core::live_voice::UtteranceOutcome::Speak(utterance) = session.close_utterance(&audio.utterance_id) {
                        self.drive_utterance(session, utterance, None).await;
                    }
            }
            ClientAction::UtteranceEnd(end) => {
                let Some(session) = sessions.get(&self.session).filter(|s| owned(s)) else {
                    return;
                };
                // The reply being spoken stops only now, because while the person speaks the agent
                // is meant to keep speaking. The work goes on and reads the sentence. A burst too
                // short to be a word stops nothing; that decision lives in the session, not here.
                match session.close_utterance(&end.utterance_id) {
                    vizier_core::live_voice::UtteranceOutcome::Unknown => {}
                    vizier_core::live_voice::UtteranceOutcome::TooShort => {
                        self.send_live_voice(LiveVoiceControl::Transcript {
                            utterance_id: end.utterance_id.clone(),
                            text: String::new(),
                            submitted: false,
                            carried: false,
                        });
                    }
                    vizier_core::live_voice::UtteranceOutcome::Speak(utterance) => {
                        self.drive_utterance(session, utterance, Some(end.extras)).await;
                    }
                }
            }
            ClientAction::UtteranceText(said) => {
                use vizier_core::live_voice::Words;
                let words = match said.error {
                    Some(_) => Words::Failed("the computer could not recognise that; say it again".into()),
                    None if said.text.trim().is_empty() => Words::Nothing,
                    None => Words::Text(said.text),
                };
                // The words of the last sentence may come after the person hung up.
                let ended = self.ended_call.lock().ok().and_then(|call| call.clone());
                for call in sessions.get(&self.session).filter(|s| owned(s)).into_iter().chain(ended) {
                    if call.device_heard(&said.utterance_id, words.clone()).await {
                        return;
                    }
                }
            }
            ClientAction::SpeechStart(start) => {
                let Some(session) = sessions.get(&self.session).filter(|s| owned(s)) else {
                    return;
                };
                // The start of speech interrupts nothing (C8): it opens the utterance the audio
                // that follows belongs to, and the agent keeps talking. The interruption happens
                // when this utterance ends, in the arm above.
                session.open_utterance(&start.utterance_id);
            }
            ClientAction::Interrupt(interrupt) => {
                let Some(session) = sessions.get(&self.session).filter(|s| owned(s)) else {
                    return;
                };
                // C7 deferred the interrupt *control* to the backlog, so a `button` reason is a
                // client that has not caught up: it is treated exactly like the spoken
                // interruption rather than as a third behaviour. `typed` remains, for a surface
                // that still has a text field: it stops the audio and the session stays live.
                // With nothing running either costs nothing.
                let reason = match interrupt.reason {
                    Some(vizier_core::live_voice::InterruptReason::Typed) => {
                        vizier_core::live_voice::InterruptReason::Typed
                    }
                    _ => vizier_core::live_voice::InterruptReason::BargeIn,
                };
                session.abort_turn(reason).await;
            }
            ClientAction::Replies(replies) => {
                if let Some(session) = sessions.get(&self.session).filter(|s| owned(s)) {
                    session.set_spoken_replies(replies.spoken);
                }
            }
            ClientAction::Stop => {
                let Some(session) = sessions.get(&self.session).filter(|s| owned(s)) else {
                    return;
                };
                session.end(EndReason::PressedAgain);
                sessions.remove(&self.session, &session);
                if let Ok(mut ended) = self.ended_call.lock() {
                    *ended = Some(session);
                }
            }
        }
    }

    /// Whether this caller holds a scoped key, which opens this socket for live voice alone.
    fn live_voice_only(&self) -> bool {
        matches!(self.principal.method, vizier_core::auth::AuthMethod::ApiKey { scoped: true, .. })
    }

    /// What this caller may declare. A scoped key declares no tools: it could not answer a call to
    /// one.
    fn own_client(&self, said: CallClient) -> CallClient {
        match self.live_voice_only() {
            true => CallClient { client_context: said.client_context, ..Default::default() },
            false => said,
        }
    }

    /// What a call's client says of itself as it starts, or why it is refused.
    fn check_client(&self, said: CallClient) -> Result<CallClient, String> {
        let said = self.own_client(said);
        let mut request = VizierRequest {
            content: VizierRequestContent::Chat(String::new()),
            client_tools: said.client_tools.clone(),
            client_categories: said.client_categories.clone(),
            client_context: said.client_context.clone(),
            ..Default::default()
        };
        check_client_context(&mut request)
            .and_then(|()| bind_client_tools(&mut request, &self.connection, &self.connections))
            .map_err(|refused| refusal_words(&refused))?;
        Ok(said)
    }

    /// The message a sentence will be, without its words, checked as a typed one is. `Err` is why it
    /// is refused, in the words a typed message is refused with.
    async fn sentence(
        &self,
        session: &vizier_core::live_voice::LiveVoiceSession,
        extras: SentenceExtras,
    ) -> Result<VizierRequest, String> {
        let mut extras = match self.live_voice_only() {
            true => SentenceExtras { client: self.own_client(extras.client), ..Default::default() },
            false => extras,
        };
        if extras.client.is_empty() {
            extras.client = session.client();
        }
        let client = extras.client.clone();
        let mut request = VizierRequest {
            content: VizierRequestContent::Chat(String::new()),
            client_tools: extras.client.client_tools,
            client_categories: extras.client.client_categories,
            client_context: extras.client.client_context,
            model_override: extras.model_override,
            effort_override: extras.effort_override,
            attachments: extras.attachments,
            metadata: extras.metadata,
            ..Default::default()
        };
        stamp_on_receipt(&mut request, &self.principal);
        let request = self.admit(request).await.map_err(|refused| refusal_words(&refused))?;
        session.set_client(client);
        Ok(request)
    }

    /// Keep one closed utterance's recording and hand it to the call, which recognises it and sends
    /// it. `extras` is what its end frame carried; one the length limit closed has none.
    ///
    /// Recognition is never awaited here: the next frame on this socket may be a typed message or
    /// the end of the call.
    async fn drive_utterance(
        &self,
        session: std::sync::Arc<vizier_core::live_voice::LiveVoiceSession>,
        utterance: vizier_core::live_voice::Utterance,
        extras: Option<SentenceExtras>,
    ) {
        use vizier_core::live_voice::frame::{EndReason, LiveVoiceControl};

        // The moment the person finished: what the message is stamped with.
        let said_at = vizier_core::time::now();
        let not_sent = || {
            self.send_live_voice(LiveVoiceControl::Transcript {
                utterance_id: utterance.id.clone(),
                text: String::new(),
                submitted: false,
                carried: false,
            });
        };
        if utterance.too_short() {
            not_sent();
            return;
        }
        let carried = extras.is_some() && !self.live_voice_only();
        // Before recognition: nothing is transcribed for a sentence that can't be sent.
        let mut request = match self.sentence(&session, extras.unwrap_or_default()).await {
            Ok(request) => request,
            Err(message) => {
                not_sent();
                self.send_live_voice(LiveVoiceControl::Error { kind: EndReason::Refused, message });
                return;
            }
        };
        // So the thread orders it by when it was said, not by when recognition let it go.
        request.timestamp = said_at;
        // Kept and shown at once, as a voice message: the tab draws the recording now and the
        // transcript when it arrives. The worker recognises this stored copy.
        let filename = utterance.filename();
        let audio_ms = utterance.duration_ms();
        let url = match self.services.deps().file_manager.upload(&filename, utterance.wav()).await {
            Ok(record) => {
                // The tab that spoke plays it before it is in the conversation.
                if let Err(e) = files::record_owner(&self.services, &self.principal, &record.id).await {
                    tracing::warn!("live voice utterance has no owner until it is sent: {}", e.message());
                }
                record.url
            }
            Err(e) => {
                tracing::warn!("live voice utterance audio upload failed: {e}");
                not_sent();
                self.send_live_voice(LiveVoiceControl::Error {
                    kind: EndReason::ProviderFailed,
                    message: "the recording could not be stored; say it again".into(),
                });
                return;
            }
        };
        self.send_live_voice(LiveVoiceControl::Heard {
            utterance_id: utterance.id.clone(),
            filename: filename.clone(),
            url: url.clone(),
        });
        let recording = vizier_core::schema::VizierAttachment {
            filename,
            content: VizierAttachmentContent::Local(url),
        };
        session.hear(vizier_core::live_voice::Sentence { id: utterance.id, request, recording, audio_ms: audio_ms.into(), carried });
    }

    /// Control frames go to this socket straight away (they are also on the broadcast, which is
    /// how the other tabs learn about the session).
    fn send_live_voice(&self, control: vizier_core::live_voice::LiveVoiceControl) {
        let json = ServerFrame::LiveVoice(LiveVoiceFrame::Control(control)).to_value();
        if let Err(e) = self.out.try_send(json) {
            tracing::debug!("live voice control frame not queued: {e}");
        }
    }

    /// Whether a person's message may go to the agent, typed or spoken: `request`, stamped, as the
    /// agent gets it, or the `client_error` frame that says why not. Nothing was sent then, and no
    /// turn starts.
    async fn admit(&self, mut request: VizierRequest) -> Result<VizierRequest, serde_json::Value> {
        if request.model_override.is_some() || request.effort_override.is_some() {
            let supported_channel = self
                .session
                .1
                .web_channel_id()
                .is_some_and(|channel| vizier_core::schema::is_webui_channel(&channel));
            let supported_kind = matches!(
                &request.content,
                VizierRequestContent::Chat(_) | VizierRequestContent::AudioChat(..)
            );
            if !supported_channel || !supported_kind {
                return Err(client_error(
                    "model_override_unsupported",
                    None,
                    "model override is supported only for WebUI chat and audio chat",
                ));
            }
            let forbidden = |error: ServiceError| client_error("model_override_forbidden", None, error.message());
            let principal = self
                .services
                .resolve(&self.principal.user_id, self.principal.method.clone())
                .await
                .map_err(forbidden)?;
            vizier_core::service::topics::authorize_model_override(&self.services, &principal, &self.session.0)
                .await
                .map_err(forbidden)?;
            if let Some(choice) = &request.model_override {
                vizier_core::service::catalogue::validate_chat_model_override(self.services.deps(), choice)
                    .await
                    .map_err(|error| {
                        client_error(
                            error.code().unwrap_or("model_override_unavailable"),
                            None,
                            error.message(),
                        )
                    })?;
                vizier_core::service::topics::check_model_override_choice(
                    &self.services,
                    &principal,
                    &choice.provider,
                    &choice.model,
                )
                .await
                .map_err(|error| {
                    client_error(
                        error.code().unwrap_or("model_not_allowed"),
                        None,
                        error.message(),
                    )
                })?;
            }
        }
        if let VizierRequestContent::AudioChat(recording, _) | VizierRequestContent::AudioPrompt(recording, _) =
            &request.content
        {
            files::check_attachment(&self.services, &self.principal, recording)
                .await
                .map_err(|error| client_error("invalid_attachment", None, error.message()))?;
        }
        self.check_recording(&request.content).await?;
        // What the client says it can render: checked here, like the tool declarations, so a
        // malformed note is refused before a turn starts.
        check_client_context(&mut request)?;
        bind_client_tools(&mut request, &self.connection, &self.connections)?;
        request.borrower = self.borrower().filter(|_| takes_client_tools(&request.content));
        if let VizierRequestContent::ClientEvent(event) = &mut request.content {
            check_client_event(&self.storage, &self.session, &self.limits, event).await?;
        }
        // A question answer is claimed before the turn is queued, so a second tab finds the set
        // closed instead of starting a duplicate turn.
        if matches!(request.content, VizierRequestContent::QuestionAnswer(_)) {
            let VizierRequestContent::QuestionAnswer(answer) = std::mem::take(&mut request.content) else {
                unreachable!("just matched a question answer")
            };
            let set_id = answer.set_id.clone();
            let prepared = vizier_core::questions::submit::submit(
                &self.storage,
                &self.transport,
                &self.questions,
                &self.session,
                answer,
                &self.principal.username,
            )
            .await
            .map_err(|error| question_error(&set_id, &error))?;
            request = answer_turn(&mut request, prepared);
        }
        if request
            .attachments
            .iter()
            .any(|attachment| matches!(attachment.content, VizierAttachmentContent::Artifact { .. }))
        {
            return Err(client_error(
                "invalid_attachment",
                None,
                "request attachments must be uploads; artifact references are created by the agent",
            ));
        }
        files::accept_attachments(&self.services, &self.principal, &mut request.attachments)
            .await
            .map_err(|error| client_error("invalid_attachment", None, error.message()))?;
        Ok(request)
    }

    /// A voice message for an agent that listens on the person's own computer brings its words:
    /// nothing on this server can listen to it.
    async fn check_recording(&self, content: &VizierRequestContent) -> Result<(), serde_json::Value> {
        let VizierRequestContent::AudioChat(recording, words) = content else { return Ok(()) };
        let deps = self.services.deps();
        let Ok(Some(config)) = self.storage.get_agent(&self.session.0).await else { return Ok(()) };
        if speech::hears(&config, deps.config.local_speech) != SpeechPlace::Device {
            return Ok(());
        }
        if words.is_none() {
            return Err(client_error(
                "speech_on_device",
                None,
                "this agent listens on your own computer; send voice messages from the Vizier desktop app",
            ));
        }
        speech::record_recording(deps, self.session.clone(), recording.clone());
        Ok(())
    }

    pub async fn handle_inbound(&self, frame: serde_json::Value) {
        let send_frame = |frame: serde_json::Value| {
            let out = self.out.clone();
            async move {
                let _ = out.send_async(frame).await;
            }
        };

        // Live voice takes its own branch **before** the frame is stringified below: an audio
        // chunk is 4.3 KB and arrives ten times a second, and copying it once more per chunk on
        // the way in is a cost with nothing to show for it.
        if let Some(key) = vizier_core::live_voice::frame::client_key(&frame) {
            self.handle_live_voice(key, frame).await;
            return;
        }
        // A scoped key reaches this socket only for live voice (FR-062, `scoped_key_may_reach`):
        // anything else it sends is refused, so it cannot type to the agent.
        if self.live_voice_only() {
            send_frame(client_error(
                "live_voice_only",
                None,
                "this key may only be used for live voice",
            ))
            .await;
            return;
        }

        {
                        let text_str = frame.to_string();
                        let frame = Some(frame);
                        let client_frame = |key: &str| frame.as_ref().and_then(|f| f.get(key)).filter(|p| p.is_object());

                        if let Some(payload) = client_frame("sensitive_input_answer") {
                            let ask_id = payload.get("ask_id").and_then(|v| v.as_str()).unwrap_or_default();
                            let reply = if payload.get("decline").and_then(|v| v.as_bool()) == Some(true) {
                                Some(vizier_core::questions::AskReply::Declined)
                            } else {
                                match payload.get("value").and_then(|v| v.as_str()) {
                                    // Never trimmed or normalised: the value is what the person
                                    // typed. Only emptiness is refused.
                                    Some(value) if value.trim().is_empty() => {
                                        send_frame(client_error(
                                            "sensitive_value_empty",
                                            None,
                                            "a value is required; dismiss the dialog to decline",
                                        ))
                                        .await;
                                        return;
                                    }
                                    Some(value) if value.len() > vizier_core::questions::limits::MAX_SENSITIVE_VALUE_BYTES => {
                                        send_frame(client_error(
                                            "sensitive_value_too_large",
                                            None,
                                            format!(
                                                "the value is {} bytes; the limit is {}",
                                                value.len(),
                                                vizier_core::questions::limits::MAX_SENSITIVE_VALUE_BYTES
                                            ),
                                        ))
                                        .await;
                                        return;
                                    }
                                    Some(value) => Some(vizier_core::questions::AskReply::Value(value.to_string())),
                                    None => None,
                                }
                            };
                            // Only an ask open in *this* conversation can be answered from this socket: an
                            // id from another conversation reads as not open (contract §4).
                            let here = self
                                .questions
                                .open_asks(&self.session)
                                .iter()
                                .any(|open| open == ask_id);
                            let answered = here
                                && reply.is_some_and(|reply| self.questions.answer(ask_id, reply));
                            if !answered {
                                send_frame(client_error(
                                    "sensitive_ask_not_open",
                                    Some(ask_id),
                                    "this dialog is no longer open",
                                ))
                                .await;
                            }
                        } else if let Some(payload) = client_frame("ui_verify_report") {
                            // A report for no check waiting on this socket is ignored (contract).
                            if let Some(verifier) = &self.verifier {
                                verifier.report(payload);
                            }
                        } else if let Some(payload) = client_frame("ui_page_state") {
                            let saved = ui_page_state(&self.storage, &self.transport, &self.session, &self.limits, payload).await;
                            if let Err(error) = saved {
                                send_frame(error).await;
                            }
                        } else if let Some(payload) = client_frame("send_now") {
                            // The queued message this names joins the turn in progress. Nothing is
                            // answered: the message being stored is what the page waits for.
                            let Some(name) = payload.get("request_timestamp").and_then(|v| v.as_str()) else {
                                send_frame(client_error("invalid_frame", None, "send_now needs a request_timestamp")).await;
                                return;
                            };
                            let request = VizierRequest {
                                timestamp: vizier_core::time::now(),
                                user: self.principal.username.clone(),
                                content: VizierRequestContent::Command(vizier_core::schema::SEND_NOW.into()),
                                client_timestamp: Some(name.to_string()),
                                ..Default::default()
                            };
                            if let Err(err) = self.transport.send_request(self.session.clone(), request, None).await {
                                tracing::error!("failed to send a queued message now: {err}");
                                let mut error = client_error("send_now_failed", None, "the message could not be sent now");
                                error["client_error"]["request_timestamp"] = name.into();
                                send_frame(error).await;
                            }
                        } else if let Some(payload) = client_frame("reply_audio") {
                            let kept = match serde_json::from_value(payload.clone()) {
                                Ok(audio) => vizier_core::service::topics::keep_reply_audio(&self.services, &self.principal, &self.session, audio).await,
                                Err(_) => Err(ServiceError::invalid("reply_audio needs a history_uid, a filename and a url")),
                            };
                            if let Err(error) = kept {
                                send_frame(client_error("reply_audio_refused", None, error.message())).await;
                            }
                        } else if let Some(payload) = client_frame("client_tool_result") {
                            if let Err(error) = client_tool_result(&self.services, &self.principal, &self.session, &self.connection, payload).await {
                                send_frame(error).await;
                            }
                        } else if let Some(payload) = client_frame("client_host") {
                            if let Err(error) = self.client_host(payload).await {
                                send_frame(error).await;
                            }
                        } else if let Some(payload) = client_frame("client_call_state") {
                            if let Err(error) = client_call_state(&self.storage, &self.transport, &self.session, &self.limits, payload).await {
                                send_frame(error).await;
                            }
                        } else if let Ok(reaction_msg) = serde_json::from_value::<WebSocketReactionMessage>(frame.clone().unwrap_or_default()) {
                            let payload = reaction_msg.reaction;
                            if let Err(message) = webui_reaction(&self.storage, &self.transport, &self.session, &payload).await {
                                let frame = ServerFrame::ReactionError { message_uid: payload.message_uid.clone(), message }.to_value();
                                send_frame(frame).await;
                            }
                        } else if let Ok(request) = serde_json::from_value::<VizierRequest>(frame.clone().unwrap_or_default()) {
                            // Every refusal from here on refuses this message, and names it by the time
                            // its sender gave it, so the sender can say it was not sent.
                            let sent_at = frame.as_ref().and_then(|f| f.get("timestamp")).cloned().unwrap_or_default();
                            let refuse = |mut error: serde_json::Value| {
                                error["client_error"]["request_timestamp"] = sent_at.clone();
                                send_frame(error)
                            };
                            let mut request = request.clone();
                            // A person's message starts a fresh chain; the depth is never
                            // the client's to set.
                            stamp_on_receipt(&mut request, &self.principal);
                            request.client_timestamp = sent_at.as_str().map(str::to_string);
                            let request = match self.admit(request).await {
                                Ok(request) => request,
                                Err(error) => {
                                    refuse(error).await;
                                    return;
                                }
                            };

                            let not_sent = || client_error("not_sent", None, "the message could not be sent");
                            let (response_tx, response_rx) = match self.transport.reply_channel().await {
                                Ok(pair) => pair,
                                Err(err) => {
                                    tracing::error!("failed to open a reply channel: {}", err);
                                    refuse(not_sent()).await;
                                    return;
                                }
                            };
                            let session = self.session.clone();
                            if let Err(err) = self.transport.send_request(session.clone(), request, Some(response_tx)).await {
                                tracing::error!("failed to send request: {}", err);
                                refuse(not_sent()).await;
                                return;
                            }

                            // The turn's frames go to every socket on the session, not to
                            // this one: a person who leaves the page mid-turn and comes back
                            // (or has it open in another tab) still sees the rest of it. This
                            // socket receives them through `session_events` like the others.
                            let transport = self.transport.clone();
                            tokio::spawn(async move {
                                while let Ok(response) = response_rx.recv_async().await {
                                    // This message was read by the turn already running:
                                    // that turn's frames are what the page shows,
                                    // and its stored request moves the waiting row.
                                    if matches!(
                                        response.content,
                                        vizier_core::schema::VizierResponseContent::Steered
                                    ) {
                                        continue;
                                    }
                                    transport.publish_session_event(SessionEvent {
                                        session: session.clone(),
                                        frame: SessionFrame::Response(response),
                                    });
                                }
                            });
                        } else {
                            tracing::debug!("unrecognized WebSocket message: {}", &text_str[..text_str.len().min(200)]);
                        }
                    
        }
    }
}

impl TopicOutbound {
    pub async fn run(mut self) {
        let mut events_open = true;
        // Audio frames this socket dropped in the current stall episode.
        let mut dropped: u64 = 0;
        loop {
            tokio::select! {
                Some(frame) = self.client_rx.recv() => {
                    // The one place a live voice frame may be dropped (`specs/055-live-voice`
                    // contract §Delivery path): **audio**, and only audio, when this socket is
                    // behind. Every other frame — `live_voice_state`, `transcript`, `error`,
                    // `stall`, a reply's `Response` — is written whatever the depth, so a reply's
                    // text can never be lost to a session that is talking too fast.
                    //
                    // `dropped` is this loop's own counter: the session keeps none, so
                    // there is exactly one number and exactly one report.
                    let mut write = true;
                    if vizier_core::live_voice::frame::is_speech_frame(&frame) {
                        if self.out.len() > vizier_core::live_voice::LIVE_VOICE_SOCKET_BACKLOG {
                            dropped += 1;
                            write = false;
                        } else if dropped > 0 {
                            self.transport.publish_session_event(SessionEvent {
                                session: self.session.clone(),
                                frame: SessionFrame::LiveVoice(
                                    vizier_core::live_voice::LiveVoiceControl::Stall { dropped },
                                ),
                            });
                            dropped = 0;
                        }
                    }
                    if write && self.out.send_async(frame).await.is_err() {
                        return;
                    }
                }
            event = self.events.recv(), if events_open => {
                match event {
                    Ok(ev) if ev.session == self.session => {
                        let frame = match ev.frame {
                            SessionFrame::Response(response) => Some(TopicFrame::Response(Box::new(response))),
                            SessionFrame::DetachedScript(script) => Some(ServerFrame::DetachedScript(script).into()),
                            SessionFrame::Subagent(worker) => Some(ServerFrame::Subagent(worker).into()),
                            SessionFrame::Reactions { history_uid, reactions } => {
                                Some(ServerFrame::Reactions { message_uid: history_uid, reactions }.into())
                            }
                            // The declaring socket already has the call itself, sent directly.
                            SessionFrame::ClientToolCall { connection_id, call } => (connection_id
                                != self.connection.id)
                                .then(|| ServerFrame::ClientToolCall(ClientToolCall { call, answer: false, deferred: false, lent: false }).into()),
                            SessionFrame::ClientHost(host) => Some(ServerFrame::ClientHost(host).into()),
                            SessionFrame::ClientCallOutcome { call_id, outcome } => {
                                Some(ServerFrame::ClientToolOutcome { call_id, outcome }.into())
                            }
                            SessionFrame::ClientCallDeferred { call_id } => {
                                spawn_delivery(&self.storage, &self.transport, &self.session, &self.connection, Some(vec![call_id]));
                                None
                            }
                            SessionFrame::HistoryEntry(entry) => Some(ServerFrame::HistoryEntry(entry).into()),
                            SessionFrame::File(file) => Some(ServerFrame::SessionFile { file }.into()),
                            SessionFrame::Title { title } => Some(ServerFrame::SessionTitle { title }.into()),
                            SessionFrame::ClientCallState { call_id, state } => {
                                Some(ServerFrame::ClientCallState { call_id, state }.into())
                            }
                            SessionFrame::QuestionSet { set_id, state, answers, answerer } => {
                                Some(ServerFrame::QuestionSet { set_id, state, answers, answerer }.into())
                            }
                            // The dialog carries the ask and never a value.
                            SessionFrame::SensitiveAsk(ask) => Some(ServerFrame::SensitiveAsk((&ask).into()).into()),
                            SessionFrame::SensitiveAskClosed { ask_id, outcome } => {
                                Some(ServerFrame::SensitiveAskClosed { ask_id, outcome }.into())
                            }
                            // Live voice **control** only (`specs/055-live-voice`, contract
                            // §Delivery path): `state`, `transcript`, `error`, `stall`. Audio is
                            // never here — `live_voice_speech` is written per connection by the
                            // session, and the payload type makes sending it here a compile error.
                            SessionFrame::LiveVoice(control) => {
                                Some(ServerFrame::LiveVoice(LiveVoiceFrame::Control(control)).into())
                            }
                            SessionFrame::UiPageVerified { page_id, version, verification } => {
                                Some(ServerFrame::UiPageVerified { page_id, version, verification }.into())
                            }
                            SessionFrame::UiPageState { page_id, state, state_seq } => {
                                Some(ServerFrame::UiPageState { page_id, state, state_seq }.into())
                            }
                        };
                        let json = frame.map(|frame| frame.to_value());
                        if let Some(json) = json
                            && self.out.send_async(json).await.is_err() { return; }
                    }
                    // Another session's event, or one this socket does not handle.
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        // A lagging subscriber cannot be repaired mid-burst, so this arm still
                        // drops the frames it skipped. What it can no longer drop is live voice
                        // **audio**: `live_voice_speech` never enters this ring (it is written to
                        // the owning socket's own queue, contract §Delivery path), so a lost
                        // `SessionFrame::Response` — the reply text — can never be caused by a
                        // session talking. The client re-reads the job list on reconnect, so a
                        // dropped job frame never leaves the tray wrong for good.
                        tracing::warn!("websocket for {:?} lagged, {} session event(s) dropped", self.session, skipped);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        events_open = false;
                    }
                }
            }

                else => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // The socket-level tests below build a `TopicConnection` and read its frames, so they need the
    // module's own imports — `Arc`, `mpsc`, `ClientConnection`, `SessionFrame` and the rest. A glob
    // is what keeps that list from drifting every time one of them is added.
    use super::*;
    use vizier_core::schema::{VizierRequest, VizierRequestContent};

    /// T109/FR-062: who may open a live voice session, and the three cases that matter.
    #[test]
    fn only_the_key_that_opened_a_call_owns_it() {
        let transport = vizier_core::transport::VizierTransport::new();
        let (out_tx, _rx) = tokio::sync::mpsc::channel(8);
        let session = vizier_core::live_voice::LiveVoiceSession::new(
            vizier_core::schema::VizierSession(
                "helper".into(),
                vizier_core::schema::VizierChannelId::from_web("olive", "web"),
                Some("topic-1".into()),
            ),
            "olive".into(),
            vizier_core::schema::agent::LiveVoiceSettings::default(),
            vizier_core::agents::client::ClientConnection::new(out_tx),
            transport,
        );
        let who = |method| vizier_core::auth::Principal {
            user_id: "olive".into(),
            username: "olive".into(),
            role: vizier_core::storage::user::Role {
                role_id: "r".into(),
                name: "role".into(),
                permissions: vec![],
                is_system: false,
                created_at: vizier_core::time::now(),
                models: None,
            },
            permissions: vec![],
            method,
        };
        let key = |id: &str| {
            who(vizier_core::auth::AuthMethod::ApiKey {
                scoped: true,
                key_id: Some(id.into()),
                expires_at: None,
            })
        };

        // Opened with key A: key A owns it, key B does not.
        session.set_key_origin(Some(vizier_core::live_voice::KeyOrigin {
            key_id: "key-a".into(),
            expires_at: None,
        }));
        assert!(owns_session(&session, &key("key-a")));
        assert!(!owns_session(&session, &key("key-b")), "another key is not the owner");
        // A person signed in normally is not either, and never will be for a key's session.
        assert!(!owns_session(
            &session,
            &who(vizier_core::auth::AuthMethod::Jwt)
        ));

        // A person's own session: theirs, and no key's.
        session.set_key_origin(None);
        assert!(owns_session(&session, &who(vizier_core::auth::AuthMethod::Jwt)));
        assert!(!owns_session(&session, &key("key-a")));
    }

    /// T110/FR-063: only a key can lapse, and a lapsed key ends the call it opened.
    #[test]
    fn a_key_that_has_lapsed_is_noticed_and_a_persons_session_never_is() {
        let principal = |method| vizier_core::auth::Principal {
            user_id: "olive".into(),
            username: "olive".into(),
            role: vizier_core::storage::user::Role {
                role_id: "r".into(),
                name: "role".into(),
                permissions: vec![],
                is_system: false,
                created_at: vizier_core::time::now(),
                models: None,
            },
            permissions: vec![],
            method,
        };
        let key = |expires_at| vizier_core::auth::AuthMethod::ApiKey {
            scoped: true,
            key_id: Some("k1".into()),
            expires_at,
        };
        let past = vizier_core::time::now() - chrono::Duration::seconds(5);
        let future = vizier_core::time::now() + chrono::Duration::hours(1);

        assert!(key_lapsed(&principal(key(Some(past)))), "a key past its expiry has lapsed");
        assert!(!key_lapsed(&principal(key(Some(future)))), "a key with time left has not");
        assert!(!key_lapsed(&principal(key(None))), "a key that never expires never lapses");
        assert!(
            !key_lapsed(&principal(vizier_core::auth::AuthMethod::Jwt)),
            "a person's session has no expiry to pass"
        );
    }

    #[test]
    fn a_clients_own_time_and_depth_are_discarded() {
        let sent: VizierRequest = serde_json::from_value(serde_json::json!({
            "timestamp": "2001-01-01T00:00:00Z",
            "user": "alice",
            "content": { "chat": "hello" },
            "metadata": {}
        }))
        .unwrap();
        assert!(matches!(sent.content, VizierRequestContent::Chat(_)));
        let mut request = sent;
        request.background_depth = 3;
        request.mid_turn = true;
        request.spoken = true;
        request.verified = Some(true);
        request.client_timestamp = Some("the client's word".into());

        let before = vizier_core::time::now();
        request.sender = Some(vizier_core::schema::RequestSender { user_id: "mallory".into(), limited: false });
        let scoped = who(vizier_core::auth::AuthMethod::ApiKey { scoped: true, key_id: None, expires_at: None });
        stamp_on_receipt(&mut request, &scoped);

        assert_eq!(request.user, "olive", "the signed-in person, not the client's word");
        let sender = request.sender.clone().expect("the signed-in person");
        assert_eq!((sender.user_id.as_str(), sender.limited), ("olive", true), "a scoped key is limited");
        assert!(request.timestamp >= before, "stamped with the server's time, not 2001");
        assert_eq!(request.background_depth, 0);
        assert!(
            !request.mid_turn,
            "only the engine marks a message as read mid-turn"
        );
        assert_eq!(request.client_timestamp, None, "read off the frame by the caller");
        assert!(!request.spoken, "only a live voice session marks a message as spoken");
        assert_eq!(request.verified, None, "only a platform reader marks a sender verified");
    }

    // ---- T110 round 2 (GI-07): the expiry check, reached through the socket -------------------
    //
    // Round 1 proved `end_one` is right. Nothing proved that `topic.rs` calls it: every test until
    // now called the registry directly, which is the same shape as the defect that started this —
    // a test that never crosses the seam it is supposed to guard. These two send a frame through
    // `handle_live_voice` and assert what the socket did with it.

    /// How long a test waits for a request before deciding it will not come.
    use super::*;
    use tokio::sync::{broadcast, mpsc};

    const WAIT: std::time::Duration = std::time::Duration::from_millis(500);

    /// A socket assembled the way `open()` assembles it, not opened through it.
    ///
    /// `open()` needs a stored agent and the permission to view it before it reaches live voice; the
    /// subject here is the live voice branch, so the fields are built directly. No production code
    /// changes: a child module sees its parent's private fields.
    struct Socket {
        conn: TopicConnection,
        events: broadcast::Receiver<SessionEvent>,
        inbox: vizier_core::transport::Inbox,
        session: Arc<vizier_core::live_voice::LiveVoiceSession>,
        conversation: VizierSession,
        /// The workspace the dependencies were built in, kept alive with the socket.
        _dir: tempfile::TempDir,
        /// What the socket queued for the client. This is the only way a test can read a frame the
        /// socket itself produced (a refusal), rather than one a session published.
        out_rx: flume::Receiver<serde_json::Value>,
    }

    /// A voice that says nothing: these tests need a turn to be running, not its sound.
    struct SilentVoice;

    #[async_trait::async_trait]
    impl vizier_core::live_voice::engines::LiveVoiceEngines for SilentVoice {
        async fn transcribe(&self, _: &vizier_core::schema::VizierAttachment) -> vizier_core::Result<String> {
            Ok("hello".into())
        }

        async fn speak(&self, _text: &str) -> vizier_core::Result<Vec<u8>> {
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

    /// A principal as the middleware hands one over. An API key carries its owner's name — that
    /// is why the key id, not the name, decides who owns a call.
    fn who(method: vizier_core::auth::AuthMethod) -> Principal {
        Principal {
            user_id: "olive".into(),
            username: "olive".into(),
            role: vizier_core::storage::user::Role {
                role_id: "r".into(),
                name: "role".into(),
                permissions: vec![],
                is_system: false,
                created_at: vizier_core::time::now(),
                models: None,
            },
            permissions: vec![],
            method,
        }
    }

    /// The key these tests are about: one that lapsed five seconds ago.
    fn lapsed_key() -> vizier_core::auth::AuthMethod {
        vizier_core::auth::AuthMethod::ApiKey {
            scoped: false,
            key_id: Some("key-a".into()),
            expires_at: Some(vizier_core::time::now() - chrono::Duration::seconds(5)),
        }
    }

    async fn socket(
        principal: Principal,
        topic: &str,
        key_origin: Option<vizier_core::live_voice::KeyOrigin>,
    ) -> Socket {
        let dir = tempfile::tempdir().unwrap();
        let config = vizier_core::config::VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        let deps = vizier_core::dependencies::VizierDependencies::new(config)
            .await
            .unwrap();

        // The conversation `open()` would build: the channel owner is the principal's username.
        let conversation = VizierSession(
            "helper".into(),
            VizierChannelId::from_web(&principal.username, "web"),
            Some(topic.into()),
        );
        let (client_tx, client_rx) = mpsc::channel::<serde_json::Value>(64);
        let connection = ClientConnection::new(client_tx);

        // The call the key opened, in the process registry the socket reads.
        let session = vizier_core::live_voice::LiveVoiceSession::new(
            conversation.clone(),
            principal.username.clone(),
            vizier_core::schema::agent::LiveVoiceSettings::default(),
            connection.clone(),
            deps.transport.clone(),
        );
        session.set_state(vizier_core::live_voice::frame::SessionState::Listening);
        session.set_key_origin(key_origin);
        assert!(
            deps.live_voice
                .start(conversation.clone(), || session.clone())
                .is_ok(),
            "this conversation has no session before the test starts"
        );

        let (out, out_rx) = flume::unbounded();
        let mut conn = TopicConnection {
            session: conversation.clone(),
            principal,
            services: vizier_core::service::Services::new(deps.clone()),
            transport: deps.transport.clone(),
            storage: deps.storage.clone(),
            limits: super::ClientLimits {
                events: Arc::new(vizier_core::utils::rate_limit::RateLimiter::new(
                    10,
                    std::time::Duration::from_secs(60),
                )),
                state_saves: Arc::new(vizier_core::utils::rate_limit::RateLimiter::new(
                    2,
                    std::time::Duration::from_secs(1),
                )),
            },
            connection,
            ended_call: Default::default(),
            connections: deps.client_connections.clone(),
            hosts: ClientHosts::new(deps.transport.bus()),
            hosting: AtomicBool::new(false),
            questions: deps.questions.clone(),
            client_rx: Some(client_rx),
            events: Some(deps.transport.subscribe_session_events()),
            out,
            verifier: None,
        };
        let events = conn.events.take().expect("a socket listens to its session");
        let inbox = deps.transport.register_agent("helper".into()).await;

        Socket {
            conn,
            events,
            inbox,
            session,
            conversation,
            _dir: dir,
            out_rx,
        }
    }

    /// A refused file leaves the call pending; a correct answer afterwards is delivered.
    #[tokio::test]
    async fn a_refused_file_leaves_the_client_call_pending() {
        let socket = socket(officer(live_key()), "files", None).await;
        let waiter = socket.conn.connection.register("c1").expect("an open connection");
        let answer = |files: serde_json::Value| {
            serde_json::json!({ "client_tool_result": { "call_id": "c1", "ok": {}, "files": files } })
        };

        socket
            .conn
            .handle_inbound(answer(serde_json::json!([{ "file_id": "not-an-upload" }])))
            .await;
        let refused = socket.out_rx.try_recv().expect("a refusal");
        assert_eq!(refused["client_error"]["code"], "invalid_file");
        assert_eq!(refused["client_error"]["call_id"], "c1");

        let upload = socket
            .conn
            .services
            .deps()
            .file_manager
            .upload("shot.png", vec![1])
            .await
            .unwrap();
        let theirs = answer(serde_json::json!([{ "file_id": upload.id }]));
        socket.conn.handle_inbound(theirs).await;
        let refused = socket.out_rx.try_recv().expect("a refusal");
        assert_eq!(refused["client_error"]["code"], "invalid_file", "someone else's upload");

        files::record_owner(&socket.conn.services, &socket.conn.principal, &upload.id).await.unwrap();
        socket
            .conn
            .handle_inbound(answer(serde_json::json!([{ "file_id": upload.id }])))
            .await;
        match waiter.await.expect("answered") {
            vizier_core::agents::client::ClientAnswer::Ok { files, .. } => {
                assert_eq!(files[0].filename, "shot.png");
            }
            other => panic!("{other:?}"),
        }
    }

    fn person(method: vizier_core::auth::AuthMethod) -> Principal {
        Principal { method, ..officer(live_key()) }
    }

    fn host_on(host: &str, replace: bool) -> serde_json::Value {
        serde_json::json!({ "client_host": { "on": {
            "host_id": host, "name": format!("{host}'s name"), "lends": ["Web browser"], "replace": replace,
            "client_tools": [{ "name": "open", "category": "browser", "description": "x", "input_schema": { "type": "object" } }],
        } } })
    }

    fn refusal(socket: &Socket) -> String {
        let frame = socket.out_rx.try_recv().expect("a refusal");
        frame["client_error"]["code"].as_str().unwrap_or_default().to_string()
    }

    async fn host_state(socket: &mut Socket) -> vizier_core::transport::frames::ClientHost {
        let told = async {
            loop {
                if let SessionFrame::ClientHost(host) = socket.events.recv().await.expect("events").frame {
                    return host;
                }
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), told).await.expect("the conversation is told")
    }

    #[tokio::test]
    async fn a_device_turns_remote_mode_on_keeps_it_up_and_turns_it_off() {
        use vizier_core::{auth::AuthMethod, transport::frames::ClientHostState as State};
        let mut socket = socket(person(AuthMethod::Desktop), "host", None).await;
        let beat = serde_json::json!({ "client_host": { "beat": { "host_id": "mac" } } });
        socket.conn.handle_inbound(beat.clone()).await;
        assert_eq!(refusal(&socket), "host_unknown");

        socket.conn.handle_inbound(host_on("mac", false)).await;
        let on = host_state(&mut socket).await;
        assert_eq!((on.state, on.name.as_str()), (State::Connected, "mac's name"));
        socket.conn.handle_inbound(beat).await;
        assert_eq!(host_state(&mut socket).await.state, State::Connected);
        socket.conn.handle_inbound(host_on("mini", false)).await;
        assert_eq!(refusal(&socket), "host_taken");

        socket.conn.handle_inbound(host_on("mac", false)).await;
        host_state(&mut socket).await;
        let lent = socket.conn.connection.register_lent("c1").expect("it lends");
        socket.conn.handle_inbound(serde_json::json!({ "client_host": { "off": { "host_id": "mac" } } })).await;
        assert_eq!(host_state(&mut socket).await.state, State::Off);
        assert!(lent.await.is_ok(), "the running call ended");
        assert!(socket.conn.connection.register_lent("c2").is_err());
        assert!(socket.conn.hosts.get(&socket.conversation).await.is_none());

        // The socket closing leaves the host's name behind, as offline.
        socket.conn.handle_inbound(host_on("mac", false)).await;
        host_state(&mut socket).await;
        socket.conn.close();
        assert_eq!(host_state(&mut socket).await.state, State::Offline);
    }

    #[tokio::test]
    async fn malformed_hosts_and_programs_are_refused() {
        use vizier_core::auth::AuthMethod;
        let desktop = socket(person(AuthMethod::Desktop), "host", None).await;
        desktop.conn.handle_inbound(serde_json::json!({ "client_host": { "sideways": {} } })).await;
        assert_eq!(refusal(&desktop), "invalid_host");
        let mut unnamed = host_on("mac", false);
        unnamed["client_host"]["on"]["name"] = "".into();
        desktop.conn.handle_inbound(unnamed).await;
        assert_eq!(refusal(&desktop), "invalid_host");
        let mut bad_tool = host_on("mac", false);
        bad_tool["client_host"]["on"]["client_tools"][0]["name"] = "Open It".into();
        desktop.conn.handle_inbound(bad_tool).await;
        assert_eq!(refusal(&desktop), "invalid_client_tools");

        let key = AuthMethod::ApiKey { scoped: false, key_id: None, expires_at: None };
        let program = socket(person(key), "host", None).await;
        program.conn.handle_inbound(host_on("mac", false)).await;
        assert_eq!(refusal(&program), "host_forbidden");
    }

    #[test]
    fn only_a_person_on_their_own_device_borrows() {
        use vizier_core::auth::AuthMethod;
        let key = |scoped| AuthMethod::ApiKey { scoped, key_id: None, expires_at: None };
        assert!(on_own_device(&person(AuthMethod::Jwt)));
        assert!(on_own_device(&person(AuthMethod::Desktop)));
        for program in [key(false), key(true), AuthMethod::OnBehalf { agent_id: "a".into() }] {
            assert!(!on_own_device(&person(program)));
        }
    }

    #[test]
    fn a_scoped_key_cannot_open_its_owners_other_conversations() {
        let key = |scoped, id: &str| {
            who(vizier_core::auth::AuthMethod::ApiKey { scoped, key_id: Some(id.into()), expires_at: None })
        };
        let persons = conversation_channel(&who(vizier_core::auth::AuthMethod::Jwt), "web");

        assert_eq!(conversation_channel(&key(false, "a"), "web"), persons, "an unscoped key is its owner");
        let scoped = conversation_channel(&key(true, "a"), "web");
        assert_ne!(scoped, persons);
        assert_ne!(scoped, conversation_channel(&key(true, "b"), "web"), "nor another key's");
        assert_eq!(scoped.web_user(), Some("olive"), "the owner still sees it as theirs");
        let app = conversation_channel(&key(true, "a"), "app__notes");
        assert_eq!(app.app_id(), None, "nor an app's chat");
    }

    /// What the agent receives when this caller's client claims to be somebody else.
    async fn received_from(principal: Principal, topic: &str) -> vizier_core::schema::VizierRequest {
        let socket = socket(principal, topic, None).await;
        socket
            .conn
            .handle_inbound(serde_json::json!({
                "timestamp": "2026-12-11T10:00:00Z",
                "user": "mallory",
                "sender": { "user_id": "mallory" },
                "content": { "chat": "hello" },
                "metadata": {}
            }))
            .await;
        tokio::time::timeout(WAIT, socket.inbox.recv_request())
            .await
            .expect("the message reaches the agent")
            .expect("the inbox is open")
            .request
    }

    #[tokio::test]
    async fn a_person_cannot_write_under_another_name() {
        for (method, topic) in [
            (vizier_core::auth::AuthMethod::Jwt, "sender-person"),
            (live_key(), "sender-key"),
        ] {
            let request = received_from(who(method), topic).await;

            assert_eq!(request.user, "olive");
            let sender = request.sender.clone().expect("the signed-in person");
            assert_eq!((sender.user_id.as_str(), sender.limited), ("olive", false));
            let told = request.to_prompt().unwrap();
            assert!(told.contains("sender: olive") && !told.contains("mallory"), "{told}");
        }
    }

    /// One audio frame: the smallest thing a client sends that reaches the expiry check.
    fn one_audio_frame() -> serde_json::Value {
        serde_json::json!({
            "live_voice_audio": { "utterance_id": "u1", "seq": 0, "base64": "AAAA" }
        })
    }

    /// One spoken sentence, its end carrying `client`, and the request the agent gets for it.
    async fn say(socket: &mut Socket, id: &str, client: serde_json::Value) -> VizierRequest {
        ask(socket, id, client).await.0
    }

    /// [`say`], with the channel the agent answers on: while it is held, the agent is working.
    async fn ask(
        socket: &mut Socket,
        id: &str,
        client: serde_json::Value,
    ) -> (VizierRequest, vizier_core::transport::ResponseSender) {
        let conn = &socket.conn;
        conn.handle_inbound(serde_json::json!({ "live_voice_speech_start": { "utterance_id": id } })).await;
        // 100 ms of silence each: enough of them to count as a sentence.
        let chunk = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, [0u8; 3200]);
        for seq in 0..5 {
            conn.handle_inbound(serde_json::json!({
                "live_voice_audio": { "utterance_id": id, "seq": seq, "base64": chunk }
            }))
            .await;
        }
        let mut end = serde_json::json!({ "utterance_id": id });
        end.as_object_mut().unwrap().extend(client.as_object().unwrap().clone());
        conn.handle_inbound(serde_json::json!({ "live_voice_utterance_end": end })).await;
        let envelope = tokio::time::timeout(WAIT * 10, socket.inbox.recv_request())
            .await
            .expect("the turn submits its request")
            .expect("the inbox is open");
        (envelope.request, envelope.response_tx.expect("the call waits for the answer"))
    }

    fn a_client(note: &str) -> serde_json::Value {
        serde_json::json!({
            "client_tools": [{ "name": "look", "category": "computer", "description": "Look", "input_schema": { "type": "object" } }],
            "client_categories": [{ "name": "computer", "description": "The screen" }],
            "client_context": [note],
        })
    }

    #[tokio::test]
    async fn a_spoken_sentence_carries_the_callers_tools_and_notes() {
        let mut socket = socket(who(vizier_core::auth::AuthMethod::Jwt), "call-tools", None).await;
        socket.session.set_engines(Arc::new(SilentVoice));

        let first = say(&mut socket, "u-1", a_client("A spreadsheet is shared.")).await;
        assert!(first.spoken);
        assert_eq!(first.client_context, ["A spreadsheet is shared."]);
        let bound = first.client.expect("the call's tools reach the agent");
        assert_eq!(bound.connection_id, socket.conn.connection.id);
        assert_eq!(bound.tools[0].name, "look");

        // The newest is what counts, and a sentence that says nothing of its client changes nothing.
        let second = say(&mut socket, "u-2", a_client("Nothing is shared.")).await;
        assert_eq!(second.client_context, ["Nothing is shared."]);
        let third = say(&mut socket, "u-3", serde_json::json!({})).await;
        assert_eq!(third.client_context, ["Nothing is shared."]);
        assert!(third.client.is_some());
    }

    /// The next `replies` frame of this conversation, as (available, spoken).
    async fn told_replies(socket: &mut Socket) -> (bool, bool) {
        loop {
            let event = tokio::time::timeout(WAIT, socket.events.recv()).await.expect("it is answered").unwrap();
            if let SessionFrame::LiveVoice(vizier_core::live_voice::LiveVoiceControl::Replies { available, spoken }) =
                event.frame
            {
                return (available, spoken);
            }
        }
    }

    #[tokio::test]
    async fn the_owner_turns_spoken_replies_off_and_a_reconnect_brings_the_choice_again() {
        // A key made only for calls may do it too.
        let method = vizier_core::auth::AuthMethod::ApiKey { scoped: true, key_id: None, expires_at: None };
        let mut socket = socket(who(method), "call-replies", None).await;
        socket.session.set_engines(Arc::new(SilentVoice));

        socket.conn.handle_inbound(serde_json::json!({ "live_voice_replies": { "spoken": false } })).await;
        assert_eq!(told_replies(&mut socket).await, (true, false));
        let (request, _working) = ask(&mut socket, "u-1", serde_json::json!({})).await;
        assert!(!request.spoken);

        socket.conn.handle_inbound(serde_json::json!({ "live_voice_start": {} })).await;
        assert_eq!(told_replies(&mut socket).await, (true, true), "a client that does not say hears them");
        assert_eq!(
            socket.session.state(),
            vizier_core::live_voice::SessionState::Waiting,
            "and the sentence before is still being worked on"
        );
        socket.conn.handle_inbound(serde_json::json!({ "live_voice_start": { "spoken_replies": false } })).await;
        assert_eq!(told_replies(&mut socket).await, (true, false));
    }

    #[tokio::test]
    async fn a_scoped_keys_call_has_no_tools() {
        let method = vizier_core::auth::AuthMethod::ApiKey { scoped: true, key_id: None, expires_at: None };
        let mut socket = socket(who(method), "call-scoped", None).await;
        socket.session.set_engines(Arc::new(SilentVoice));
        let request = say(&mut socket, "u-1", a_client("A kiosk.")).await;
        assert!(request.client.is_none());
        assert_eq!(request.client_context, ["A kiosk."]);
    }

    /// T110/FR-063: a key that has lapsed ends the call it opened, at the next frame, through the
    /// socket — and the turn it was writing is cancelled, not merely the session stopped.
    #[tokio::test]
    async fn a_lapsed_key_at_the_socket_cancels_the_turn_it_was_running() {
        let mut socket = socket(
            who(lapsed_key()),
            "t110-socket-lapse",
            Some(vizier_core::live_voice::KeyOrigin {
                key_id: "key-a".into(),
                expires_at: None,
            }),
        )
        .await;

        // A turn is running: its request has reached the agent and the reply has not come back.
        let running = socket.session.clone();
        tokio::spawn(async move {
            running.run_turn(Arc::new(SilentVoice), "hello".into()).await
        });
        let submitted = tokio::time::timeout(WAIT, socket.inbox.recv_request())
            .await
            .expect("the turn submits its request")
            .expect("the inbox is open");
        assert_eq!(
            request_kind(&submitted.request.content),
            "chat:hello",
            "the request in flight is the one this test is about to cancel"
        );
        // `busy` is private to `vizier-core`, and the state word is what a turn publishes while it
        // waits (`run_turn` -> `thinking()` -> `Waiting`). Asserted so the frame below is known to
        // interrupt a turn that is running.
        assert_eq!(
            socket.session.state(),
            vizier_core::live_voice::frame::SessionState::Waiting,
            "the session is waiting for the reply when the frame arrives"
        );

        // One frame arrives. Nothing else triggers the check: the frame is the whole trigger.
        socket
            .conn
            .handle_live_voice("live_voice_audio", one_audio_frame())
            .await;

        // 1. the state word the person is left with
        assert_eq!(
            socket.session.state(),
            vizier_core::live_voice::frame::SessionState::Ended
        );
        // 2. the reason, on the frame the contract names. Events travel through the bus when this
        // process has a pump, so they are awaited rather than read synchronously; the window is
        // generous because a local round trip is microseconds.
        let mut ended = Vec::new();
        while let Ok(Ok(event)) = tokio::time::timeout(WAIT, socket.events.recv()).await {
            if let SessionFrame::LiveVoice(vizier_core::live_voice::frame::LiveVoiceControl::State {
                state: vizier_core::live_voice::frame::SessionState::Ended,
                reason,
                ..
            }) = event.frame
            {
                ended.push(reason);
                break;
            }
        }
        assert_eq!(
            ended,
            vec![Some(vizier_core::live_voice::frame::EndReason::KeyExpired)],
            "exactly one ending, and its reason is the key's, not a press or a provider"
        );
        // 3. the turn is no longer running — stopping the session is not enough.
        // `busy` is private to `vizier-core`, so it is read through the thing it drives:
        // `abort_turn` sends `Command("abort")` only when the flag was set, and clears it in the
        // same swap. Exactly one abort below therefore means the turn was running and is not any
        // more. A literal `busy == false` assertion needs a public accessor — a production
        // visibility change, which the board's DoD reserves for the Lead.
        // 4. and the cancellation really left: `end()` alone sends no abort
        let mut kinds = Vec::new();
        while let Ok(Ok(envelope)) =
            tokio::time::timeout(std::time::Duration::from_millis(50), socket.inbox.recv_request())
                .await
        {
            kinds.push(request_kind(&envelope.request.content));
        }
        assert_eq!(
            kinds.iter().filter(|kind| *kind == "command:abort").count(),
            1,
            "the running turn is cancelled by exactly one abort, got {kinds:?}"
        );
        // 5. the entry is gone, so a later frame does not resolve to a session that is over
        assert!(
            socket.conn.services.deps().live_voice
                .get(&socket.conversation)
                .is_none(),
            "the registry no longer holds a call that has ended"
        );
    }

    /// The other half: the lapse check ends the call **that key opened**, not every call on the
    /// socket's conversation. A session with no key behind it survives the same frame.
    #[tokio::test]
    async fn a_session_a_person_opened_survives_the_same_call() {
        let mut socket = socket(who(lapsed_key()), "t110-socket-survivor", None).await;

        socket
            .conn
            .handle_live_voice("live_voice_audio", one_audio_frame())
            .await;

        assert_eq!(
            socket.session.state(),
            vizier_core::live_voice::frame::SessionState::Listening,
            "a call with no key behind it is not ended by a key that lapsed"
        );
        let mut kinds = Vec::new();
        while let Ok(Ok(envelope)) =
            tokio::time::timeout(std::time::Duration::from_millis(50), socket.inbox.recv_request())
                .await
        {
            kinds.push(request_kind(&envelope.request.content));
        }
        assert!(
            !kinds.iter().any(|kind| kind == "command:abort"),
            "nothing was cancelled, got {kinds:?}"
        );
        assert!(
            socket.conn.services.deps().live_voice
                .get(&socket.conversation)
                .is_some(),
            "the session is still the socket's"
        );

        socket.conn.services.deps().live_voice.remove(&socket.conversation, &socket.session);
    }


    // ---- GI-05: a revoked key may not start again on the socket that still holds it ----
    //
    // `key_lapsed` above reads the principal, and the principal is stamped once when the socket
    // opens: a key deleted afterwards still looks like a caller to the `start` arm, which only asked
    // what the key was *scoped* to. The two tests below cross that seam — both go through
    // `handle_live_voice`, and both revoke through the service the route calls, so
    // `end_owned_by_key` runs exactly as it does in production.

    /// A caller who may create and revoke keys: `service::api_keys` asks for `settings:api_keys`,
    /// and the revocation has to travel through that service, not through storage.
    fn officer(method: vizier_core::auth::AuthMethod) -> Principal {
        let mut principal = who(method);
        principal.permissions = vec!["settings:api_keys".into()];
        principal
    }

    /// An unscoped key with no expiry: nothing about this caller lapses on its own, so whatever ends
    /// a call in these tests is the revocation and nothing else.
    fn live_key() -> vizier_core::auth::AuthMethod {
        vizier_core::auth::AuthMethod::ApiKey {
            scoped: false,
            key_id: Some("key-a".into()),
            expires_at: None,
        }
    }

    /// The agent this socket is talking to, with live voice on. Written straight into the store:
    /// the subject is what `start` does, not what saving a config does.
    async fn live_voice_agent(socket: &Socket) {
        let config: vizier_core::schema::AgentConfig = serde_json::from_value(serde_json::json!({
            "name": "helper", "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
            "tools": {
                "timeout": "30s",
                "stt": { "enabled": true, "settings": {} },
                "tts": { "enabled": true, "settings": {} }
            },
            "silent_read_initiative_chance": 0.0, "prompt_timeout": "1m",
            "heartbeat_interval": "1m"
        }))
        .expect("a stored agent that can hear and speak");
        socket
            .conn
            .storage
            .create_agent("helper", &config)
            .await
            .expect("the agent is stored");
    }

    /// Mint a key through the service, then present it: the socket's principal and the running call
    /// both name it, which is the state `start` itself leaves behind.
    async fn key_for(socket: &mut Socket) -> String {
        let principal = socket.conn.principal.clone();
        let (key, _raw) = vizier_core::service::api_keys::create_scoped(
            &socket.conn.services,
            &principal,
            "gi05",
            None,
            None,
        )
        .await
        .expect("the key is created");
        socket.conn.principal.method = vizier_core::auth::AuthMethod::ApiKey {
            scoped: false,
            key_id: Some(key.id.clone()),
            expires_at: None,
        };
        socket.session.set_key_origin(Some(vizier_core::live_voice::KeyOrigin {
            key_id: key.id.clone(),
            expires_at: None,
        }));
        key.id
    }

    /// FR-064: the refusal happens **before any session state is created**, and it says nothing
    /// about the agent, the conversation or the calls around it.
    #[tokio::test]
    async fn a_revoked_key_cannot_start_a_second_call_on_the_same_socket() {
        let mut socket = socket(officer(live_key()), "gi05-revoked-start", None).await;
        live_voice_agent(&socket).await;
        let key_id = key_for(&mut socket).await;

        // The revocation production runs: the row goes, then the registry hook that ends the call
        // the key opened.
        let principal = socket.conn.principal.clone();
        vizier_core::service::api_keys::delete(&socket.conn.services, &principal, &key_id)
            .await
            .expect("the key is revoked");

        // The premise, asserted rather than assumed: the revoke took the running call with it. What
        // is left is a socket whose principal still names a key that no longer exists.
        assert!(
            socket.conn.services.deps().live_voice
                .get(&socket.conversation)
                .is_none(),
            "the revoke ends the call it opened, so a second start inherits nothing"
        );
        // Nothing the ending queued is part of the answer under test.
        while socket.out_rx.try_recv().is_ok() {}

        socket
            .conn
            .handle_live_voice("live_voice_start", serde_json::json!({ "live_voice_start": {} }))
            .await;

        let frame = tokio::time::timeout(WAIT, socket.out_rx.recv_async())
            .await
            .expect("a start is answered, not ignored")
            .expect("the socket's queue is open");
        let control: vizier_core::live_voice::frame::LiveVoiceControl =
            serde_json::from_value(frame["live_voice"].clone()).expect("a live voice control frame");

        // 1. refused, not started — and the reason is the key's, not a provider's. Without this the
        // test would pass on today's code for the wrong reason: a start that survives to the engine
        // builder also ends in an error, because this build has no speech provider.
        let refusal = match control {
            vizier_core::live_voice::frame::LiveVoiceControl::Error { kind, message } => {
                assert_eq!(
                    kind,
                    vizier_core::live_voice::frame::EndReason::PermissionWithdrawn,
                    "a key that no longer exists is a permission that is gone"
                );
                message
            }
            other => panic!("a revoked key was answered with {other:?} instead of a refusal"),
        };
        // 2. nothing was created
        assert!(
            socket.conn.services.deps().live_voice
                .get(&socket.conversation)
                .is_none(),
            "a refused start leaves no session behind"
        );
        // 3. and the refusal tells the caller nothing about what it refused (FR-064, last sentence)
        for leak in ["helper", "gi05-revoked-start", "agent", "topic", "session"] {
            assert!(
                !refusal.contains(leak),
                "the refusal names {leak:?}, so it reports the state it refused to touch: {refusal}"
            );
        }
    }

    /// The other half: revoking a key still ends the call it was running, through the one release
    /// path T110 built. This one is a guard — green before GI-05 and after it.
    #[tokio::test]
    async fn a_revoked_key_at_the_socket_still_ends_the_call_it_was_running() {
        let mut socket = socket(officer(live_key()), "gi05-revoked-running", None).await;
        let key_id = key_for(&mut socket).await;

        // A turn is in flight: its request reached the agent and the reply has not come back.
        let running = socket.session.clone();
        tokio::spawn(async move {
            running
                .run_turn(Arc::new(SilentVoice), "hello".into())
                .await
        });
        let submitted = tokio::time::timeout(WAIT, socket.inbox.recv_request())
            .await
            .expect("the turn submits its request")
            .expect("the inbox is open");
        assert_eq!(request_kind(&submitted.request.content), "chat:hello");
        assert_eq!(
            socket.session.state(),
            vizier_core::live_voice::frame::SessionState::Waiting,
            "the call is running when the key is revoked"
        );

        let principal = socket.conn.principal.clone();
        vizier_core::service::api_keys::delete(&socket.conn.services, &principal, &key_id)
            .await
            .expect("the key is revoked");

        // A frame still arrives on the socket that opened the call: the revocation is what ended it,
        // not the frame, and the frame must not resurrect anything.
        socket
            .conn
            .handle_live_voice("live_voice_audio", one_audio_frame())
            .await;

        assert_eq!(
            socket.session.state(),
            vizier_core::live_voice::frame::SessionState::Ended,
            "a revoked key ends the call it opened"
        );
        let mut ended = Vec::new();
        while let Ok(Ok(event)) = tokio::time::timeout(WAIT, socket.events.recv()).await {
            if let SessionFrame::LiveVoice(
                vizier_core::live_voice::frame::LiveVoiceControl::State {
                    state: vizier_core::live_voice::frame::SessionState::Ended,
                    reason,
                    ..
                },
            ) = event.frame
            {
                ended.push(reason);
                break;
            }
        }
        assert_eq!(
            ended,
            vec![Some(vizier_core::live_voice::frame::EndReason::KeyRevoked)],
            "exactly one ending, and its reason is the revocation"
        );
        let mut kinds = Vec::new();
        while let Ok(Ok(envelope)) =
            tokio::time::timeout(std::time::Duration::from_millis(50), socket.inbox.recv_request())
                .await
        {
            kinds.push(request_kind(&envelope.request.content));
        }
        assert_eq!(
            kinds.iter().filter(|kind| *kind == "command:abort").count(),
            1,
            "the running turn is cancelled by exactly one abort, got {kinds:?}"
        );
        assert!(
            socket.conn.services.deps().live_voice
                .get(&socket.conversation)
                .is_none(),
            "the entry is gone with the call"
        );
    }

}
