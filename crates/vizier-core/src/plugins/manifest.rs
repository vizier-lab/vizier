//! `vizier-plugin.yaml`: what a plugin says it is, needs and adds. A mistake is refused with the
//! field it is in, so that an author finds it without guessing.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};

use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The file's name, at the root of a package.
pub const FILE: &str = "vizier-plugin.yaml";
/// The version of the format this build reads.
pub const FORMAT: u32 = 1;
/// A manifest is small; anything larger isn't one.
pub const MAX_BYTES: u64 = 256 << 10;
const MAX_HOOK_TIMEOUT: Duration = Duration::from_secs(60);
/// The argument that asks for one call to be left alone; no plugin tool can have it.
pub const UNCHANGED: &str = "unchanged_by_plugins";

/// What is wrong with a manifest, and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ManifestError {
    /// Where it is, as a path (`hooks[0].timeout`). Empty for the file as a whole.
    pub field: String,
    /// What should be there.
    pub expected: String,
}

impl ManifestError {
    pub(super) fn new(field: impl Into<String>, expected: impl Into<String>) -> Self {
        Self { field: field.into(), expected: expected.into() }
    }
}

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.field.as_str() {
            "" => write!(f, "{FILE}: {}", self.expected),
            field => write!(f, "{FILE}, {field}: {}", self.expected),
        }
    }
}

impl std::error::Error for ManifestError {}

type Checked<T = ()> = Result<T, ManifestError>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub manifest: u32,
    pub id: String,
    pub name: String,
    pub version: Version,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// The versions of Vizier it works with.
    pub vizier: VersionReq,
    /// The systems it runs on (`linux-x64`); empty for all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub systems: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<Run>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<Build>,
    #[serde(default)]
    pub requires: Requires,
    #[serde(default)]
    pub permissions: Permissions,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<Setting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Tools>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<Hook>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<Channel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webui: Option<Webui>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scripts: bool,
    #[serde(default)]
    pub isolation: Isolation,
    #[serde(default)]
    pub settings: SettingsBy,
    #[serde(default, with = "seconds", skip_serializing_if = "Option::is_none")]
    pub start_timeout: Option<Duration>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Isolation {
    /// One program for every agent on a machine.
    #[default]
    Shared,
    /// One program for each agent.
    Agent,
}

/// How a program gets an agent's settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsBy {
    /// With each request.
    #[default]
    Request,
    /// In its environment, so that each distinct set needs a program of its own.
    Env,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Build {
    #[serde(default)]
    pub commands: Vec<Vec<String>>,
    /// Commands for one system, in place of `commands`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub systems: BTreeMap<String, Vec<Vec<String>>>,
    #[serde(default, with = "seconds", skip_serializing_if = "Option::is_none")]
    pub timeout: Option<Duration>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requires {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub programs: Vec<Program>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugins: Vec<NeededPlugin>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    pub name: String,
    /// A command that prints its version. Its first word is the program looked for.
    pub check: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<VersionReq>,
    #[serde(default = "build_and_run", rename = "for")]
    pub used_for: BTreeSet<UsedFor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    /// How to install it, by system (`linux`, `macos`, `windows`). Shown, never run.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub install: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsedFor {
    Build,
    Run,
}

fn build_and_run() -> BTreeSet<UsedFor> {
    [UsedFor::Build, UsedFor::Run].into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NeededPlugin {
    pub id: String,
    pub version: VersionReq,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<NeededSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default)]
    pub optional: bool,
}

/// Where a needed plugin can be had, offered when it isn't installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NeededSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subfolder: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    /// The tools of an agent its hooks may call.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub tools: BTreeSet<String>,
    /// Why it asks a model. Without it, it can't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub notes: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub files: bool,
    /// The hosts it says it talks to. Shown, not enforced.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub network: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub field_type: SettingType,
    #[serde(default, rename = "for")]
    pub set_for: SetFor,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default)]
    pub advanced: bool,
    /// Whether it decides where a secret goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_to: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingType {
    Secret,
    String,
    Bool,
    StringList,
    SecretMap,
    Select,
    Number,
    Code,
    Model,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetFor {
    #[default]
    Agent,
    Install,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tools {
    /// Leave the others out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<BTreeSet<String>>,
    /// For other plugins, not for agents.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden: BTreeSet<String>,
    /// Embedded tools, each a script in the package.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<ScriptTool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptTool {
    pub name: String,
    pub description: String,
    pub script: String,
    /// The JSON schema of its input.
    #[serde(default = "no_input")]
    pub input: Value,
}

fn no_input() -> Value {
    serde_json::json!({ "type": "object", "properties": {} })
}

/// Where in an agent's work a hook is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Point {
    Message,
    BeforeTool,
    AfterTool,
    Reply,
    Handover,
}

