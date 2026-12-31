//! The one trait every integration kind implements. Tool build, reader start,
//! redaction and the Addons catalogue all go through it; none of them branch on a kind id.

use std::{borrow::Cow, sync::Arc};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    agents::{mcp::McpServer, tools::VizierToolSet},
    channels::readers::Reader,
    dependencies::VizierDependencies,
    file_manager::FileManager,
    integrations::{IntegrationHealth, mask_secret},
    schema::{AgentId, ChannelPlatform, Integration, IntegrationFamily},
    secrets::reference,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
    /// A model to ask: `{provider, model}`, chosen from the ones people have. Nothing is the
    /// agent's own.
    Model,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct KindField {
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub key: Cow<'static, str>,
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub label: Cow<'static, str>,
    #[serde(rename = "type")]
    pub field_type: FieldType,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "utoipa", schema(value_type = Vec<String>))]
    pub options: Vec<Cow<'static, str>>,
    /// The server fills it in, so a form never asks for it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub generated: bool,
    /// Rarely needed, so a form may keep it folded away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub advanced: bool,
    /// Whether this decides where the kind's secrets are sent, such as a server's address. Such a
    /// field is locked together with a secret an administrator shares. Absent when nobody has said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_to: Option<bool>,
}

impl KindField {
    pub fn new(key: impl Into<Cow<'static, str>>, label: impl Into<Cow<'static, str>>, field_type: FieldType) -> Self {
        Self { key: key.into(), label: label.into(), field_type, required: false, default: None, options: vec![], generated: false, advanced: false, sent_to: None }
    }

    pub fn generated(mut self) -> Self {
        self.generated = true;
        self
    }

    pub fn advanced(mut self) -> Self {
        self.advanced = true;
        self
    }

    pub fn sent_to(mut self, decides: bool) -> Self {
        self.sent_to = Some(decides);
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

    pub fn options<T: Into<Cow<'static, str>>>(mut self, options: Vec<T>) -> Self {
        self.options = options.into_iter().map(Into::into).collect();
        self
    }
}

/// What the catalogue shows for a kind; for an addon, its tile. The description also
/// describes an addon's tool category in the system prompt.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct KindListing {
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub name: Cow<'static, str>,
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub description: Cow<'static, str>,
    /// An embedded icon, served from `/integrations/kinds/{id}/icon`.
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub icon: Cow<'static, str>,
    pub fields: Vec<KindField>,
}

/// What one integration adds to one agent's tools.
#[derive(Clone, Default)]
pub struct Contribution {
    pub native: VizierToolSet,
    /// One MCP server, keyed by the integration's name.
    pub mcp: Option<(String, Arc<McpServer>)>,
    /// Set for an addon: its tools are listed under this category instead of their own.
    pub addon: Option<Cow<'static, str>>,
    /// What it wants to see of the agent's work.
    pub hooks: Vec<crate::plugins::hooks::AgentHook>,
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
    fn id(&self) -> &str;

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

