//! The addon's agent tools: assembled per enabled service.

use crate::{
    addons::google_workspace::client::GoogleError,
    agents::tools::{
        VizierToolSet,
        google_workspace::{
            calendar::{CalendarFreeBusy, CalendarListEvents},
            drive::{DriveRead, DriveSearch},
            gmail::{
                GmailCreateDraft, GmailReadMessage, GmailReadThread, GmailReplyDraft, GmailSearch,
            },
        },
    },
    integrations::kind::AgentToolContext,
    schema::Integration,
};

pub mod calendar;
pub mod drive;
pub mod gmail;

fn bool_on(integration: &Integration, key: &str, default: bool) -> bool {
    integration
        .settings
        .get(key)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(default)
}

/// The contract's error code, fixed sentence and optional retry hint for one Google failure.
pub(crate) fn error_code(err: &GoogleError) -> (&'static str, &'static str, Option<u64>) {
    match err {
        GoogleError::NotFound => (
            "not_found",
            "The requested item was not found.",
            None,
        ),
        GoogleError::NoPermission => (
            "no_permission",
            "The connected account does not have permission for this.",
            None,
        ),
        GoogleError::RateLimited { retry_after_secs } => (
            "rate_limited",
            "Google rate-limited the request; wait and try again.",
            Some(*retry_after_secs),
        ),
        GoogleError::NeedsAttention => (
            "needs_attention",
            "The Google connection needs attention; connect it again.",
            None,
        ),
        GoogleError::Transient => (
            "transient",
            "Google could not be reached; try again later.",
            None,
        ),
        GoogleError::Unsupported => (
            "unsupported_type",
            "This item type is not supported.",
            None,
        ),
        GoogleError::TooLarge => (
            "too_large",
            "The item is too large to return in one call.",
            None,
        ),
    }
}

/// A safe session-file name for a downloaded attachment or Drive file.
pub(crate) fn sanitize_filename(name: &str) -> String {
    let flattened: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = flattened.trim().trim_start_matches('.');
    let candidate = if trimmed.is_empty() { "attachment" } else { trimmed };
    candidate.chars().take(120).collect()
}

/// The tools a connected Google Workspace addon contributes. Service switches already have
/// consent and attention applied by the kind.
pub fn for_service(integration: &Integration, ctx: &AgentToolContext) -> VizierToolSet {
    let mut set = VizierToolSet::new();
    if bool_on(integration, "gmail", true) {
        set = set
            .tool(GmailSearch {
                deps: ctx.deps.clone(),
                integration: integration.clone(),
            })
            .tool(GmailReadMessage {
                deps: ctx.deps.clone(),
                integration: integration.clone(),
            })
            .tool(GmailReadThread {
                deps: ctx.deps.clone(),
                integration: integration.clone(),
            })
            .tool(GmailCreateDraft {
                deps: ctx.deps.clone(),
                integration: integration.clone(),
            })
            .tool(GmailReplyDraft {
                deps: ctx.deps.clone(),
                integration: integration.clone(),
            });
    }
    if bool_on(integration, "calendar", false) {
        set = set
            .tool(CalendarListEvents {
                deps: ctx.deps.clone(),
                integration: integration.clone(),
            })
            .tool(CalendarFreeBusy {
                deps: ctx.deps.clone(),
                integration: integration.clone(),
            });
    }
    if bool_on(integration, "drive", false) {
        set = set
            .tool(DriveSearch {
                deps: ctx.deps.clone(),
                integration: integration.clone(),
            })
            .tool(DriveRead {
                deps: ctx.deps.clone(),
                integration: integration.clone(),
            });
    }
    set
}
