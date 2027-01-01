use anyhow::Result;
use chrono::{DateTime, Local};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    agents::agent::model::{PROMPT_TIMED_OUT, PROVIDER_UNAVAILABLE, RATE_LIMITED},
    error::VizierError,
    llm::types::{Message, Part},
    schema::VizierAttachment,
};

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct VizierResponseStats {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub total_cached_input_tokens: u64,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_tokens: u64,
    pub duration: tokio::time::Duration,
    pub cache_creation_input_tokens: u64,
    pub total_cache_creation_input_tokens: u64,
    pub current_context_size: Option<u64>,
    pub context_window: Option<u64>,
    /// The turn reached `thinking_depth`, and the reply is what it had by then (#48).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub depth_exhausted: bool,
    /// The turn ended because this turn-ending tool succeeded, not because the model answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_by_tool: Option<String>,
    /// The provider and model that answered, for the usage view's cost estimate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<String>))]
    pub provider: Option<crate::config::provider::ProviderId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// How the real model was chosen for a reply through a collection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<RouteInfo>,
    /// Every other real model that did work for the reply, with its tokens.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also_used: Vec<AlsoUsed>,
    /// The images generated while working on the reply.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImagesMade>,
}

/// One image generation call made for a reply.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ImagesMade {
    pub provider: String,
    pub model: String,
    pub count: u64,
    /// The estimate at the time of the reply; absent when the model has no known price.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

/// Why a rule or a fallback led to a model, as `route.reason` sends it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RouteReason {
    Rule {
        when: crate::schema::RuleWhen,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        topic: Option<String>,
    },
    Fallback {
        from: crate::schema::RealModel,
        cause: crate::llm::failure::Cause,
    },
}

/// How a reply through a collection chose its real model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RouteInfo {
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub collection: crate::config::provider::ProviderId,
    /// The collection model's id.
    pub model: String,
    /// What the rules picked, before any fallback.
    pub chosen: crate::schema::RealModel,
    /// Absent when the usual model answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<RouteReason>,
}

/// Another real model that worked on a reply, with its token counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AlsoUsed {
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub provider: crate::config::provider::ProviderId,
    pub model: String,
    pub input_tokens: u64,
    #[serde(default)]
    pub cached_input_tokens: u64,
    #[serde(default)]
    pub cache_creation_input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct VizierResponse {
    pub timestamp: DateTime<Local>,
    pub content: VizierResponseContent,
    pub attachments: Vec<VizierAttachment>,
    /// The `session_history` uid this response was saved as. Set by whoever saved it,
    /// after the save, so it is never part of the stored `data`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_uid: Option<String>,
    /// The turn was interrupted by a restart and carried on afterwards.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resumed: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    Completion,
    ToolTimeout,
    PromptTimeout,
    /// The provider kept rate limiting after every retry.
    RateLimited,
    /// The provider kept failing transiently (5xx, dropped connection, no answer) after every
    /// retry.
    ProviderUnavailable,
    /// The agent itself is down: it failed to start and is waiting to be restarted.
    AgentUnavailable,
    /// The model is not allowed for the role this work runs under.
    ModelNotAllowed,
}

/// The phrase an error carries when a role does not allow the model.
pub const MODEL_NOT_ALLOWED: &str = "is not allowed for this role";

impl ErrorKind {
    /// Classify an error string into the appropriate `ErrorKind`.
    /// Used by the agent when persisting errors and by the transport
    /// when forwarding errors to live channels, so the two paths stay
    /// in sync.
    pub fn classify(err_str: &str) -> Self {
        if err_str.contains(MODEL_NOT_ALLOWED) {
            ErrorKind::ModelNotAllowed
        } else if err_str.contains("timed out") && err_str.contains("Tool") {
            ErrorKind::ToolTimeout
        } else if err_str.contains("thinking depth") || err_str.contains(PROMPT_TIMED_OUT) {
            ErrorKind::PromptTimeout
        } else if err_str.contains(RATE_LIMITED) {
            ErrorKind::RateLimited
        } else if err_str.contains(PROVIDER_UNAVAILABLE) {
            ErrorKind::ProviderUnavailable
        } else {
            ErrorKind::Completion
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ErrorKind::Completion => "completion",
            ErrorKind::ToolTimeout => "tool_timeout",
            ErrorKind::PromptTimeout => "prompt_timeout",
            ErrorKind::RateLimited => "rate_limited",
            ErrorKind::ProviderUnavailable => "provider_unavailable",
            ErrorKind::AgentUnavailable => "agent_unavailable",
            ErrorKind::ModelNotAllowed => "model_not_allowed",
        }
    }

