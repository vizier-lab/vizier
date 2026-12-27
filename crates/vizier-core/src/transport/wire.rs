//! A turn's request as it travels on `agent.{id}.req`.

use serde::{Deserialize, Serialize};
use vizier_schema::{BusError, Envelope, Subject};

use super::VizierRequestEnvelope;
use crate::agents::client::ClientBinding;
use crate::schema::{Borrower, VizierRequest, VizierSession};

/// `Envelope.kind` of a turn's request.
pub const KIND_REQUEST: &str = "request";

pub const HEADER_TURN_ID: &str = "x-vizier-turn-id";
pub const HEADER_RESUMED: &str = "x-vizier-resumed";
pub const HEADER_TRACEPARENT: &str = "traceparent";
pub const HEADER_TRACESTATE: &str = "tracestate";

/// The request itself plus the fields `VizierRequest` keeps out of its own serde form because
/// they are never stored or accepted from a client.
#[derive(Serialize, Deserialize)]
struct RequestWire {
    session: VizierSession,
    request: VizierRequest,
    #[serde(default)]
    transient: bool,
    #[serde(default)]
    client: Option<ClientBinding>,
    #[serde(default)]
    borrower: Option<Borrower>,
}

/// The request's envelope, addressed to reply at `reply_to`. The trace and the journal ids ride
/// as headers so a re-sent request keeps them.
pub fn encode_request(
    envelope: &VizierRequestEnvelope,
    reply_to: Option<Subject>,
) -> Result<Envelope, BusError> {
    let wire = RequestWire {
        session: envelope.session.clone(),
        transient: envelope.request.transient,
        client: envelope.request.client.clone(),
        borrower: envelope.request.borrower.clone(),
        request: envelope.request.clone(),
    };
    let mut out = Envelope::json(KIND_REQUEST, &wire)?;
    out.reply_to = reply_to;
    out.queued_at_ms = envelope.request.trace.enqueued_at_ms;
    if let Some(parent) = &envelope.request.trace.traceparent {
        out.headers.insert(HEADER_TRACEPARENT.into(), parent.clone());
    }
    if let Some(state) = &envelope.request.trace.tracestate {
        out.headers.insert(HEADER_TRACESTATE.into(), state.clone());
    }
    if let Some(id) = envelope.turn_id {
        out.headers.insert(HEADER_TURN_ID.into(), id.to_string());
    }
    if envelope.resumed {
        out.headers.insert(HEADER_RESUMED.into(), "1".into());
    }
    Ok(out)
}

/// The inverse of [`encode_request`], except for `response_tx`, which the receiver builds from
/// `envelope.reply_to` (the caller of this function does).
pub fn decode_request(envelope: &Envelope) -> Result<VizierRequestEnvelope, BusError> {
    let wire: RequestWire = envelope.decode()?;
    let mut request = wire.request;
    request.transient = wire.transient;
    request.client = wire.client;
    request.borrower = wire.borrower;
    request.trace.traceparent = envelope.header(HEADER_TRACEPARENT).map(str::to_string);
    request.trace.tracestate = envelope.header(HEADER_TRACESTATE).map(str::to_string);
    request.trace.enqueued_at_ms = envelope.queued_at_ms;
    Ok(VizierRequestEnvelope {
        session: wire.session,
        request,
        response_tx: None,
        turn_id: envelope.header(HEADER_TURN_ID).and_then(|v| v.parse().ok()),
        resumed: envelope.header(HEADER_RESUMED).is_some(),
    })
}

// --- agent commands ---------------------------------------------------------------------------

use std::collections::HashMap;

use tokio::sync::oneshot;

use crate::schema::{
    AgentCommand, AgentCommandResult, AgentHealthStatus, 
    IntegrationStatus, SpeechFailure, SpokenAudio, VizierAttachment, agent::AgentConfig,
};

