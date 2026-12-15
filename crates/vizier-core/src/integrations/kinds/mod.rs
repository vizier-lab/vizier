//! One `IntegrationKind` per kind, registered in `IntegrationKinds::builtin()`.

pub mod brave_search;
#[cfg(feature = "channel-discord")]
pub mod discord;
pub mod http;
pub mod mcp;
#[cfg(feature = "addon-documents")]
pub mod office;
#[cfg(feature = "addon-google-workspace")]
pub mod google_workspace;
#[cfg(feature = "addon-metavizier")]
pub mod metavizier;
#[cfg(feature = "addon-searxng")]
pub mod searxng;
pub mod shell;
#[cfg(feature = "channel-telegram")]
pub mod telegram;
#[cfg(feature = "channel-whatsapp")]
pub mod whatsapp;

use serde_json::Value;

use crate::integrations::kind::{FieldType, KindField, string_setting};

/// The settings fields of a bot connection: its token.
pub(crate) fn token_fields() -> Vec<KindField> {
    vec![KindField::new("token", "Bot token", FieldType::Secret).required()]
}

pub(crate) fn validate_token(settings: &Value) -> Result<(), String> {
    match string_setting(settings, "token") {
        Some(_) => Ok(()),
        None => Err("a bot token is required".into()),
    }
}