    /// The engine Cargo flag this kind needs (`channel-discord`). A build without it refuses to
    /// create or change an integration of this kind. Default: none.
    fn required_flag(&self) -> Option<&'static str> {
        None
    }

    /// What a person should know before adding this kind.
    fn warning(&self) -> Option<&'static str> {
        None
    }

    /// A message for the person when `name`/`settings` can't be saved.
    fn validate(&self, name: &str, settings: &Value) -> Result<(), String>;

    /// Whether a stored secret's value can stand where settings refer to it, or a few words on why
    /// not. For what [`IntegrationKind::validate`] can't tell once the value is filled in.
    fn check_secret_value(&self, _value: &str) -> Result<(), String> {
        Ok(())
    }

    /// Required settings that are missing or empty. An integration with any is `incomplete`
    /// and contributes nothing.
    fn missing(&self, settings: &Value) -> Vec<String> {
        self.listing()
            .fields
            .iter()
            .filter(|field| field.required && is_empty(settings.get(field.key.as_ref())))
            .map(|field| field.key.to_string())
            .collect()
    }

    /// The settings with every secret masked, for API responses. A string that refers to a stored
    /// secret says only which one, so it is shown.
    fn redact(&self, settings: &Value) -> Value {
        let mut out = settings.clone();
        let Some(map) = out.as_object_mut() else {
            return out;
        };
        for field in self.listing().fields {
            match field.field_type {
                FieldType::Secret => {
                    if let Some(Value::String(s)) = map.get(field.key.as_ref()) {
                        let masked = shown_secret(s);
                        map.insert(field.key.to_string(), Value::String(masked));
                    }
                }
                FieldType::SecretMap => {
                    if let Some(Value::Object(secrets)) = map.get_mut(field.key.as_ref()) {
                        for value in secrets.values_mut() {
                            if let Value::String(s) = value {
                                *value = Value::String(shown_secret(s));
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
                FieldType::Secret => match map.get(field.key.as_ref()) {
                    None => {
                        if let Some(value) = old.get(field.key.as_ref()) {
                            map.insert(field.key.to_string(), value.clone());
                        }
                    }
                    Some(Value::Null) => {
                        map.remove(field.key.as_ref());
                    }
                    Some(Value::String(s)) if is_masked(s) => match old.get(field.key.as_ref()) {
                        Some(value) => {
                            map.insert(field.key.to_string(), value.clone());
                        }
                        None => {
                            map.remove(field.key.as_ref());
                        }
                    },
                    Some(_) => {}
                },
                FieldType::SecretMap => match map.get_mut(field.key.as_ref()) {
                    None => {
                        if let Some(value) = old.get(field.key.as_ref()) {
                            map.insert(field.key.to_string(), value.clone());
                        }
                    }
                    Some(Value::Object(secrets)) => {
                        let previous = old.get(field.key.as_ref()).and_then(|v| v.as_object());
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

    /// Grows when what [`Self::contribute`] gives may differ for the same settings.
    fn version(&self) -> u64 {
        0
    }

    /// Why it can't be used on this node now, for a person.
    fn trouble(&self) -> Option<String> {
        None
    }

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

fn shown_secret(text: &str) -> String {
    match reference::find(text).is_empty() {
        true => mask_secret(text),
        false => text.to_string(),
    }
}

/// What a secret field is called in a message: its label, with the entry's name for a map.
fn secret_label(field: &KindField, entry: Option<&str>) -> String {
    match entry {
        Some(entry) => format!("{entry} ({})", field.label),
        None => field.label.to_string(),
    }
}

/// Every text in the secret fields of `settings`, with what to call the place it stands in.
pub fn secret_strings<'a>(kind: &dyn IntegrationKind, settings: &'a Value) -> Vec<(String, &'a str)> {
    let mut out = vec![];
    for field in kind.listing().fields {
        match (field.field_type, settings.get(field.key.as_ref())) {
            (FieldType::Secret, Some(Value::String(text))) => out.push((secret_label(&field, None), text.as_str())),
            (FieldType::SecretMap, Some(Value::Object(map))) => {
                let texts = map.iter().filter_map(|(name, value)| Some((name, value.as_str()?)));
                out.extend(texts.map(|(name, text)| (secret_label(&field, Some(name)), text)));
            }
            _ => {}
        }
    }
    out
}

/// [`secret_strings`], to change them.
pub fn secret_strings_mut<'a>(kind: &dyn IntegrationKind, settings: &'a mut Value) -> Vec<(String, &'a mut String)> {
    let fields = kind.listing().fields;
    let mut out = vec![];
    for (key, value) in settings.as_object_mut().into_iter().flatten() {
        let Some(field) = fields.iter().find(|field| field.key == key.as_str()) else { continue };
        match (field.field_type, value) {
            (FieldType::Secret, Value::String(text)) => out.push((secret_label(field, None), text)),
            (FieldType::SecretMap, Value::Object(map)) => {
                for (name, value) in map {
                    if let Value::String(text) = value {
                        out.push((secret_label(field, Some(name)), text));
                    }
                }
            }
            _ => {}
        }
    }
    out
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