/// `Envelope.kind` of an agent command request.
pub const KIND_AGENT_COMMAND: &str = "agent_command";
/// `Envelope.kind` of its reply.
pub const KIND_AGENT_REPLY: &str = "agent_reply";
/// `Envelope.kind` of an agent-scoped command request, the one that travels on
/// `agent.{id}.cmd` and names the agent it is about.
pub const KIND_AGENT_SCOPED_COMMAND: &str = "agent_scoped_command";
/// `Envelope.kind` of its reply.
pub const KIND_AGENT_SCOPED_REPLY: &str = "agent_scoped_reply";
/// `Envelope.kind` of a reply whose payload is PCM and not JSON, which would inflate it.
pub const KIND_AGENT_AUDIO_REPLY: &str = "agent_audio_reply";

/// An [`AgentCommand`] without the in-process slot its answer is read from: what travels on
/// `agents.cmd`. The answer comes back as the bus reply.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AgentCommandRequest {
    Create { agent_id: String, config: AgentConfig },
    Update { agent_id: String, config: AgentConfig },
    Delete { agent_id: String, delete_workspace: bool },
    HealthCheck,
    /// One agent's health. The fleet-wide `HealthCheck` is the list of every agent the
    /// manager holds; this one is the agent the caller named.
    AgentHealth { agent_id: String },
    RefreshIntegrations { agent_id: String },
    IntegrationStatus { agent_id: String },
    Restart { agent_id: String },
    RunCheck { agent_id: String, check: crate::schema::trigger::MonitorCheck },
    Transcribe { agent_id: String, session: VizierSession, recording: VizierAttachment },
    Speak { agent_id: String, session: VizierSession, text: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AgentCommandReply {
    Result(AgentCommandResult),
    Health(Vec<AgentHealthStatus>),
    /// One agent's health.
    AgentHealth(AgentHealthStatus),
    Status(HashMap<String, IntegrationStatus>),
    Check(crate::schema::trigger::CheckOutcome),
    Transcript(Result<String, SpeechFailure>),
    /// Travels as the raw payload of a [`KIND_AGENT_AUDIO_REPLY`], never as JSON.
    #[serde(skip)]
    Audio(Vec<u8>),
    /// The audio was too long for one message and is in the blob store.
    AudioStored { key: String },
    NoAudio(SpeechFailure),
    Done,
    /// The manager took the command and dropped its slot without answering.
    Dropped,
}

impl AgentCommandReply {
    /// The reply's envelope, of `kind` unless it is audio.
    pub fn encode(self, kind: &str) -> Result<Envelope, BusError> {
        match self {
            Self::Audio(pcm) => Envelope::new(KIND_AGENT_AUDIO_REPLY, pcm),
            reply => Envelope::json(kind, &reply),
        }
    }

    pub fn decode(envelope: Envelope) -> Result<Self, BusError> {
        match envelope.kind.as_str() {
            KIND_AGENT_AUDIO_REPLY => Ok(Self::Audio(envelope.payload)),
            _ => envelope.decode(),
        }
    }
}

/// Where the answer to a command goes on the side that sent it.
pub enum Awaiting {
    Result(oneshot::Sender<AgentCommandResult>),
    Health(oneshot::Sender<Vec<AgentHealthStatus>>),
    AgentHealth(oneshot::Sender<AgentHealthStatus>),
    Status(oneshot::Sender<HashMap<String, IntegrationStatus>>),
    Check(oneshot::Sender<crate::schema::trigger::CheckOutcome>),
    Transcript(oneshot::Sender<Result<String, SpeechFailure>>),
    Audio(oneshot::Sender<Result<SpokenAudio, SpeechFailure>>),
    Nothing,
}

impl Awaiting {
    /// Hand the bus reply to whoever is waiting on the command.
    pub fn fulfil(self, reply: AgentCommandReply) {
        match (self, reply) {
            (Self::Result(tx), AgentCommandReply::Result(r)) => {
                let _ = tx.send(r);
            }
            (Self::Health(tx), AgentCommandReply::Health(h)) => {
                let _ = tx.send(h);
            }
            (Self::AgentHealth(tx), AgentCommandReply::AgentHealth(h)) => {
                let _ = tx.send(h);
            }
            (Self::Status(tx), AgentCommandReply::Status(s)) => {
                let _ = tx.send(s);
            }
            (Self::Check(tx), AgentCommandReply::Check(c)) => {
                let _ = tx.send(c);
            }
            (Self::Transcript(tx), AgentCommandReply::Transcript(t)) => {
                let _ = tx.send(t);
            }
            (Self::Audio(tx), AgentCommandReply::Audio(pcm)) => {
                let _ = tx.send(Ok(SpokenAudio::Pcm(pcm)));
            }
            (Self::Audio(tx), AgentCommandReply::AudioStored { key }) => {
                let _ = tx.send(Ok(SpokenAudio::Stored { key }));
            }
            (Self::Audio(tx), AgentCommandReply::NoAudio(why)) => {
                let _ = tx.send(Err(why));
            }
            _ => {}
        }
    }

    /// The sender's slot is dropped unanswered: its receiver reads a closed channel, as it
    /// did when the manager stopped.
    pub fn abandon(self) {}
}

/// The wire form of `cmd`, and the slot its reply fills.
pub fn split_agent_command(cmd: AgentCommand) -> (AgentCommandRequest, Awaiting) {
    match cmd {
        AgentCommand::Create { agent_id, config, resp } => {
            (AgentCommandRequest::Create { agent_id, config }, Awaiting::Result(resp))
        }
        AgentCommand::Update { agent_id, config, resp } => {
            (AgentCommandRequest::Update { agent_id, config }, Awaiting::Result(resp))
        }
        AgentCommand::Delete { agent_id, delete_workspace, resp } => (
            AgentCommandRequest::Delete { agent_id, delete_workspace },
            Awaiting::Result(resp),
        ),
        AgentCommand::HealthCheck { resp } => (AgentCommandRequest::HealthCheck, Awaiting::Health(resp)),
        AgentCommand::AgentHealth { agent_id, resp } => (
            AgentCommandRequest::AgentHealth { agent_id },
            Awaiting::AgentHealth(resp),
        ),
        AgentCommand::RefreshIntegrations { agent_id } => {
            (AgentCommandRequest::RefreshIntegrations { agent_id }, Awaiting::Nothing)
        }
        AgentCommand::IntegrationStatus { agent_id, resp } => {
            (AgentCommandRequest::IntegrationStatus { agent_id }, Awaiting::Status(resp))
        }
        AgentCommand::Restart { agent_id, resp } => {
            (AgentCommandRequest::Restart { agent_id }, Awaiting::Result(resp))
        }
        AgentCommand::RunCheck { agent_id, check, resp } => {
            (AgentCommandRequest::RunCheck { agent_id, check }, Awaiting::Check(resp))
        }
        AgentCommand::Transcribe { agent_id, session, recording, resp } => {
            (AgentCommandRequest::Transcribe { agent_id, session, recording }, Awaiting::Transcript(resp))
        }
        AgentCommand::Speak { agent_id, session, text, resp } => {
            (AgentCommandRequest::Speak { agent_id, session, text }, Awaiting::Audio(resp))
        }
    }
}

/// What the manager waits on to answer a command it has taken off the bus.
pub enum Answer {
    Result(oneshot::Receiver<AgentCommandResult>),
    Health(oneshot::Receiver<Vec<AgentHealthStatus>>),
    AgentHealth(oneshot::Receiver<AgentHealthStatus>),
    Status(oneshot::Receiver<HashMap<String, IntegrationStatus>>),
    Check(oneshot::Receiver<crate::schema::trigger::CheckOutcome>),
    Transcript(oneshot::Receiver<Result<String, SpeechFailure>>),
    Audio(oneshot::Receiver<Result<SpokenAudio, SpeechFailure>>),
    Nothing,
}

impl Answer {
    /// The reply to publish, once the command has been handled. `None` when the handler
    /// dropped its slot without answering.
    pub async fn into_reply(self) -> Option<AgentCommandReply> {
        match self {
            Self::Result(rx) => rx.await.ok().map(AgentCommandReply::Result),
            Self::Health(rx) => rx.await.ok().map(AgentCommandReply::Health),
            Self::AgentHealth(rx) => rx.await.ok().map(AgentCommandReply::AgentHealth),
            Self::Status(rx) => rx.await.ok().map(AgentCommandReply::Status),
            Self::Check(rx) => rx.await.ok().map(AgentCommandReply::Check),
            Self::Transcript(rx) => rx.await.ok().map(AgentCommandReply::Transcript),
            Self::Audio(rx) => rx.await.ok().map(|said| match said {
                Ok(SpokenAudio::Pcm(pcm)) => AgentCommandReply::Audio(pcm),
                Ok(SpokenAudio::Stored { key }) => AgentCommandReply::AudioStored { key },
                Err(why) => AgentCommandReply::NoAudio(why),
            }),
            Self::Nothing => Some(AgentCommandReply::Done),
        }
    }
}

/// The in-process command for `request`, and the slot its answer will arrive in.
pub fn open_agent_command(request: AgentCommandRequest) -> (AgentCommand, Answer) {
    match request {
        AgentCommandRequest::Create { agent_id, config } => {
            let (resp, rx) = oneshot::channel();
            (AgentCommand::Create { agent_id, config, resp }, Answer::Result(rx))
        }
        AgentCommandRequest::Update { agent_id, config } => {
            let (resp, rx) = oneshot::channel();
            (AgentCommand::Update { agent_id, config, resp }, Answer::Result(rx))
        }
        AgentCommandRequest::Delete { agent_id, delete_workspace } => {
            let (resp, rx) = oneshot::channel();
            (AgentCommand::Delete { agent_id, delete_workspace, resp }, Answer::Result(rx))
        }
        AgentCommandRequest::HealthCheck => {
            let (resp, rx) = oneshot::channel();
            (AgentCommand::HealthCheck { resp }, Answer::Health(rx))
        }
        AgentCommandRequest::AgentHealth { agent_id } => {
            let (resp, rx) = oneshot::channel();
            (AgentCommand::AgentHealth { agent_id, resp }, Answer::AgentHealth(rx))
        }
        AgentCommandRequest::RefreshIntegrations { agent_id } => {
            (AgentCommand::RefreshIntegrations { agent_id }, Answer::Nothing)
        }
        AgentCommandRequest::IntegrationStatus { agent_id } => {
            let (resp, rx) = oneshot::channel();
            (AgentCommand::IntegrationStatus { agent_id, resp }, Answer::Status(rx))
        }
        AgentCommandRequest::Restart { agent_id } => {
            let (resp, rx) = oneshot::channel();
            (AgentCommand::Restart { agent_id, resp }, Answer::Result(rx))
        }
        AgentCommandRequest::RunCheck { agent_id, check } => {
            let (resp, rx) = oneshot::channel();
            (AgentCommand::RunCheck { agent_id, check, resp }, Answer::Check(rx))
        }
        AgentCommandRequest::Transcribe { agent_id, session, recording } => {
            let (resp, rx) = oneshot::channel();
            (AgentCommand::Transcribe { agent_id, session, recording, resp }, Answer::Transcript(rx))
        }
        AgentCommandRequest::Speak { agent_id, session, text } => {
            let (resp, rx) = oneshot::channel();
            (AgentCommand::Speak { agent_id, session, text, resp }, Answer::Audio(rx))
        }
    }
}

// --- memory operations ------------------------------------------------------------------------

use crate::schema::{MemoryOpRequest, MemoryOpResponse};

/// `Envelope.kind` of a memory operation and of its reply.
pub const KIND_MEMORY_OP: &str = "memory_op";
pub const KIND_MEMORY_OP_REPLY: &str = "memory_op_reply";

/// The answer to a memory operation. Errors cross as text; the caller rebuilds its own error.
#[derive(Debug, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum MemoryOpReply {
    Ok(MemoryOpResponse),
    Err { message: String },
}

