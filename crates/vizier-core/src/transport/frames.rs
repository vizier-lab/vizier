//! Every frame a chat socket writes to its client, as one type.
//!
//! Sockets carry `serde_json::Value`, but each value is built here, so the OpenAPI document
//! describes what clients receive and the API lock catches a change to it. A frame is one
//! object with a single key naming it, except a turn's reply, which is the bare
//! [`VizierResponse`].

use serde::{Deserialize, Serialize};

use crate::agents::client::ClientCallFrame;
use crate::live_voice::{LiveVoiceControl, LiveVoiceSay, LiveVoiceSpeech};
use crate::questions::model::{Answer, AskState, QuestionState, SensitiveAskRecord};
use crate::schema::session_file::SessionFileRecord;
use crate::schema::{
    ClientCallOutcome, DetachedScriptSnapshot, ReactionEntry, SessionHistory, SubagentSnapshot,
    VizierResponse,
};
use crate::ui_pages::verify::VerifyRequest;

/// One frame on a conversation's socket.
// Built and serialized at once, never stored, so variant sizes do not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(untagged)]
pub enum TopicFrame {
    /// A turn's reply, or one streamed step of it.
    Response(Box<VizierResponse>),
    Event(ServerFrame),
}

impl TopicFrame {
    pub fn to_value(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|e| {
            tracing::error!("could not encode a socket frame: {e}");
            serde_json::Value::Null
        })
    }
}

/// A named frame: `{ "<name>": <body> }`.
// Built and serialized at once, never stored, so variant sizes do not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ServerFrame {
    /// A detached script changed: launched, made a call, ended or was cancelled.
    DetachedScript(DetachedScriptSnapshot),
    /// A worker of this conversation changed.
    Subagent(SubagentSnapshot),
    /// The full current reaction set of one message.
    Reactions {
        message_uid: String,
        reactions: Vec<ReactionEntry>,
    },
    /// A reaction this socket sent was refused.
    ReactionError {
        message_uid: String,
        message: String,
    },
    /// A client tool call. Only the socket with `answer: true` answers it; the others show it.
    ClientToolCall(ClientToolCall),
    /// A client tool call the turn no longer waits for.
    ClientToolCancelled {
        call_id: String,
    },
    /// How a client tool call ended.
    ClientToolOutcome {
        call_id: String,
        outcome: ClientCallOutcome,
    },
    /// The final names of the tools this socket declared, before the model runs.
    ClientToolsResolved {
        protocol: u32,
        tools: Vec<ResolvedClientTool>,
    },
    /// The device that lends its tools to the conversation, on every change and while it stays.
    ClientHost(ClientHost),
    /// A client tool call's newly saved state.
    ClientCallState {
        call_id: String,
        state: serde_json::Value,
    },
    /// One step of a running turn, in the shape `GET …/history` returns.
    HistoryEntry(SessionHistory),
    /// A file saved to the conversation.
    SessionFile {
        file: SessionFileRecord,
    },
    /// The conversation's generated title.
    SessionTitle {
        title: String,
    },
    /// A question set was answered, declined or withdrawn.
    QuestionSet {
        set_id: String,
        state: QuestionState,
        answers: Option<Vec<Answer>>,
        answerer: Option<String>,
    },
    /// A sensitive-input dialog opening. It carries the ask, never a value.
    SensitiveAsk(SensitiveAsk),
    /// A sensitive-input ask closing.
    SensitiveAskClosed {
        ask_id: String,
        outcome: AskState,
    },
    /// Live voice: a control frame for every tab, or reply audio for the owning socket.
    LiveVoice(LiveVoiceFrame),
    /// A segment of a reply for this socket to speak itself, on a call whose voice runs on the
    /// person's computer.
    LiveVoiceSay(LiveVoiceSay),
    /// A page version's check finished.
    UiPageVerified {
        page_id: String,
        version: u32,
        verification: serde_json::Value,
    },
    /// A page's newly saved state.
    UiPageState {
        page_id: String,
        state: serde_json::Value,
        state_seq: u64,
    },
    /// Asks this tab to check a page version and report with `ui_verify_report`.
    UiVerify(VerifyRequest),
    /// Something this socket sent was refused.
    ClientError(ClientError),
}

impl ServerFrame {
    pub fn to_value(self) -> serde_json::Value {
        TopicFrame::Event(self).to_value()
    }
}

impl From<ServerFrame> for TopicFrame {
    fn from(frame: ServerFrame) -> Self {
        Self::Event(frame)
    }
}


/// A client tool call as a socket receives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ClientToolCall {
    #[serde(flatten)]
    pub call: ClientCallFrame,
    /// Whether this socket is the one to answer.
    pub answer: bool,
    /// The call waited for a client to connect.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deferred: bool,
    /// The call is made for a message from another device of the person, which uses this
    /// one's tools in remote mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lent: bool,
}

/// The device whose tools the conversation's other devices may use (remote mode).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ClientHost {
    pub host_id: String,
    /// The device's name.
    pub name: String,
    /// What it lends, in words to show.
    pub lends: Vec<String>,
    pub state: ClientHostState,
    /// While connected: treat the host as offline when this many milliseconds pass without
    /// another frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fresh_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ClientHostState {
    Connected,
    /// Not reachable now; its tools return when it reconnects.
    Offline,
    /// The person turned remote mode off.
    Off,
}

/// One declared client tool and the name the model sees it by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ResolvedClientTool {
    pub category: String,
    pub tool: String,
    pub category_name: String,
    pub name: String,
    pub ends_turn: bool,
}