impl Point {
    pub const ALL: [Point; 5] = [Point::Message, Point::BeforeTool, Point::AfterTool, Point::Reply, Point::Handover];

    pub fn as_str(self) -> &'static str {
        match self {
            Point::Message => "message",
            Point::BeforeTool => "before_tool",
            Point::AfterTool => "after_tool",
            Point::Reply => "reply",
            Point::Handover => "handover",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|point| point.as_str() == s)
    }

    fn has_a_tool(self) -> bool {
        matches!(self, Point::BeforeTool | Point::AfterTool)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hook {
    pub id: String,
    pub at: Point,
    #[serde(default)]
    pub tools: ToolFilter,
    #[serde(default)]
    pub guard: bool,
    #[serde(default, with = "seconds", skip_serializing_if = "Option::is_none")]
    pub timeout: Option<Duration>,
    #[serde(default)]
    pub on_failure: OnFailure,
    /// It runs when the work has gone on, and can change or deny nothing.
    #[serde(default)]
    pub after: bool,
    /// The results the reply was written from come with it.
    #[serde(default)]
    pub with_sources: bool,
    /// It is asked about what the agent thinks as well, not only what it says.
    #[serde(default)]
    pub thoughts: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tells_agent: Option<String>,
}

impl Hook {
    pub fn timeout(&self) -> Duration {
        self.timeout.unwrap_or(Duration::from_secs(5))
    }
}

/// `all`, or the tools by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ToolFilter {
    #[default]
    All,
    Only(BTreeSet<String>),
}

impl ToolFilter {
    pub fn takes(&self, tool: &str) -> bool {
        match self {
            ToolFilter::All => true,
            ToolFilter::Only(names) => names.contains(tool),
        }
    }
}