    /// How a chat channel titles the error for a person.
    pub fn label(&self) -> &'static str {
        match self {
            ErrorKind::Completion => "Completion Error",
            ErrorKind::ToolTimeout => "Tool Timeout",
            ErrorKind::PromptTimeout => "Prompt Timeout",
            ErrorKind::RateLimited => "Rate Limited",
            ErrorKind::ProviderUnavailable => "Provider Unavailable",
            ErrorKind::AgentUnavailable => "Agent Unavailable",
            ErrorKind::ModelNotAllowed => "Model Not Allowed",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum VizierResponseContent {
    ThinkingStart,
    Thinking(String),
    ToolChoice {
        name: String,
        args: serde_json::Value,
    },
    ToolResponse {
        response: serde_json::Value,
    },
    Message {
        content: String,
        stats: Option<VizierResponseStats>,
    },
    AudioReply(
        VizierAttachment,
        Option<String>,
        Option<VizierResponseStats>,
    ),
    Error {
        kind: ErrorKind,
        message: String,
    },
    #[default]
    Empty,
    Abort,
    /// Sent once on a waiting message's own sender when a running turn read it at a round
    /// boundary: that message has no turn of its own, and the
    /// running turn's reply answers it. Renderers end quietly on it.
    Steered,
    Checkpoint {
        handover: Option<String>,
    },
}

impl VizierResponse {
    /// Whether this frame ends the turn, so a reader waiting on a response channel can stop.
    ///
    /// Every path that consumes a turn's frames reads this one predicate — a scheduled task, a
    /// dream cycle, a chat-platform renderer — because a failure **is** the end of a turn: without
    /// [`VizierResponseContent::Error`] among them a scheduled task would keep waiting for a
    /// frame that will never come. `Abort` and `Empty` are turns that produced nothing,
    /// and `Message`/`AudioReply` are turns that answered.
    pub fn ends_turn(&self) -> bool {
        matches!(
            self.content,
            VizierResponseContent::Message { .. }
                | VizierResponseContent::AudioReply(..)
                | VizierResponseContent::Abort
                | VizierResponseContent::Steered
                | VizierResponseContent::Empty
                | VizierResponseContent::Error { .. }
        )
    }

    /// This tool response as the result of call `call_id`.
    pub async fn to_tool_result(
        &self,
        call_id: String,
        resolver: &dyn crate::schema::request::AttachmentResolver,
    ) -> Result<Message> {
        let text = match &self.content {
            VizierResponseContent::Message { content, stats: _ } => content.clone(),
            VizierResponseContent::AudioReply(_, Some(content), _) => content.clone(),
            VizierResponseContent::AudioReply(_, None, _) => "[Audio reply]".to_string(),
            VizierResponseContent::ToolResponse { response } => serde_json::to_string(&response)?,
            VizierResponseContent::Error { kind, message } => {
                format!("[Error: {}] {}", kind.as_str(), message)
            }
            _ => return Err(VizierError("unimplemented".into()).into()),
        };
        let mut content = vec![Part::Text(text)];
        for attachment in &self.attachments {
            content.push(attachment.to_part(resolver).await?);
        }
        Ok(Message::ToolResult {
            call_id,
            content,
            record: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A failure ends a turn exactly like an answer: the scheduler, the dream cycle and the chat
    /// renderers all read this one predicate, so a frame they disagreed about would be a turn that
    /// never ends.
    #[test]
    fn a_turn_ends_on_an_answer_a_failure_or_a_stop() {
        let frame = |content| VizierResponse {
            content,
            ..Default::default()
        };
        for ending in [
            VizierResponseContent::Message {
                content: "done".into(),
                stats: None,
            },
            VizierResponseContent::Error {
                kind: ErrorKind::Completion,
                message: "the AWS SSO session has ended".into(),
            },
            VizierResponseContent::Abort,
            VizierResponseContent::Empty,
        ] {
            assert!(frame(ending.clone()).ends_turn(), "{ending:?}");
        }
        for middle in [
            VizierResponseContent::ThinkingStart,
            VizierResponseContent::Thinking("…".into()),
            VizierResponseContent::ToolChoice {
                name: "read_file".into(),
                args: serde_json::json!({}),
            },
            VizierResponseContent::ToolResponse {
                response: serde_json::json!({}),
            },
            VizierResponseContent::Checkpoint { handover: None },
        ] {
            assert!(!frame(middle.clone()).ends_turn(), "{middle:?}");
        }
    }

    /// A reply's stats are counts, durations and the names of the model and the turn-ending tool.
    /// Pinning the key list means a free-text field cannot join them unnoticed, which is what
    /// keeps a supplied value from riding along (US5 #4).
    #[test]
    fn a_replys_stats_hold_counts_and_names_only() {
        let stats = VizierResponseStats {
            depth_exhausted: true,
            ended_by_tool: Some("ask_question".into()),
            current_context_size: Some(1),
            context_window: Some(1),
            provider: Some(crate::config::provider::ProviderId::DUMMYPLUG),
            model: Some("m".into()),
            ..Default::default()
        };
        let value = serde_json::to_value(stats).unwrap();
        let mut keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "cache_creation_input_tokens",
                "cached_input_tokens",
                "context_window",
                "current_context_size",
                "depth_exhausted",
                "duration",
                "ended_by_tool",
                "input_tokens",
                "model",
                "provider",
                "total_cache_creation_input_tokens",
                "total_cached_input_tokens",
                "total_input_tokens",
                "total_output_tokens",
                "total_tokens",
            ]
        );
        for (key, v) in value.as_object().unwrap() {
            assert!(
                v.is_number() || v.is_boolean() || v.is_object() || matches!(key.as_str(), "ended_by_tool" | "model" | "provider"),
                "{key} is free text"
            );
        }
    }
}
