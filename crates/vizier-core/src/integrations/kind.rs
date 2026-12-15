//! The one trait every integration kind implements. Tool build, reader start,
//! redaction and the Addons catalogue all go through it; none of them branch on a kind id.

use std::sync::Arc;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    agents::{mcp::McpServer, tools::VizierToolSet},
    channels::readers::Reader,
    dependencies::VizierDependencies,
    file_manager::FileManager,
    integrations::{IntegrationHealth, mask_secret},
    schema::{AgentId, ChannelPlatform, Integration, IntegrationFamily},
    storage::VizierStorage,
};

/// A conversation's readable names on its platform, ready to show: the server it is in
/// (`Vizier HQ`; none for a DM or a Telegram chat) and the conversation itself (`#general`,
/// `Direct message`, a Telegram chat's title).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConversationNames {
    pub space: Option<String>,
    pub conversation: Option<String>,
}

/// The live lookup [`IntegrationKind::conversation_names`] returns.
pub type NamesFuture =
    std::pin::Pin<Box<dyn std::future::Future<Output = Option<ConversationNames>> + Send>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    /// Redacted in every response and kept when a request leaves it out or sends it back
    /// redacted.
    Secret,
    String,
    Bool,
    StringList,
    /// A map whose every value is a secret (MCP `env`).
    SecretMap,
    /// One of `options`.
    Select,
    /// A whole number.
    Number,
    /// A script, edited as code.
    Code,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct KindField {
    pub key: &'static str,
    pub label: &'static str,
    #[serde(rename = "type")]
    pub field_type: FieldType,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<Object>))]
    pub default: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<&'static str>,
    /// The server fills it in, so a form never asks for it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub generated: bool,
    /// Rarely needed, so a form may keep it folded away.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub advanced: bool,
}

impl KindField {
    pub fn new(key: &'static str, label: &'static str, field_type: FieldType) -> Self {
        Self { key, label, field_type, required: false, default: None, options: vec![], generated: false, advanced: false }
    }

    pub fn generated(mut self) -> Self {
        self.generated = true;
        self
    }

    pub fn advanced(mut self) -> Self {
        self.advanced = true;
        self
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    pub fn default(mut self, value: Value) -> Self {
        self.default = Some(value);
        self
    }

    pub fn options(mut self, options: Vec<&'static str>) -> Self {
        self.options = options;
        self
    }
}

/// What the catalogue shows for a kind; for an addon, its tile. The description also
/// describes an addon's tool category in the system prompt.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct KindListing {
    pub name: &'static str,
    pub description: &'static str,
    /// An embedded icon, served from `/integrations/kinds/{id}/icon`.
    pub icon: &'static str,
    pub fields: Vec<KindField>,
    /// Whether the kind declares an OAuth flow a client can start.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub oauth: bool,
}

/// What an integration kind declares so the engine can run OAuth from the declaration alone.
#[derive(Debug, Clone, Copy)]
pub struct OAuthSpec {
    pub authorize_url: &'static str,
    pub token_url: &'static str,
    /// Which listing fields hold what.
    pub client_id_field: &'static str,
    pub client_secret_field: &'static str,
    pub refresh_token_field: &'static str,
    pub account_field: &'static str,
    pub granted_scopes_field: &'static str,
    /// Fixed parameters on the authorize request, e.g. `access_type=offline`.
    pub authorize_params: &'static [(&'static str, &'static str)],
}

/// What one integration adds to one agent's tools.
#[derive(Clone, Default)]
pub struct Contribution {
    pub native: VizierToolSet,
    /// One MCP server, keyed by the integration's name.
    pub mcp: Option<(String, Arc<McpServer>)>,
    /// Set for an addon: its tools are listed under this category instead of their own.
    pub addon: Option<&'static str>,
}

/// What a kind needs to build tools for one agent.
#[derive(Clone)]
pub struct AgentToolContext {
    pub agent_id: AgentId,
    pub storage: Arc<VizierStorage>,
    pub health: IntegrationHealth,
    /// Where an addon that makes files (the Office addon) stores and loads them.
    pub file_manager: FileManager,
    /// For an addon whose tools act through the engine's own services.
    pub deps: VizierDependencies,
}

pub trait IntegrationKind: Send + Sync {
    /// The `integration.kind` value: `discord`, `telegram`, `brave_search`, `mcp`.
    fn id(&self) -> &'static str;

    /// The trigger kinds this addon contributes, each named
    /// `<addon id>_<name>`. Usable only on agents that have the addon. Default: none.
    fn trigger_kinds(&self) -> Vec<Arc<dyn crate::triggers::TriggerKind>> {
        vec![]
    }

    fn family(&self) -> IntegrationFamily;

    fn listing(&self) -> KindListing;

    /// The chat platform a channel kind connects to; `None` for everything else.
    fn platform(&self) -> Option<ChannelPlatform> {
        None
    }

    /// The OAuth configuration, when the engine can connect an account for this kind.
    fn oauth(&self) -> Option<OAuthSpec> {
        None
    }