impl Serialize for ToolFilter {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            ToolFilter::All => s.serialize_str("all"),
            ToolFilter::Only(names) => names.serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for ToolFilter {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Word(String),
            Names(BTreeSet<String>),
        }
        match Written::deserialize(d) {
            Ok(Written::Word(word)) if word == "all" => Ok(ToolFilter::All),
            Ok(Written::Names(names)) => Ok(ToolFilter::Only(names)),
            _ => Err(serde::de::Error::custom("expected `all` or a list of tool names")),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnFailure {
    #[default]
    GoOn,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Channel {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default)]
    pub settings: Vec<Setting>,
    #[serde(default)]
    pub limits: ChannelLimits,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelLimits {
    /// The longest message it takes, in characters; a longer one is split.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Webui {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<Page>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub widgets: Vec<Widget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlays: Vec<Overlay>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub results: Vec<ResultView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Action>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub abilities: BTreeSet<Ability>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub at: PageAt,
    pub file: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageAt {
    Rail,
    Agent,
    Settings,
    Home,
    Panel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Widget {
    pub id: String,
    pub title: String,
    pub file: String,
    #[serde(default)]
    pub corner: Corner,
    #[serde(default)]
    pub offset: (u32, u32),
    #[serde(default = "widget_size")]
    pub size: (u32, u32),
    /// The screens it is on; empty for all of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<String>,
    #[serde(default)]
    pub phone: OnPhone,
}

fn widget_size() -> (u32, u32) {
    (240, 120)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnPhone {
    #[default]
    Collapsed,
    Hidden,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Overlay {
    pub id: String,
    pub file: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultView {
    pub tool: String,
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub at: ActionAt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionAt {
    Message,
    Composer,
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ability {
    ReadContext,
    ReadConversation,
    CallPlugin,
    OpenScreen,
    Notice,
    SuggestMessage,
}

/// Durations as people write them: `30s`, `10m`.
mod seconds {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &Option<Duration>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("{}ms", value.unwrap_or_default().as_millis()))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Duration>, D::Error> {
        let text = String::deserialize(d)?;
        let parsed = duration_string::DurationString::from_string(text)
            .map_err(|_| serde::de::Error::custom("expected a time such as `30s` or `10m`"))?;
        Ok(Some(parsed.into()))
    }
}

/// This machine, as `systems` names it.
pub fn system() -> String {
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{}-{arch}", std::env::consts::OS)
}

fn is_id(id: &str) -> bool {
    let mut chars = id.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && (2..=32).contains(&id.len())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Words that stand where a plugin's id would in the API's addresses.
const RESERVED: &[&str] = &["install", "installs", "hooks", "webui", "widgets", "brand"];

const ID: &str = "2 to 32 lowercase letters, digits or `_`, starting with a letter";

impl Manifest {
    /// Read `text` and check everything that can be told from it alone.
    pub fn parse(text: &str) -> Checked<Self> {
        // The format first: a newer one may hold keys this build would only call unknown.
        #[derive(Deserialize)]
        struct Format {
            manifest: Option<u32>,
        }
        match serde_yaml::from_str::<Format>(text).map_err(|e| ManifestError::new("", e.to_string()))?.manifest {
            Some(FORMAT) => {}
            Some(newer) if newer > FORMAT => {
                return Err(ManifestError::new("manifest", format!("{FORMAT}; {newer} needs a newer Vizier")));
            }
            _ => return Err(ManifestError::new("manifest", FORMAT.to_string())),
        }
        // serde_yaml names the path of a value it can't read, and a key it doesn't know.
        let manifest: Manifest = serde_yaml::from_str(text).map_err(|e| {
            let message = e.to_string();
            match message.split_once(": ") {
                Some((path, rest)) if !path.contains(' ') => ManifestError::new(path, rest),
                _ => ManifestError::new("", message),
            }
        })?;
        manifest.check()?;
        Ok(manifest)
    }

    /// Read the manifest of the package in `dir`, and check that what it names is there.
    pub fn read(dir: &Path) -> Checked<Self> {
        let path = dir.join(FILE);
        let missing = || ManifestError::new("", "this file at the root of the package");
        let facts = std::fs::symlink_metadata(&path).map_err(|_| missing())?;
        if !facts.is_file() {
            return Err(missing());
        }
        if facts.len() > MAX_BYTES {
            return Err(ManifestError::new("", format!("at most {} KB", MAX_BYTES >> 10)));
        }
        let text = std::fs::read_to_string(&path).map_err(|e| ManifestError::new("", e.to_string()))?;
        let manifest = Self::parse(&text)?;
        for (field, file) in manifest.files() {
            if !is_inside(dir, &file) {
                return Err(ManifestError::new(field, format!("a file in the package; `{file}` isn't one")));
            }
        }
        Ok(manifest)
    }

    fn check(&self) -> Checked {
        let filled = [("name", &self.name), ("summary", &self.summary)];
        if let Some((field, _)) = filled.iter().find(|(_, text)| text.trim().is_empty()) {
            return Err(ManifestError::new(*field, "a text"));
        }
        if !is_id(&self.id) {
            return Err(ManifestError::new("id", ID));
        }
        if RESERVED.contains(&self.id.as_str()) {
            return Err(ManifestError::new("id", format!("another id; `{}` means something else in addresses", self.id)));
        }
        self.check_run()?;
        self.check_requires()?;
        check_settings("settings", &self.settings)?;
        self.check_tools()?;
        self.check_hooks()?;
        if let Some(channel) = &self.channel {
            check_settings("channel.settings", &channel.settings)?;
            if channel.limits.message == Some(0) {
                return Err(ManifestError::new("channel.limits.message", "a number of characters"));
            }
            if !self.has_a_program() {
                return Err(ManifestError::new("run", "a `command` or `url`, which a channel needs"));
            }
        }
        self.check_webui()?;
        let asks = self.settings.iter().any(|s| s.field_type == SettingType::Model);
        if asks && self.permissions.model.as_ref().is_none_or(|why| why.trim().is_empty()) {
            return Err(ManifestError::new("permissions.model", "why it asks a model, because it has a `model` setting"));
        }
        Ok(())
    }

    /// Whether a program or service has to be there, rather than embedded scripts only.
    pub fn has_a_program(&self) -> bool {
        self.run.as_ref().is_some_and(|run| run.command.is_some() || run.url.is_some())
    }

    fn check_run(&self) -> Checked {
        let run = self.run.clone().unwrap_or_default();
        let given = usize::from(run.command.is_some()) + usize::from(run.url.is_some()) + usize::from(run.scripts);
        if self.run.is_some() && given != 1 {
            return Err(ManifestError::new("run", "exactly one of `command`, `url` and `scripts: true`"));
        }
        if let Some(command) = &run.command {
            check_command("run.command", command)?;
        }
        if let Some(address) = &run.url {
            let parsed = url::Url::parse(address).ok().filter(|u| matches!(u.scheme(), "http" | "https"));
            match parsed {
                None => return Err(ManifestError::new("run.url", "an http or https address")),
                Some(u) if !u.username().is_empty() || u.password().is_some() => {
                    return Err(ManifestError::new("run.url", "an address without a password; use a secret setting"));
                }
                Some(_) => {}
            }
        }
        if run.command.is_none() && (run.isolation == Isolation::Agent || run.settings == SettingsBy::Env) {
            return Err(ManifestError::new("run", "`isolation: agent` and `settings: env` only with `command`"));
        }
        if let Some(build) = &self.build {
            for (at, command) in build.commands.iter().enumerate() {
                check_command(&format!("build.commands[{at}]"), command)?;
            }
            for (system, commands) in &build.systems {
                for (at, command) in commands.iter().enumerate() {
                    check_command(&format!("build.systems.{system}[{at}]"), command)?;
                }
            }
            if build.timeout.is_some_and(|t| t.is_zero()) {
                return Err(ManifestError::new("build.timeout", "a time longer than none"));
            }
        }
        Ok(())
    }

    fn check_requires(&self) -> Checked {
        for (at, program) in self.requires.programs.iter().enumerate() {
            let field = format!("requires.programs[{at}].check");
            check_command(&field, &program.check)?;
            if program.check[0].contains(['/', '\\']) {
                return Err(ManifestError::new(field, "the name of a program, without a path"));
            }
        }
        let mut seen = BTreeSet::new();
        for (at, plugin) in self.requires.plugins.iter().enumerate() {
            let field = format!("requires.plugins[{at}]");
            if !is_id(&plugin.id) || plugin.id == self.id {
                return Err(ManifestError::new(format!("{field}.id"), "the id of another plugin"));
            }
            if !seen.insert(&plugin.id) {
                return Err(ManifestError::new(format!("{field}.id"), "each plugin once"));
            }
            if plugin.source.as_ref().is_some_and(|s| s.git.is_some() == s.archive.is_some()) {
                return Err(ManifestError::new(format!("{field}.source"), "one of `git` and `archive`"));
            }
        }
        Ok(())
    }

    fn check_tools(&self) -> Checked {
        let Some(tools) = &self.tools else { return Ok(()) };
        if tools.scripts.is_empty() && !self.has_a_program() {
            return Err(ManifestError::new("tools", "a program in `run`, or `scripts`"));
        }
        let mut names = BTreeSet::new();
        for (at, tool) in tools.scripts.iter().enumerate() {
            let field = format!("tools.scripts[{at}]");
            if !is_id(&tool.name) || !names.insert(&tool.name) {
                return Err(ManifestError::new(format!("{field}.name"), format!("a name of its own: {ID}")));
            }
            let properties = tool.input.get("properties").and_then(Value::as_object);
            if tool.input.get("type").and_then(Value::as_str) != Some("object") {
                return Err(ManifestError::new(format!("{field}.input"), "a JSON schema of type `object`"));
            }
            // The one is taken out before a tool is called, the other holds the settings.
            if let Some(taken) = [UNCHANGED, "settings"].into_iter().find(|name| properties.is_some_and(|p| p.contains_key(*name))) {
                return Err(ManifestError::new(format!("{field}.input"), format!("no argument called `{taken}`")));
            }
        }
        Ok(())
    }

    fn check_hooks(&self) -> Checked {
        let mut ids = BTreeSet::new();
        for (at, hook) in self.hooks.iter().enumerate() {
            let field = |name: &str| format!("hooks[{at}].{name}");
            if !is_id(&hook.id) || !ids.insert(&hook.id) {
                return Err(ManifestError::new(field("id"), format!("an id of its own: {ID}")));
            }
            if hook.timeout().is_zero() || hook.timeout() > MAX_HOOK_TIMEOUT {
                return Err(ManifestError::new(field("timeout"), "a time up to 60s"));
            }
            if hook.tools != ToolFilter::All && !hook.at.has_a_tool() {
                return Err(ManifestError::new(field("tools"), "nothing, unless it is at `before_tool` or `after_tool`"));
            }
            if hook.guard && (hook.after || hook.at == Point::Handover) {
                return Err(ManifestError::new(field("guard"), "false for a hook that can't deny"));
            }
            if (hook.with_sources || hook.thoughts) && hook.at != Point::Reply {
                return Err(ManifestError::new(field("at"), "`reply`, for `with_sources` and `thoughts`"));
            }
            if hook.script.is_none() && !self.has_a_program() {
                return Err(ManifestError::new(field("script"), "a script, because the plugin has no program"));
            }
        }
        Ok(())
    }

    fn check_webui(&self) -> Checked {
        let Some(webui) = &self.webui else { return Ok(()) };
        let mut ids = BTreeSet::new();
        let pages = webui.pages.iter().map(|p| ("pages", &p.id));
        let widgets = webui.widgets.iter().map(|w| ("widgets", &w.id));
        let overlays = webui.overlays.iter().map(|o| ("overlays", &o.id));
        let actions = webui.actions.iter().map(|a| ("actions", &a.id));
        for (what, id) in pages.chain(widgets).chain(overlays).chain(actions) {
            if !is_id(id) || !ids.insert(id) {
                return Err(ManifestError::new(format!("webui.{what}"), format!("ids of their own; `{id}` isn't: {ID}")));
            }
        }
        for widget in &webui.widgets {
            if !(80..=640).contains(&widget.size.0) || !(40..=640).contains(&widget.size.1) {
                return Err(ManifestError::new("webui.widgets", "a size from 80 by 40 to 640 by 640"));
            }
        }
        let calls = !webui.actions.is_empty() || webui.abilities.contains(&Ability::CallPlugin);
        if calls && !self.has_a_program() {
            return Err(ManifestError::new("webui", "a program in `run`, which actions and `call_plugin` need"));
        }
        Ok(())
    }

    /// Every file the manifest names, with the field that does.
    pub(super) fn files(&self) -> Vec<(String, String)> {
        let mut out = vec![];
        let mut add = |field: String, file: &str| out.push((field, file.to_string()));
        if let Some(icon) = &self.icon {
            add("icon".into(), icon);
        }
        if let Some(icon) = self.channel.as_ref().and_then(|c| c.icon.as_ref()) {
            add("channel.icon".into(), icon);
        }
        if let Some(file) = self.description_file() {
            add("description".into(), file);
        }
        for (at, hook) in self.hooks.iter().enumerate() {
            if let Some(script) = &hook.script {
                add(format!("hooks[{at}].script"), script);
            }
        }
        for (at, tool) in self.tools.iter().flat_map(|t| &t.scripts).enumerate() {
            add(format!("tools.scripts[{at}].script"), &tool.script);
        }
        if let Some(webui) = &self.webui {
            if let Some(look) = &webui.look {
                add("webui.look".into(), look);
            }
            for (id, file) in self.surfaces() {
                add(format!("webui, `{id}`"), file);
            }
        }
        out
    }

    /// `description` when it is a file rather than the text itself.
    pub fn description_file(&self) -> Option<&str> {
        let text = self.description.as_deref()?;
        (text.ends_with(".md") && !text.contains(char::is_whitespace)).then_some(text)
    }

    /// The files shown in frames, by the id a frame is asked for with.
    pub fn surfaces(&self) -> Vec<(&str, &str)> {
        let Some(webui) = &self.webui else { return vec![] };
        let pages = webui.pages.iter().map(|p| (p.id.as_str(), p.file.as_str()));
        let widgets = webui.widgets.iter().map(|w| (w.id.as_str(), w.file.as_str()));
        let overlays = webui.overlays.iter().map(|o| (o.id.as_str(), o.file.as_str()));
        let results = webui.results.iter().map(|r| (r.tool.as_str(), r.file.as_str()));
        pages.chain(widgets).chain(overlays).chain(results).collect()
    }

    /// The commands that prepare it on this machine.
    pub fn build_commands(&self) -> &[Vec<String>] {
        let Some(build) = &self.build else { return &[] };
        let os = std::env::consts::OS;
        build.systems.get(&system()).or_else(|| build.systems.get(os)).unwrap_or(&build.commands)
    }

    /// Whether it runs on this machine at all.
    pub fn runs_here(&self) -> bool {
        self.systems.is_empty() || self.systems.iter().any(|s| *s == system() || s == std::env::consts::OS)
    }

    pub fn fits_vizier(&self, vizier: &Version) -> bool {
        // A build made between releases counts as the release it leads to.
        self.vizier.matches(&Version::new(vizier.major, vizier.minor, vizier.patch))
    }

    /// Whether an agent can have it: tools it may call, or hooks on its work.
    pub fn is_for_agents(&self) -> bool {
        let own_script = |t: &Tools| t.scripts.iter().any(|s| !t.hidden.contains(&s.name));
        let offered = |t: &Tools| match (&t.only, self.has_a_program()) {
            (Some(only), true) => only.iter().any(|name| !t.hidden.contains(name)) || own_script(t),
            (None, true) => true,
            (_, false) => own_script(t),
        };
        !self.hooks.is_empty() || self.tools.as_ref().is_some_and(offered)
    }
}

fn check_command(field: &str, command: &[String]) -> Checked {
    match command.first() {
        Some(program) if !program.trim().is_empty() && !command.iter().any(|word| word.contains('\0')) => Ok(()),
        _ => Err(ManifestError::new(field, "a program and its arguments, as a list")),
    }
}

fn check_settings(field: &str, settings: &[Setting]) -> Checked {
    let mut keys = BTreeSet::new();
    for (at, setting) in settings.iter().enumerate() {
        let field = |name: &str| format!("{field}[{at}].{name}");
        if !is_id(&setting.key) || !keys.insert(&setting.key) {
            return Err(ManifestError::new(field("key"), format!("a key of its own: {ID}")));
        }
        if (setting.field_type == SettingType::Select) == setting.options.is_empty() {
            return Err(ManifestError::new(field("options"), "the choices of a `select`, and only there"));
        }
        let secret = matches!(setting.field_type, SettingType::Secret | SettingType::SecretMap);
        if secret && setting.default.is_some() {
            return Err(ManifestError::new(field("default"), "nothing: a secret in the package isn't one"));
        }
        if let Some(default) = &setting.default
            && !setting.accepts(default)
        {
            return Err(ManifestError::new(field("default"), "a value of the setting's type"));
        }
    }
    Ok(())
}

impl Setting {
    /// Whether `value` is of this setting's type. Nothing at all always is.
    pub fn accepts(&self, value: &Value) -> bool {
        let strings = |v: &Value| v.as_array().is_some_and(|a| a.iter().all(Value::is_string));
        match (self.field_type, value) {
            (_, Value::Null) => true,
            (SettingType::Secret | SettingType::String | SettingType::Code, v) => v.is_string(),
            (SettingType::Bool, v) => v.is_boolean(),
            (SettingType::Number, v) => v.is_i64() || v.is_u64(),
            (SettingType::StringList, v) => strings(v),
            (SettingType::SecretMap, v) => v.as_object().is_some_and(|m| m.values().all(Value::is_string)),
            (SettingType::Select, v) => v.as_str().is_some_and(|s| self.options.iter().any(|o| o == s)),
            (SettingType::Model, v) => ["provider", "model"].iter().all(|key| v.get(key).is_some_and(Value::is_string)),
        }
    }
}

/// Whether `file` is a file under `dir`, links followed.
pub(super) fn is_inside(dir: &Path, file: &str) -> bool {
    if crate::agent_file::archive::check_name(file).is_err() {
        return false;
    }
    let (Ok(dir), Ok(path)) = (dir.canonicalize(), dir.join(file).canonicalize()) else { return false };
    path.starts_with(&dir) && path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALLEST: &str = "
manifest: 1
id: weather
name: Weather
version: 1.0.0
summary: Forecasts for a place.
vizier: \">=0.21\"
run: { command: [uvx, weather-mcp] }
tools: {}
";

    fn field_of(text: &str) -> String {
        Manifest::parse(text).expect_err("refused").field
    }

    fn with(more: &str) -> String {
        format!("{SMALLEST}{more}")
    }

    #[test]
    fn the_smallest_manifest_is_a_server_and_a_name() {
        let m = Manifest::parse(SMALLEST).unwrap();
        assert!(m.is_for_agents() && m.has_a_program() && m.runs_here());
        assert!(m.fits_vizier(&Version::parse("0.21.0-dev").unwrap()));
        assert!(!m.fits_vizier(&Version::new(0, 20, 9)));
        assert!(m.build_commands().is_empty());
    }

    #[test]
    fn the_manifest_survives_being_stored() {
        let text = with("hooks: [{ id: out, at: before_tool, tools: [send_mail], guard: true, timeout: 5s }]\nbuild: { commands: [[sh, ./install.sh]], timeout: 10m }\n");
        let first = serde_json::to_value(Manifest::parse(&text).unwrap()).unwrap();
        let again: Manifest = serde_json::from_value(first.clone()).unwrap();
        assert_eq!(serde_json::to_value(&again).unwrap(), first);
        assert_eq!(again.hooks[0].timeout(), Duration::from_secs(5));
        assert_eq!(again.build.unwrap().timeout, Some(Duration::from_secs(600)));
    }

    #[test]
    fn each_mistake_names_its_field() {
        let cases = [
            (SMALLEST.replace("manifest: 1", "manifest: 2"), "manifest"),
            (SMALLEST.replace("id: weather", "id: Weather"), "id"),
            (SMALLEST.replace("name: Weather", "name: ' '"), "name"),
            (SMALLEST.replace("{ command: [uvx, weather-mcp] }", "{ command: [a], url: 'http://x' }"), "run"),
            (SMALLEST.replace("{ command: [uvx, weather-mcp] }", "{ command: [] }"), "run.command"),
            (SMALLEST.replace("{ command: [uvx, weather-mcp] }", "{ url: 'https://me:pw@x' }"), "run.url"),
            (SMALLEST.replace("{ command: [uvx, weather-mcp] }", "{ scripts: true }"), "tools"),
            (with("hooks: [{ id: out, at: before_tool, timeout: 61s }]"), "hooks[0].timeout"),
            (with("hooks: [{ id: out, at: message, tools: [a] }]"), "hooks[0].tools"),
            (with("hooks: [{ id: out, at: message, after: true, guard: true }]"), "hooks[0].guard"),
            (with("settings: [{ key: a1, label: A, type: secret, default: x }]"), "settings[0].default"),
            (with("settings: [{ key: a1, label: A, type: number, default: x }]"), "settings[0].default"),
            (with("settings: [{ key: a1, label: A, type: select }]"), "settings[0].options"),
            (with("settings: [{ key: a1, label: A, type: model }]"), "permissions.model"),
            (with("requires: { plugins: [{ id: weather, version: '1' }] }"), "requires.plugins[0].id"),
            (with("webui: { widgets: [{ id: w1, title: W, file: w.html, size: [9, 9] }] }"), "webui.widgets"),
        ];
        for (text, field) in cases {
            assert_eq!(field_of(&text), field, "{text}");
        }
    }

    #[test]
    fn an_unknown_key_is_named() {
        let error = Manifest::parse(&with("hoks: []")).unwrap_err();
        assert!(error.to_string().contains("hoks"), "{error}");
        let error = Manifest::parse(&with("hooks: [{ id: out, at: message, tmeout: 5s }]")).unwrap_err();
        assert!(error.to_string().contains("tmeout"), "{error}");
    }

    #[test]
    fn a_file_it_names_has_to_be_in_the_package() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(dir.path().join(FILE), with("icon: icon.svg\n")).unwrap();
        assert_eq!(Manifest::read(dir.path()).unwrap_err().field, "icon");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path(), dir.path().join("icon.svg")).unwrap();
            assert_eq!(Manifest::read(dir.path()).unwrap_err().field, "icon");
            std::fs::remove_file(dir.path().join("icon.svg")).unwrap();
        }
        std::fs::write(dir.path().join("icon.svg"), "<svg/>").unwrap();
        Manifest::read(dir.path()).unwrap();
        std::fs::write(dir.path().join(FILE), with("icon: ../icon.svg\n")).unwrap();
        assert_eq!(Manifest::read(dir.path()).unwrap_err().field, "icon");
        let _ = outside;
    }

    #[test]
    fn a_plugin_of_hidden_tools_is_not_for_agents() {
        let hidden = SMALLEST.replace("tools: {}", "tools: { only: [find], hidden: [find] }");
        assert!(!Manifest::parse(&hidden).unwrap().is_for_agents());
        let look_only = SMALLEST.replace("run: { command: [uvx, weather-mcp] }\ntools: {}\n", "webui: {}\n");
        assert!(!Manifest::parse(&look_only).unwrap().is_for_agents());
    }
}
