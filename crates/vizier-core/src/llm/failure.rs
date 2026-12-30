//! What a failed call means for the model that made it: whether another model may be tried,
//! whether that model is paused, and the cause shown to a person.

use serde::{Deserialize, Serialize};

use super::error::LlmError;

/// Why a model was passed over or failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// Rate limited after the retries made for the call.
    RateLimited,
    /// Unreachable: a 5xx, a dropped connection, or no answer in time.
    Unavailable,
    /// A rejected or missing credential.
    KeyRejected,
    /// The account has no credit left.
    NoCredit,
    /// The provider does not have this model.
    Missing,
    /// The message is longer than the model's context.
    TooLong,
    /// The provider or model refused the request for its content.
    Refused,
    /// A bad request that another model would not fix.
    RequestError,
    /// The work ran out of time.
    OutOfTime,
    /// The model cannot read the attached images.
    NoImages,
    /// The model takes fewer reference images than the request gives.
    NoReferences,
    /// The model does not understand the requested size.
    BadSize,
    /// The model failed a moment ago and is passed over until its pause ends.
    Paused,
    /// The provider is not connected or the model is not listed.
    NotConnected,
}

impl Cause {
    /// The snake-case name the API and stores use.
    pub fn as_str(self) -> &'static str {
        match self {
            Cause::RateLimited => "rate_limited",
            Cause::Unavailable => "unavailable",
            Cause::KeyRejected => "key_rejected",
            Cause::NoCredit => "no_credit",
            Cause::Missing => "missing",
            Cause::TooLong => "too_long",
            Cause::Refused => "refused",
            Cause::RequestError => "request_error",
            Cause::OutOfTime => "out_of_time",
            Cause::NoImages => "no_images",
            Cause::NoReferences => "no_references",
            Cause::BadSize => "bad_size",
            Cause::Paused => "paused",
            Cause::NotConnected => "not_connected",
        }
    }
}

/// A failed model call, as the fallback and pause rules read it.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub cause: Cause,
    /// Whether the next model in the list may be tried.
    pub move_on: bool,
    /// Whether the model should be paused for all collection models.
    pub pause: bool,
    pub message: String,
}

impl Failure {
    fn new(cause: Cause, move_on: bool, pause: bool, message: String) -> Self {        Self {
            cause,
            move_on,
            pause,
            message,
        }
    }

    /// A failure that ends the turn without trying another model.
    pub fn permanent(cause: Cause, message: String) -> Self {
        Self::new(cause, false, false, message)
    }

    /// A failure that may be passed on to another model, without pausing this one.
    pub fn skipped(cause: Cause, message: String) -> Self {
        Self::new(cause, true, false, message)
    }

    /// A failure from the provider, following the one table of statuses, text markers and causes.
    pub fn from_error(err: &LlmError) -> Self {
        let message = err.to_string();
        match err {
            LlmError::Http { status, body, .. } => {
                let text = body.to_lowercase();
                match *status {
                    402 => Self::new(Cause::NoCredit, true, true, message),
                    403 if names_moderation(&text) => Self::permanent(Cause::Refused, message),
                    401 | 403 => Self::new(Cause::KeyRejected, true, true, message),
                    404 => Self::new(Cause::Missing, true, true, message),
                    408 => Self::new(Cause::Unavailable, true, true, message),
                    429 if names_credit(&text) => Self::new(Cause::NoCredit, true, true, message),
                    429 => Self::new(Cause::RateLimited, true, true, message),
                    500..=599 => Self::new(Cause::Unavailable, true, true, message),
                    400 | 413 => match named_cause(&text) {
                        Some(cause) => Self::new(cause, true, cause != Cause::TooLong, message),
                        None => Self::permanent(Cause::RequestError, message),
                    },
                    _ => Self::permanent(Cause::RequestError, message),
                }
            }
            LlmError::Transport(_) | LlmError::Timeout => {
                Self::new(Cause::Unavailable, true, true, message)
            }
            LlmError::Config(_) => Self::new(Cause::KeyRejected, true, true, message),
            LlmError::Decode(body) => {
                let text = body.to_lowercase();
                if names_credit(&text) {
                    Self::new(Cause::NoCredit, true, true, message)
                } else if names_moderation(&text) {
                    Self::permanent(Cause::Refused, message)
                } else if super::model::is_empty_response(&text) {
                    Self::new(Cause::Unavailable, true, false, message)
                } else if super::model::classify_text(&text) == super::model::Failure::Unavailable {
                    Self::new(Cause::Unavailable, true, true, message)
                } else if super::model::classify_text(&text) == super::model::Failure::RateLimited {
                    Self::new(Cause::RateLimited, true, true, message)
                } else if let Some(cause) = named_cause(&text) {
                    Self::new(cause, true, cause != Cause::TooLong, message)
                } else {
                    Self::permanent(Cause::RequestError, message)
                }
            }
            LlmError::Unsupported => Self::permanent(Cause::RequestError, message),
        }
    }
}