// --- dreams and the command socket -----------------------------------------------------------

pub const KIND_DREAM_COMMAND: &str = "dream_command";
pub const KIND_CLEANUP_COMMAND: &str = "cleanup_command";
pub const KIND_CLEANUP_REPLY: &str = "cleanup_reply";
pub const KIND_COMMAND_REQUEST: &str = "command_request";
pub const KIND_COMMAND_RESPONSE: &str = "command_response";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{VizierAttachmentContent, VizierChannelId};

    fn call() -> VizierSession {
        VizierSession("a".into(), VizierChannelId::System, Some("t".into()))
    }

    /// Send `cmd` through its wire form, answer it with `answer`, and hand the reply back.
    async fn round_trip(cmd: AgentCommand, answer: impl FnOnce(AgentCommand)) -> Envelope {
        let (request, awaiting) = split_agent_command(cmd);
        let sent = Envelope::json(KIND_AGENT_SCOPED_COMMAND, &request).unwrap();
        let (command, slot) = open_agent_command(sent.decode().unwrap());
        answer(command);
        let reply = slot.into_reply().await.unwrap().encode(KIND_AGENT_SCOPED_REPLY).unwrap();
        awaiting.fulfil(AgentCommandReply::decode(reply.clone()).unwrap());
        reply
    }

    #[tokio::test]
    async fn a_recording_goes_by_reference_and_its_words_come_back() {
        let recording = VizierAttachment {
            filename: "u-1.wav".into(),
            content: VizierAttachmentContent::Local("/files/u-1".into()),
        };
        let (resp, words) = oneshot::channel();
        let cmd = AgentCommand::Transcribe { agent_id: "a".into(), session: call(), recording, resp };
        round_trip(cmd, |got| match got {
            AgentCommand::Transcribe { agent_id, session, recording, resp } => {
                assert_eq!((agent_id.as_str(), session), ("a", call()));
                assert_eq!(recording.filename, "u-1.wav");
                resp.send(Ok("hello".into())).unwrap();
            }
            _ => panic!("another command arrived"),
        })
        .await;
        assert_eq!(words.await.unwrap(), Ok("hello".into()));
    }

    #[tokio::test]
    async fn speech_comes_back_as_raw_bytes() {
        for said in [
            Ok(SpokenAudio::Pcm(vec![0, 255, 7, 1])),
            Ok(SpokenAudio::Stored { key: "speech/x".into() }),
            Err(SpeechFailure::NoVoice),
        ] {
            let (resp, heard) = oneshot::channel();
            let cmd = AgentCommand::Speak { agent_id: "a".into(), session: call(), text: "hi".into(), resp };
            let expected = said.clone();
            let reply = round_trip(cmd, |got| match got {
                AgentCommand::Speak { text, resp, .. } => {
                    assert_eq!(text, "hi");
                    resp.send(said).unwrap();
                }
                _ => panic!("another command arrived"),
            })
            .await;
            if let Ok(SpokenAudio::Pcm(pcm)) = &expected {
                assert_eq!(reply.kind, KIND_AGENT_AUDIO_REPLY);
                assert_eq!(&reply.payload[..], &pcm[..]);
            }
            assert_eq!(heard.await.unwrap(), expected);
        }
    }

    #[test]
    fn a_command_this_build_does_not_know_is_not_decoded() {
        let sent = Envelope::json(KIND_AGENT_SCOPED_COMMAND, &serde_json::json!({ "Sing": { "agent_id": "a" } })).unwrap();
        assert!(sent.decode::<AgentCommandRequest>().is_err());
    }

    #[test]
    fn a_borrower_crosses_the_bus_and_is_never_read_from_a_client() {
        let borrower = Borrower { user_id: "u1".into(), connection_id: "c1".into() };
        let envelope = VizierRequestEnvelope {
            session: VizierSession("a".into(), VizierChannelId::System, None),
            request: VizierRequest { borrower: Some(borrower.clone()), ..Default::default() },
            response_tx: None,
            turn_id: None,
            resumed: false,
        };
        let sent = encode_request(&envelope, None).unwrap();
        assert_eq!(decode_request(&sent).unwrap().request.borrower, Some(borrower));

        let mut claimed = serde_json::to_value(&envelope.request).unwrap();
        assert!(claimed.get("borrower").is_none(), "nor stored");
        claimed["borrower"] = serde_json::json!({ "user_id": "u1", "connection_id": "c1" });
        assert!(serde_json::from_value::<VizierRequest>(claimed).unwrap().borrower.is_none());
    }
}
