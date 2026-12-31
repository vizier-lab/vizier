//! A plugin that agents can have, as an addon like the built-in ones.

use std::{sync::Arc, time::Duration};

use serde_json::{Map, Value, json};

use super::{
    asks,
    host::{Runner, Running, secrets_in},
    link::{LinkError, PROTOCOL, PluginTool, script},
    manifest::{Manifest, ScriptTool, SetFor, Setting, SettingType},
};
use crate::{
    agents::{
        asker::Asker,
        tools::{ToolCategory, ToolContext, VizierToolDyn, VizierToolSet},
    },
    custom_tools::schema,
    error::VizierError,
    integrations::{
        IntegrationHealth,
        kind::{AgentToolContext, Contribution, FieldType, IntegrationKind, KindField, KindListing},
    },
    llm::types::ToolDefinition,
    schema::{Integration, IntegrationFamily, VizierSession, plugin::Plugin},
};

/// Where nothing else sets a limit, as in a detached script.
const CALL_TIME: Duration = Duration::from_secs(600);
/// The icon of a plugin that brings none.
pub const ICON: &str = "plugin";

pub struct PluginKind {
    plugin: Arc<Plugin>,
    /// `None` where it doesn't run: it is off, or this node runs no plugins.
    running: Option<Arc<Running>>,
}

impl PluginKind {
    pub fn new(plugin: Arc<Plugin>, running: Option<Arc<Running>>) -> Self {
        Self { plugin, running }
    }

    fn manifest(&self) -> &Manifest {
        &self.plugin.current.manifest
    }

    fn own_settings(&self) -> impl Iterator<Item = &Setting> + Clone {
        self.manifest().settings.iter().filter(|setting| setting.set_for == SetFor::Agent)
    }
}

/// A setting as a field of a form.
pub fn field(setting: &Setting) -> KindField {
    let field_type = match setting.field_type {
        SettingType::Secret => FieldType::Secret,
        SettingType::String => FieldType::String,
        SettingType::Bool => FieldType::Bool,
        SettingType::StringList => FieldType::StringList,
        SettingType::SecretMap => FieldType::SecretMap,
        SettingType::Select => FieldType::Select,
        SettingType::Number => FieldType::Number,
        SettingType::Code => FieldType::Code,
        SettingType::Model => FieldType::Model,
    };
    let mut field = KindField::new(setting.key.clone(), setting.label.clone(), field_type).options(setting.options.clone());
    field.required = setting.required;
    field.default = setting.default.clone();
    field.advanced = setting.advanced;
    field.sent_to = setting.sent_to;
    field
}

/// What is wrong with values for `settings`, if anything.
pub fn check_values<'a>(settings: impl Iterator<Item = &'a Setting> + Clone, values: &Value) -> Result<(), String> {
    for (key, value) in values.as_object().into_iter().flatten() {
        match settings.clone().find(|setting| setting.key == *key) {
            None => return Err(format!("it has no setting `{key}`")),
            Some(setting) if !setting.accepts(value) => return Err(format!("{} isn't a value it can have", setting.label)),
            Some(_) => {}
        }
    }
    Ok(())
}

impl IntegrationKind for PluginKind {
    fn id(&self) -> &str {
        &self.plugin.id
    }

    fn family(&self) -> IntegrationFamily {
        IntegrationFamily::Addon
    }

    fn listing(&self) -> KindListing {
        KindListing {
            name: self.manifest().name.clone().into(),
            description: self.manifest().summary.clone().into(),
            icon: ICON.into(),
            fields: self.own_settings().map(field).collect(),
        }
    }

    fn validate(&self, _name: &str, settings: &Value) -> Result<(), String> {
        check_values(self.own_settings(), settings)
    }

    fn version(&self) -> u64 {
        self.running.as_ref().map_or(0, |running| running.version())
    }

    fn trouble(&self) -> Option<String> {
        use crate::schema::plugin::PluginHealth::*;
        let name = &self.manifest().name;
        match self.running.as_ref()?.health() {
            Off | Ready | Preparing | Starting => None,
            Restarting { detail, .. } | Failed { detail } => Some(format!("{name}: {detail}")),
            Unmet { programs } => Some(format!("{name} needs {} on the server", programs.join(", "))),
            Waiting { plugin } => Some(format!("{name} waits for the plugin {plugin}")),
        }
    }

    fn contribute(&self, integration: &Integration, ctx: &AgentToolContext) -> Contribution {
        // One that is turned off has no say, unless it is required; see `asks::gate`.
        let hooks = match self.plugin.enabled {
            true => asks::hooks_of(&ctx.deps.plugins, &self.plugin, &ctx.agent_id, &integration.settings),
            false => vec![],
        };
        let nothing = Contribution { addon: Some(self.plugin.id.clone().into()), hooks, ..Contribution::default() };
        let (Some(running), Some(offered)) = (&self.running, &self.manifest().tools) else { return nothing };
        let settings = running.settings_for(&integration.settings);
        secrets_in(self.manifest(), &settings).iter().for_each(|secret| running.output.hide(secret));
        let runner = running.runner(&ctx.agent_id, &settings);
        let settings = Arc::new(settings);
        let mut native = VizierToolSet::new();
        for tool in offered.scripts.iter().filter(|tool| running.dir().is_some() && !offered.hidden.contains(&tool.name)) {
            native = native.tool(EmbeddedTool {
                name: format!("{}_{}", self.plugin.id, tool.name),
                tool: tool.clone(),
                running: running.clone(),
                settings: settings.clone(),
            });
        }
        let programs = runner.iter().flat_map(|runner| runner.tools().iter().cloned().map(|tool| (runner, tool)).collect::<Vec<_>>());
        for (runner, tool) in programs {
            let taken = offered.only.as_ref().is_none_or(|only| only.contains(&tool.name));
            if !taken || offered.hidden.contains(&tool.name) {
                continue;
            }
            native = native.tool(RemoteTool {
                name: format!("{}_{}", self.plugin.id, tool.name),
                plugin: self.plugin.clone(),
                tool,
                runner: runner.clone(),
                settings: settings.clone(),
                health: ctx.health.clone(),
                integration: integration.id.clone(),
            });
        }
        Contribution { native, ..nothing }
    }
}