    /// The scopes this kind's settings need right now.
    fn scopes(&self, _settings: &Value) -> Vec<&'static str> {
        vec![]
    }

    /// Whether the settings hold a usable grant.
    fn connected(&self, _settings: &Value) -> bool {
        false
    }

    /// Where the connected account's address is read from, if the provider has a profile call.
    fn account_url(&self) -> Option<&'static str> {
        None
    }

    /// Write the grant into settings and return the settings.
    fn merge_oauth_grant(
        &self,
        _settings: &Value,
        _grant: &crate::integrations::oauth::OAuthGrant,
    ) -> Result<Value, crate::integrations::oauth::OAuthError> {
        Err(crate::integrations::oauth::OAuthError::Unusable)
    }

    /// The role permission a person needs to add this kind, turn it on or change it. Checked on
    /// top of managing the agent's integrations.
    fn required_permission(&self) -> Option<&'static str> {
        None
    }

    /// Whether an agent may add, turn on or change this kind, on itself or for someone who asked.
    /// `false` keeps it in people's hands.
    fn agents_may_install(&self) -> bool {
        true
    }

    /// What a person should know before adding this kind.
    fn warning(&self) -> Option<&'static str> {
        None
    }

    /// A message for the person when `name`/`settings` can't be saved.
    fn validate(&self, name: &str, settings: &Value) -> Result<(), String>;

    /// Required settings that are missing or empty. An integration with any is `incomplete`
    /// and contributes nothing.
    fn missing(&self, settings: &Value) -> Vec<String> {
        self.listing()
            .fields
            .iter()
            .filter(|field| field.required && is_empty(settings.get(field.key)))
            .map(|field| field.key.to_string())
            .collect()
    }

    /// The settings with every secret masked, for API responses.
    fn redact(&self, settings: &Value) -> Value {
        let mut out = settings.clone();
        let Some(map) = out.as_object_mut() else {
            return out;
        };
        for field in self.listing().fields {
            match field.field_type {
                FieldType::Secret => {
                    if let Some(Value::String(s)) = map.get(field.key) {
                        let masked = mask_secret(s);
                        map.insert(field.key.into(), Value::String(masked));
                    }
                }
                FieldType::SecretMap => {
                    if let Some(Value::Object(secrets)) = map.get_mut(field.key) {
                        for value in secrets.values_mut() {
                            if let Value::String(s) = value {
                                *value = Value::String(mask_secret(s));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// `new` with the secrets a request left out, or sent back redacted, taken from `old`.
    /// A secret sent as `null` is cleared.
    fn merge_secrets(&self, old: &Value, new: Value) -> Value {
        let Value::Object(mut map) = new else {
            return new;
        };
        let empty = Map::new();
        let old = old.as_object().unwrap_or(&empty);
        for field in self.listing().fields {
            match field.field_type {
                FieldType::Secret => match map.get(field.key) {
                    None => {
                        if let Some(value) = old.get(field.key) {
                            map.insert(field.key.into(), value.clone());
                        }
                    }
                    Some(Value::Null) => {
                        map.remove(field.key);
                    }
                    Some(Value::String(s)) if is_masked(s) => match old.get(field.key) {
                        Some(value) => {
                            map.insert(field.key.into(), value.clone());
                        }
                        None => {
                            map.remove(field.key);
                        }
                    },
                    Some(_) => {}
                },
                FieldType::SecretMap => match map.get_mut(field.key) {
                    None => {
                        if let Some(value) = old.get(field.key) {
                            map.insert(field.key.into(), value.clone());
                        }
                    }
                    Some(Value::Object(secrets)) => {
                        let previous = old.get(field.key).and_then(|v| v.as_object());
                        secrets.retain(|key, value| match value {
                            Value::String(s) if is_masked(s) => {
                                match previous.and_then(|p| p.get(key)) {
                                    Some(kept) => {
                                        *value = kept.clone();
                                        true
                                    }
                                    None => false,
                                }
                            }
                            Value::Null => false,
                            _ => true,
                        });
                    }
                    Some(_) => {}
                },
                _ => {}
            }
        }
        Value::Object(map)
    }

    /// The tools this integration adds to one agent. Called only for an enabled integration
    /// with nothing `missing`.
    fn contribute(&self, integration: &Integration, ctx: &AgentToolContext) -> Contribution;

    /// The reader for a channel connection attached to `agent_id`, and the platform its
    /// health is reported as.
    fn reader(
        &self,
        _integration: &Integration,
        _agent_id: &str,
        _deps: &VizierDependencies,
    ) -> Option<(ChannelPlatform, Reader)> {
        None
    }

    /// The names of one of this connection's conversations (a Discord channel id, a Telegram
    /// chat id), looked up live on the platform for the usage page. `None` for
    /// kinds without conversations; the future yields `None` when the lookup fails.
    fn conversation_names(&self, _integration: &Integration, _chat_id: &str) -> Option<NamesFuture> {
        None
    }
}

fn is_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        Some(_) => false,
    }
}

/// A value `redact` produced, which a client sends back to mean "unchanged".
pub fn is_masked(s: &str) -> bool {
    s.starts_with(crate::integrations::MASK)
}

/// A string setting, if present and not empty.
pub fn string_setting<'a>(settings: &'a Value, key: &str) -> Option<&'a str> {
    settings
        .get(key)
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listing(oauth: bool) -> KindListing {
        KindListing {
            name: "Test",
            description: "Test kind",
            icon: "http",
            fields: vec![],
            oauth,
        }
    }

    #[test]
    fn a_kind_without_oauth_serialises_no_oauth_field() {
        let value = serde_json::to_value(listing(false)).unwrap();
        assert!(value.get("oauth").is_none(), "{value}");
    }

    #[test]
    fn a_kind_with_oauth_serialises_oauth_true() {
        let value = serde_json::to_value(listing(true)).unwrap();
        assert_eq!(value["oauth"], serde_json::json!(true), "{value}");
    }
}