/// The sensitive-input dialog: what is asked, and what a person may submit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SensitiveAsk {
    pub ask_id: String,
    pub label: Option<String>,
    pub purpose: String,
    pub protected: bool,
    pub min_bytes: usize,
    pub max_bytes: usize,
    pub expires_at: chrono::DateTime<chrono::Local>,
}

impl From<&SensitiveAskRecord> for SensitiveAsk {
    fn from(ask: &SensitiveAskRecord) -> Self {
        use crate::questions::limits;
        Self {
            ask_id: ask.ask_id.clone(),
            label: ask.label.clone(),
            purpose: ask.purpose.clone(),
            protected: true,
            // The redactor's own bounds, so the dialog can warn before submission, not after.
            min_bytes: limits::MIN_SENSITIVE_VALUE_BYTES,
            max_bytes: limits::MAX_SENSITIVE_VALUE_BYTES,
            expires_at: ask.requested_at
                + chrono::Duration::from_std(limits::ASK_WAIT).unwrap_or_default(),
        }
    }
}

/// The body of a `live_voice` frame; `type` tells them apart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(untagged)]
pub enum LiveVoiceFrame {
    Speech(LiveVoiceSpeech),
    Control(LiveVoiceControl),
}

/// A refusal of something the socket sent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ClientError {
    pub code: String,
    pub message: String,
    /// The client tool call it concerns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    /// The refused message's own `timestamp`, so its sender can say it was not sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_timestamp: Option<serde_json::Value>,
    /// The question set a refused answer was for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_id: Option<String>,
    /// The rule an invalid answer broke.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// The first question to blame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question_id: Option<String>,
}

impl ClientError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            call_id: None,
            request_timestamp: None,
            set_id: None,
            rule: None,
            question_id: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A frame keeps its shape through the typed form: what core builds is what the schema says.
    fn round_trips(frame: serde_json::Value) {
        let typed: TopicFrame = serde_json::from_value(frame.clone())
            .unwrap_or_else(|e| panic!("{frame} is not a TopicFrame: {e}"));
        assert_eq!(typed.to_value(), frame);
        assert!(
            matches!(typed, TopicFrame::Event(_)),
            "{frame} read as a reply"
        );
    }

    #[test]
    fn named_frames_are_one_key_objects() {
        let frame = ServerFrame::SessionTitle {
            title: "Plans".into(),
        }
        .to_value();
        assert_eq!(frame, json!({ "session_title": { "title": "Plans" } }));
    }

    #[test]
    fn a_client_error_writes_only_what_it_has() {
        let mut error = ClientError::new("invalid_file", "no such upload");
        error.call_id = Some("c1".into());
        assert_eq!(
            ServerFrame::ClientError(error).to_value(),
            json!({ "client_error": { "code": "invalid_file", "message": "no such upload", "call_id": "c1" } })
        );
    }

    #[test]
    fn a_client_tool_call_carries_the_call_and_who_answers() {
        let call = ClientCallFrame {
            call_id: "c1".into(),
            name: "browser_open".into(),
            category: "web_browser".into(),
            tool: "open".into(),
            arguments: json!({ "url": "https://example.com" }),
        };
        let frame = call.wire(true);
        assert_eq!(frame["client_tool_call"]["answer"], true);
        assert_eq!(
            frame["client_tool_call"]["arguments"]["url"],
            "https://example.com"
        );
        round_trips(frame);
    }

    #[test]
    fn a_host_frame_leaves_out_what_does_not_apply() {
        let host = |state, fresh_ms| {
            ServerFrame::ClientHost(ClientHost {
                host_id: "h1".into(),
                name: "MacBook Pro".into(),
                lends: vec!["Web browser".into()],
                state,
                fresh_ms,
            })
            .to_value()
        };
        assert_eq!(
            host(ClientHostState::Connected, Some(45_000)),
            json!({ "client_host": { "host_id": "h1", "name": "MacBook Pro", "lends": ["Web browser"], "state": "connected", "fresh_ms": 45000 } })
        );
        assert!(host(ClientHostState::Off, None)["client_host"].get("fresh_ms").is_none());
        round_trips(host(ClientHostState::Offline, None));
    }

    #[test]
    fn live_voice_audio_and_control_share_the_frame() {
        let speech = ServerFrame::LiveVoice(LiveVoiceFrame::Speech(LiveVoiceSpeech::new(
            3,
            0,
            &[0, 1],
            true,
        )))
        .to_value();
        assert!(crate::live_voice::frame::is_speech_frame(&speech));
        round_trips(speech);
        let control = ServerFrame::LiveVoice(LiveVoiceFrame::Control(LiveVoiceControl::Stall {
            dropped: 2,
        }))
        .to_value();
        assert!(!crate::live_voice::frame::is_speech_frame(&control));
        round_trips(control);
    }

    #[test]
    fn a_segment_to_speak_is_a_frame_of_its_own() {
        let say = ServerFrame::LiveVoiceSay(LiveVoiceSay {
            generation: 3,
            seq: 1,
            text: "It is done.".into(),
            last: true,
            history_uid: Some("h-1".into()),
        })
        .to_value();
        assert_eq!(
            say,
            json!({ "live_voice_say": {
                "generation": 3, "seq": 1, "text": "It is done.", "final": true, "history_uid": "h-1"
            } })
        );
        assert!(!crate::live_voice::frame::is_speech_frame(&say), "only audio may be dropped");
        round_trips(say);
    }

    #[test]
    fn a_reply_is_the_bare_response() {
        let response = VizierResponse::default();
        let frame = TopicFrame::Response(Box::new(response.clone())).to_value();
        assert_eq!(frame, serde_json::to_value(&response).unwrap());
        assert!(matches!(
            serde_json::from_value(frame).unwrap(),
            TopicFrame::Response(_)
        ));
    }
}