/// Text a provider's body uses to say the account has no credit.
const CREDIT_MARKERS: &[&str] = &[
    "insufficient_quota",
    "insufficient quota",
    "exceeded your current quota",
    "no credit",
    "insufficient credit",
    "credit balance",
    "credit",
    "billing",
    "quota",
    "balance",
];

/// Text a provider's body uses to say it does not have the model.
const UNKNOWN_MODEL_MARKERS: &[&str] = &[
    "model not found",
    "model_not_found",
    "unknown model",
    "no such model",
    "does not exist",
    "is not found",
    "invalid model",
    "model not available",
];

/// Text a provider's body uses to say the input does not fit the model's context.
const CONTEXT_LENGTH_MARKERS: &[&str] = &[
    "context length",
    "context_length",
    "maximum context",
    "max context",
    "prompt is too long",
    "input is too long",
    "too many tokens",
    "token limit",
    "context window",
    "exceeds the maximum number of tokens",
    "exceeds the context",
];

/// Text a provider's body uses to say the request was refused for its content.
const MODERATION_MARKERS: &[&str] = &[
    "moderation",
    "content policy",
    "content_policy",
    "content filter",
    "content_filter",
    "safety",
    "flagged",
    "blocked",
];

pub(crate) fn names_credit(text: &str) -> bool {
    CREDIT_MARKERS.iter().any(|m| text.contains(m))
}

pub(crate) fn names_moderation(text: &str) -> bool {
    MODERATION_MARKERS.iter().any(|m| text.contains(m))
}

