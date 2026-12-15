//! The addon's agent tools: assembled per enabled service.

use crate::{
    agents::tools::{
        VizierToolSet,
        google_workspace::gmail::{
            GmailCreateDraft, GmailReadMessage, GmailReadThread, GmailReplyDraft, GmailSearch,
        },
    },
    integrations::kind::AgentToolContext,
    schema::Integration,
};

pub mod gmail;

fn bool_on(integration: &Integration, key: &str, default: bool) -> bool {
    integration
        .settings
        .get(key)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(default)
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
    set
}