/// A tool that is a script in the package, as one agent has it.
struct EmbeddedTool {
    name: String,
    tool: ScriptTool,
    running: Arc<Running>,
    settings: Arc<Map<String, Value>>,
}

/// The arguments of a call as the object they have to be.
fn arguments(name: &str, args: &str) -> Result<Map<String, Value>, VizierError> {
    match serde_json::from_str(args) {
        Ok(Value::Object(input)) => Ok(input),
        Ok(Value::Null) => Ok(Map::new()),
        _ => Err(VizierError(format!("{name} takes an object"))),
    }
}

fn time_left(ctx: &ToolContext) -> Duration {
    ctx.deadline.map_or(CALL_TIME, |end| end.saturating_duration_since(tokio::time::Instant::now()))
}

#[async_trait::async_trait]
impl VizierToolDyn for EmbeddedTool {
    fn tool_name(&self) -> String {
        self.name.clone()
    }

    fn category(&self) -> Option<ToolCategory> {
        None
    }

    fn ends_turn(&self) -> bool {
        false
    }

    fn model_backed(&self) -> bool {
        false
    }

    fn available(&self, _ctx: &ToolContext) -> bool {
        true
    }

    fn tool_def(&self) -> ToolDefinition {
        ToolDefinition { name: self.name.clone(), description: self.description(), parameters: self.input_schema() }
    }

    fn description(&self) -> String {
        self.tool.description.clone()
    }

    fn input_schema(&self) -> Value {
        self.tool.input.clone()
    }

    fn output_schema(&self) -> Value {
        json!({})
    }

    fn guide(&self) -> Option<&'static str> {
        None
    }

    async fn tool_call(&self, args: String, ctx: &ToolContext) -> Result<String, VizierError> {
        let input = arguments(&self.name, &args)?;
        let input = match schema::validate(&self.tool.input, &Value::Object(input)) {
            Ok(input) => input.as_object().cloned().unwrap_or_default(),
            Err(wrong) => return Err(VizierError(format!("{} can't be called like that: {}", self.name, wrong.join("; ")))),
        };
        let name = &self.running.manifest().name;
        let gone = || VizierError(format!("the plugin {name} isn't ready"));
        let dir = self.running.dir().ok_or_else(gone)?;
        let (settings, output) = ((*self.settings).clone(), &self.running.output);
        let bridge = Arc::new(crate::sandbox::NoToolsBridge);
        match script::run(&dir, &self.tool.script, input, settings, time_left(ctx), bridge, output).await {
            Ok(value) => Ok(value.to_string()),
            Err(LinkError::Answered { message, .. }) => Err(VizierError(message)),
            Err(e) => Err(VizierError(format!("the plugin {name} can't answer: {e}"))),
        }
    }
}

/// One tool of a plugin as one agent has it.
struct RemoteTool {
    name: String,
    plugin: Arc<Plugin>,
    tool: PluginTool,
    runner: Arc<Runner>,
    settings: Arc<Map<String, Value>>,
    health: IntegrationHealth,
    integration: String,
}

/// Who a request to a plugin is for.
pub(super) fn meta(session: &VizierSession, asker: &Asker, settings: &Map<String, Value>) -> Value {
    let mut meta = json!({
        "version": PROTOCOL,
        "agent": { "id": session.0 },
        "conversation": session.to_slug(),
        "settings": settings,
    });
    if let Ok(person) = asker.person() {
        meta["person"] = json!({ "id": person, "verified": true });
    }
    meta
}

#[async_trait::async_trait]
impl VizierToolDyn for RemoteTool {
    fn tool_name(&self) -> String {
        self.name.clone()
    }

    fn category(&self) -> Option<ToolCategory> {
        None
    }

    fn ends_turn(&self) -> bool {
        false
    }

    fn model_backed(&self) -> bool {
        false
    }

    fn available(&self, _ctx: &ToolContext) -> bool {
        true
    }

    fn tool_def(&self) -> ToolDefinition {
        ToolDefinition { name: self.name.clone(), description: self.description(), parameters: self.input_schema() }
    }

    fn description(&self) -> String {
        self.tool.description.clone()
    }

    fn input_schema(&self) -> Value {
        self.tool.input.clone()
    }

    fn output_schema(&self) -> Value {
        self.tool.output.clone().unwrap_or_else(|| json!({}))
    }

    fn guide(&self) -> Option<&'static str> {
        None
    }

    async fn tool_call(&self, args: String, ctx: &ToolContext) -> Result<String, VizierError> {
        let input = arguments(&self.name, &args)?;
        let answer = self.runner.call_tool(&self.tool.name, input, meta(&ctx.session, &ctx.asker, &self.settings), time_left(ctx)).await;
        let name = &self.plugin.current.manifest.name;
        match answer {
            Ok(answer) => {
                self.health.clear(&self.integration);
                ctx.loaded_images.lock().await.extend(answer.images);
                Ok(answer.value.to_string())
            }
            Err(LinkError::Answered { message, .. }) => Err(VizierError(message)),
            Err(e) => Err(VizierError(format!("the plugin {name} can't answer: {e}"))),
        }
    }
}