/// The cause a 400/413 body names beyond a plain bad request, if any.
fn named_cause(text: &str) -> Option<Cause> {
    if names_credit(text) {
        Some(Cause::NoCredit)
    } else if UNKNOWN_MODEL_MARKERS.iter().any(|m| text.contains(m)) {
        Some(Cause::Missing)
    } else if CONTEXT_LENGTH_MARKERS.iter().any(|m| text.contains(m)) {
        Some(Cause::TooLong)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http(status: u16, body: &str) -> LlmError {
        LlmError::Http {
            status,
            retry_after: None,
            body: body.into(),
        }
    }

    fn assert_failure(err: &LlmError, cause: Cause, move_on: bool, pause: bool) {
        let f = Failure::from_error(err);
        assert_eq!(f.cause, cause, "cause for {err}");
        assert_eq!(f.move_on, move_on, "move_on for {err}");
        assert_eq!(f.pause, pause, "pause for {err}");
        assert!(!f.message.is_empty());
    }

    #[test]
    fn openai_credit_bodies_are_no_credit() {
        assert_failure(
            &http(
                429,
                r#"{"error":{"message":"You exceeded your current quota, please check your plan and billing details","type":"insufficient_quota"}}"#,
            ),
            Cause::NoCredit,
            true,
            true,
        );
        assert_failure(
            &http(402, r#"{"error":{"message":"Insufficient credits"}}"#),
            Cause::NoCredit,
            true,
            true,
        );
    }

    #[test]
    fn anthropic_credit_body_is_no_credit() {
        assert_failure(
            &http(
                400,
                r#"{"type":"error","error":{"type":"invalid_request_error","message":"Your credit balance is too low to access the Anthropic API. Please go to Plans & Billing to upgrade or purchase credits."}}"#,
            ),
            Cause::NoCredit,
            true,
            true,
        );
    }

    #[test]
    fn google_quota_body_is_no_credit() {
        assert_failure(
            &http(
                429,
                r#"{"error":{"code":429,"message":"You exceeded your current quota, please check your plan and billing details.","status":"RESOURCE_EXHAUSTED"}}"#,
            ),
            Cause::NoCredit,
            true,
            true,
        );
    }

    #[test]
    fn deepseek_balance_body_is_no_credit() {
        assert_failure(
            &http(402, r#"{"error":{"message":"Insufficient Balance","type":"authentication_error"}}"#),
            Cause::NoCredit,
            true,
            true,
        );
    }

    #[test]
    fn unknown_model_bodies_are_missing() {
        assert_failure(
            &http(
                404,
                r#"{"error":{"message":"The model `gpt-9` does not exist or you do not have access to it.","code":"model_not_found"}}"#,
            ),
            Cause::Missing,
            true,
            true,
        );
        assert_failure(
            &http(
                404,
                r#"{"type":"error","error":{"type":"not_found_error","message":"model: claude-9"}}"#,
            ),
            Cause::Missing,
            true,
            true,
        );
        assert_failure(
            &http(
                400,
                r#"{"error":{"message":"The model `claude-9` does not exist","type":"invalid_request_error"}}"#,
            ),
            Cause::Missing,
            true,
            true,
        );
    }

    #[test]
    fn context_length_bodies_are_too_long_without_a_pause() {
        assert_failure(
            &http(
                400,
                r#"{"error":{"message":"This model's maximum context length is 128000 tokens. However, you requested 140000 tokens","code":"context_length_exceeded"}}"#,
            ),
            Cause::TooLong,
            true,
            false,
        );
        assert_failure(
            &http(
                400,
                r#"{"type":"error","error":{"type":"invalid_request_error","message":"prompt is too long: 210000 tokens > 200000 maximum"}}"#,
            ),
            Cause::TooLong,
            true,
            false,
        );
        assert_failure(
            &http(
                413,
                r#"{"error":{"code":413,"message":"The input token count (1200000) exceeds the maximum number of tokens allowed (1000000)","status":"FAILED_PRECONDITION"}}"#,
            ),
            Cause::TooLong,
            true,
            false,
        );
    }

    #[test]
    fn moderation_bodies_are_refused_and_move_on_is_false() {
        assert_failure(
            &http(
                403,
                r#"{"error":{"message":"Your request was flagged by our moderation system","code":"content_policy_violation"}}"#,
            ),
            Cause::Refused,
            false,
            false,
        );
        assert_failure(
            &http(
                403,
                r#"{"type":"error","error":{"type":"permission_error","message":"Your request was blocked due to content policy"}}"#,
            ),
            Cause::Refused,
            false,
            false,
        );
    }

    #[test]
    fn other_statuses_follow_the_table() {
        assert_failure(&http(429, r#"{"error":{"message":"slow down"}}"#), Cause::RateLimited, true, true);
        assert_failure(&http(503, "Service Unavailable"), Cause::Unavailable, true, true);
        assert_failure(&http(501, "Not Implemented"), Cause::Unavailable, true, true);
        assert_failure(&http(408, "Request Timeout"), Cause::Unavailable, true, true);
        assert_failure(&http(401, "Incorrect API key"), Cause::KeyRejected, true, true);
        assert_failure(&http(403, "Access denied"), Cause::KeyRejected, true, true);
        assert_failure(&http(400, r#"{"error":{"message":"bad parameter"}}"#), Cause::RequestError, false, false);
        assert_failure(&http(422, r#"{"error":{"message":"unprocessable"}}"#), Cause::RequestError, false, false);
        assert_failure(&LlmError::Transport("connection refused".into()), Cause::Unavailable, true, true);
        assert_failure(&LlmError::Timeout, Cause::Unavailable, true, true);
        assert_failure(&LlmError::Config("AWS SSO session has ended".into()), Cause::KeyRejected, true, true);
        assert_failure(&LlmError::Decode("not json".into()), Cause::RequestError, false, false);
        assert_failure(
            &LlmError::Decode(r#"{"type":"error","error":{"type":"overloaded_error"}}"#.into()),
            Cause::Unavailable,
            true,
            true,
        );
    }
}
