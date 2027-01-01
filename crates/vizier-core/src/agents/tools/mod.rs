use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::Instrument;

use crate::llm::types::ToolDefinition;
use anyhow::Result;

use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};

use crate::{
    agents::mcp::McpServer,
    agents::tools::{
        detached::{CancelDetachedScript, GetDetachedScript, ListDetachedScripts},
        learning_journal::ReadLearningJournal,
        fetch::FetchWebpage,
        http_client::HttpClient,
        image_gen::ImageGenerate,
        python::{DescribeToolFunction, ExecutePython, ListToolFunctions},
        read_image::ReadImageFile,
        scheduler::{
            DeleteTask, GetTaskDetail, GetTaskRunDetail, ListTask, ListTaskRuns, ScheduleCronTask,
            ScheduleOneTimeTask,
        },
        scratchpad::{AppendTmp, ReadTmp, WriteTmp},
        history::RecallHistory,
        time::{ConvertTime, CurrentTime, ShiftTime, TimeBetween},
        secrets::{GetSecret, SetSecret},
        session_files::{
            GetSessionFilePath, ListSessionFiles, LoadPathAsSessionFile, ReadDocumentFile,
            SendAttachment, SendSessionFile,
        },
        shell::ShellExec,
        skill::{
            CreateSkill, DeleteSkill, ExecuteSkillResource, GetSkillDetails, ListSkills,
            ReadSkillResource, UpdateSkill, UseSkill,
        },
        stt::SttTranscribe,
        consultations::{
            AskConsultingAgentTool, ConsultAgentTool, GetConsultationTool,
            ListConsultableAgentsTool, ListConsultationsTool, ReplyConsultationTool,
            StopConsultationTool, WaitConsultationsTool,
        },
        subagents::{
            AskMainAgentTool, GetSubagentTool, ListSubagentsTool, ReplySubagentTool,
            SpawnSubagentsTool, StopSubagentTool, WaitSubagentsTool,
        },
        think::ThinkTool,
        tts::TtsGenerate,
        vector_memory::{RecallSettings, SEARCH_THRESHOLD, init_vector_memory},
        webui::{CreateWebuiConversation, ListWebuiTopics, SendWebuiMessage},
    },
    dependencies::VizierDependencies,
    error::VizierError,
    indexer::VizierIndexer,
    sandbox::docs::python_identifier,
    schema::{
        AgentId, VizierAttachment, VizierRequestContent, VizierResponse, VizierSession,
    },
    storage::{VizierStorage, agent::AgentStorage},
    utils::agent_workspace,
};

mod artifacts;
mod custom_tools;
mod detached;
pub mod brave_search;
#[cfg(feature = "channel-discord")]
pub mod discord;
pub mod fetch;
mod history;
pub mod http_client;
mod image_gen;
mod learning_journal;
#[cfg(feature = "addon-metavizier")]
pub mod metavizier;
#[cfg(feature = "addon-documents")]
pub mod office;
pub(crate) mod python;
pub(crate) mod react;
mod read_image;
#[cfg(feature = "addon-searxng")]
pub mod searxng;
mod scheduler;
mod scratchpad;
pub mod triggers;
pub mod secrets;
pub mod sessions;
pub mod self_integrations;
pub(crate) mod session_files;
pub mod shell;
mod skill;
pub mod stt;
mod consultations;
mod subagents;
#[cfg(feature = "channel-telegram")]
pub mod telegram;
mod think;
mod time;
pub mod tts;
pub mod ui_kit;
pub mod ui_pages;
pub mod turn_source;
mod vector_memory;
mod webui;

pub type VizierToolDef = Arc<Box<dyn VizierToolDyn + Send + Sync + 'static>>;

/// What a script-callable tool is for, so an agent can list one area at a time
/// instead of every tool. Declaration order is display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolCategory {
    Memory,
    Scheduling,
    Agents,
    Skills,
    Files,
    Scratchpad,
    Web,
    Audio,
    Media,
    Discord,
    Telegram,
    Webui,
    Shell,
    /// The project coding tools. Projects were removed: the variant keeps its place in the
    /// display order and has no tools, so it is never listed (#82).
    Coding,
    Integrations,
    Secrets,
    /// The question tools: ask a person one or more
    /// structured questions. Offered only in a turn somebody can answer, so its category line
    /// is absent from an unattended prompt.
    Questions,
    /// The time tools: the prompt carries no clock, so an agent
    /// asks these for the time, converts between zones and does date arithmetic.
    Time,
    /// The Workspace tools. Workspaces were removed by spec 064:
    /// the variant keeps its place in the display order and has no tools, so it is never listed
    /// (#82).
    Workspaces,
    /// Subagents as temporary workers: the main agent hires,
    /// waits for, answers and stops workers; a worker asks its main agent. Who sees which tool
    /// is decided per turn by `available`.
    Subagents,
    /// Recall tool outputs pruned from the model's view.
    History,
    /// Make, change and organise the agent's own custom tools.
    /// The custom tools themselves are listed under the agent's own categories.
    CustomTools,
    /// Interactive pages drawn in a WebUI reply. Offered only in
    /// WebUI conversations, by the tool's `available`.
    Ui,
    /// Consulting other agents: ask a real, separate agent the
    /// person may use, wait for its answer, reply to its questions and follow up. The consulted
    /// side is offered only the tool to ask back.
    Consultations,
    /// The session tools: list the agent's own conversations and
    /// wake one, so work happens in a conversation the person is in rather than in a throwaway
    /// one. The conversation woken is always one of the calling agent's own.
    Sessions,
    /// Triggers: `nothing_to_report` in a trigger run; the tools that read
    /// and manage triggers elsewhere.
    Triggers,
}

impl ToolCategory {
    pub const ALL: [ToolCategory; 26] = [
        Self::Memory,
        Self::Scheduling,
        Self::Agents,
        Self::Skills,
        Self::Files,
        Self::Scratchpad,
        Self::Web,
        Self::Audio,
        Self::Media,
        Self::Discord,
        Self::Telegram,
        Self::Webui,
        Self::Shell,
        Self::Coding,
        Self::Integrations,
        Self::Secrets,
        Self::Questions,
        Self::Time,
        Self::Workspaces,
        Self::Subagents,
        Self::History,
        Self::CustomTools,
        Self::Ui,
        Self::Consultations,
        Self::Sessions,
        Self::Triggers,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Scheduling => "scheduling",
            Self::Agents => "agents",
            Self::Skills => "skills",
            Self::Files => "files",
            Self::Scratchpad => "scratchpad",
            Self::History => "history",
            Self::Web => "web",
            Self::Audio => "audio",
            Self::Media => "media",
            Self::Discord => "discord",
            Self::Telegram => "telegram",
            Self::Webui => "webui",
            Self::Shell => "shell",
            Self::Coding => "coding",
            Self::Integrations => "integrations",
            Self::Secrets => "secrets",
            Self::Questions => "questions",
            Self::Time => "time",
            Self::Workspaces => "workspaces",
            Self::Subagents => "subagents",
            Self::CustomTools => "custom_tools",
            Self::Ui => "ui",
            Self::Consultations => "consultations",
            Self::Sessions => "sessions",
            Self::Triggers => "triggers",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Memory => "Search, read, write and organise long-term memory",
            Self::Scheduling => "Schedule one-time and recurring tasks and check their results",
            Self::Agents => "See and stop your background work (detached scripts)",
            Self::Skills => "Create, find and use reusable skills",
            Self::Files => "Read files attached to this conversation and send attachments",
            Self::Scratchpad => {
                "Temporary notes private to this conversation, deleted once it goes idle"
            }
            Self::History => {
                "Recall tool outputs pruned from this conversation's view; recall them in a script and return only what you need"
            }
            Self::Web => "Search the web and news, fetch pages, make HTTP requests",
            Self::Audio => "Generate speech from text and transcribe audio",
            Self::Media => "Generate images",
            Self::Discord => {
                "Send, read and react to Discord messages; look up guild, channel and member info"
            }
            Self::Telegram => "Send, read and react to Telegram messages",
            Self::Webui => "Message WebUI users and list their topics",
            Self::Shell => "Run shell commands",
            Self::Coding => {
                "Read, search and change files in the project folder, see its git state, and run commands"
            }
            Self::Integrations => "Manage your own MCP servers, addons and channel connections",
            Self::Secrets => {
                "Credentials stored for this agent only; values are usable in scripts but never shown to the model"
            }
            Self::Questions => {
                "Ask the person one or more structured questions; the answer arrives as their next message"
            }
            Self::Time => {
                "The current time, timezone conversion and date arithmetic; the prompt does not carry a clock"
            }
            Self::Workspaces => {
                "Wake other agents in a shared Workspace by mentioning them, and post to or read a Workspace from any conversation"
            }
            Self::Subagents => {
                "Hire temporary workers for parts of a task, wait for them, answer their questions and stop them"
            }
            Self::CustomTools => "Make, change and organise your own custom tools",
            Self::Ui => {
                "Draw interactive HTML pages (apps, games, dashboards) in your reply and change them with small edits"
            }
            Self::Consultations => {
                "Ask another agent for its knowledge, tools or judgment; wait for its answer, reply to its questions and follow up"
            }
            Self::Sessions => {
                "List your own conversations and start work in one of them, so the answer lands where the person is"
            }
            Self::Triggers => "Triggers that start a run when something happens, and how a trigger run ends",
        }
    }
}

/// Names that were retired rather than aliased, with the guidance to show when a
/// caller still uses one. Keep this table until the pre-1.0 removal tracker (#82)
/// says these compatibility hints can go.
/// The one hint for the three background-job tools spec 058 retired.
const BACKGROUND_REPLACED: &str = "background_subagents was replaced: run execute_python with detached=true for background work (see list_detached_scripts, get_detached_script and cancel_detached_script); for workers use spawn_subagents then wait_subagents (category subagents).";

/// The hint for the fan-out tools spec 059 retired (and the older name the first replaced).
const FAN_OUT_REPLACED: &str = "parallel_subagents was retired: call spawn_subagents(tasks=[...]), then wait_subagents(ids=[...], until='all') (category subagents). Workers can ask you questions; answer with reply_subagent.";

pub const RETIRED_TOOL_NAMES: &[(&str, &str)] = &[
    ("read_dream_journal", "use read_learning_journal"),
    ("write_dream_journal", "journal entries are saved automatically"),
    ("paralel_subtasks", FAN_OUT_REPLACED),
    ("parallel_subagents", FAN_OUT_REPLACED),
    (
        "background_subagents",
        BACKGROUND_REPLACED,
    ),
    (
        "list_background_jobs",
        BACKGROUND_REPLACED,
    ),
    (
        "cancel_background_job",
        BACKGROUND_REPLACED,
    ),
    // Spec 064: Workspaces were removed and consult_agent is live again (category
    // consultations); every name that addressed another agent points at it.
    ("delegate_agent", WORKSPACES_REMOVED),
    ("mention_agent", WORKSPACES_REMOVED),
    ("send_message_to_workspace", WORKSPACES_REMOVED),
    ("list_workspaces", WORKSPACES_REMOVED),
    ("read_workspace_messages", WORKSPACES_REMOVED),
    ("ui_render_interactive_ui", UI_REPLACED),
    ("render_interactive_ui", UI_REPLACED),
    ("ui_components", UI_REPLACED),
    // Projects and their coding tools were removed.
    ("read_file", PROJECTS_REMOVED),
    ("list_files", PROJECTS_REMOVED),
    ("glob", PROJECTS_REMOVED),
    ("grep", PROJECTS_REMOVED),
    ("write_file", PROJECTS_REMOVED),
    ("edit_file", PROJECTS_REMOVED),
    ("git_status", PROJECTS_REMOVED),
    ("git_diff", PROJECTS_REMOVED),
    ("git_log", PROJECTS_REMOVED),
    ("lsp_definition", PROJECTS_REMOVED),
    ("lsp_diagnostics", PROJECTS_REMOVED),
    ("lsp_hover", PROJECTS_REMOVED),
    ("lsp_references", PROJECTS_REMOVED),
    ("lsp_symbols", PROJECTS_REMOVED),
    ("propose_plan", PROJECTS_REMOVED),
    ("workspace_shell", PROJECTS_REMOVED),
];

/// Spec 064: the hint for every Workspace tool and for `delegate_agent`.
const WORKSPACES_REMOVED: &str = "Workspaces were removed: consult another agent with consult_agent, then wait_consultations for its answer (category consultations). list_consultable_agents lists the agents you may consult.";

/// The hint for every coding tool of the removed project chats.
const PROJECTS_REMOVED: &str = "Projects and their coding tools were removed. Work with files through the tools of category files, and run commands with category shell when the agent has it.";

/// Spec 063: the WebUI's generative UI client tools became the built-in `ui_render`.
const UI_REPLACED: &str = "This tool was replaced by ui_render (category ui), which draws an HTML page and ends the turn. Read its guide first: describe_tool_function(\"ui_render\").";

/// The guidance for a retired tool name, if the name is known.
pub fn retired_hint(name: &str) -> Option<&'static str> {
    RETIRED_TOOL_NAMES
        .iter()
        .find(|(retired, _)| *retired == name)
        .map(|(_, hint)| *hint)
}

#[derive(Clone)]
pub struct ToolContext {
    pub session: VizierSession,
    pub pending_attachments: Arc<Mutex<Vec<VizierAttachment>>>,
    /// The session's hooks, so tools that dispatch other tools (the Python
    /// sandbox bridge) run them through the same hook pipeline as direct calls.
    pub hooks: Option<Arc<crate::agents::hook::VizierSessionHooks>>,
    /// The turn's `VizierRequest::background_depth`, which a detached launch checks
    /// against `MAX_BACKGROUND_DEPTH`. 0 outside an ordinary chat turn.
    pub background_depth: u8,
    /// The turn's `VizierRequest::subagent_depth`: 0 for the main agent, 1 for its
    /// workers. The subagent management tools are offered only below `subagents.max_depth`; a
    /// detached script inherits its turn's value.
    pub subagent_depth: u8,
    /// The turn's `VizierRequest::consultation_chain`: the consulting agents above
    /// this turn. Its length is the consultation depth; a detached script inherits it.
    pub consultation_chain: Vec<crate::schema::AgentId>,
    /// Images a tool loaded for the model to see (`read_image_file`), however it was called —
    /// directly, or from an `execute_python` script. The agent loop adds them to the
    /// conversation after the round's tool results.
    pub loaded_images: Arc<Mutex<Vec<VizierAttachment>>>,
    /// The moment at which the agent loop's `tools.timeout` will cut the current direct
    /// tool call off. Script calls inherit the deadline of their `execute_python` call.
    pub deadline: Option<tokio::time::Instant>,
    /// The tools the person's client offers for this turn: set
    /// only for a chat turn whose request came over a WebSocket that declared some and is
    /// still open, `None` everywhere else.
    pub client: Option<Arc<crate::agents::client::ClientTools>>,
    /// Asking the person: the shared service plus this
    /// turn's own one-set slot. Both tools read it; nothing else does.
    pub questions: crate::questions::QuestionsHandle,
    /// Whether somebody is there to answer this turn (`specs/042-agent-asking-question`,
    /// research R2): a chat, voice or client-event turn in a conversation a person can see.
    /// False for every unattended turn — a dream, a task run, a background piece, an
    /// inter-agent turn, a side chat and an ordinary REST prompt — so a tool that needs an
    /// answer can take itself out of the offer instead of asking nobody.
    pub interactive: bool,
    /// The person this turn may act for, if there is exactly one. The default is nobody.
    pub asker: crate::agents::asker::Asker,
    /// The values this turn handled through `set_secret`/`get_secret`, scrubbed from the
    /// script report, logs and telemetry. Empty — and so a no-op —
    /// on every turn that touches no secret.
    pub secret_redactor: Arc<crate::secrets::SecretRedactor>,
    /// The conversations a dream cycle reflects on: the only
    /// sessions a dream may read session files from or promote an artifact from. Empty on every
    /// ordinary, scheduled and background turn.
    pub dream_sources: Vec<VizierSession>,
    /// Inside a detached script: the turn that launched it may already be over, so
    /// nothing that needs the live turn is offered. With `interactive: false` and
    /// `client: None` it takes the question tools and client tools out; this flag also drops
    /// every turn-ending entry from [`turn_catalogue`].
    pub detached: bool,
    /// The detached script this context runs inside, if any. `spawn_subagents` copies it
    /// onto its requests (`VizierRequest.parent_detached_id`), so a script launched by a
    /// sub-agent records its parent and a cancel cascades to it.
    pub parent_detached_id: Option<String>,
    /// How the tool call this context belongs to can move to the background, when the person
    /// has a message read before it ends.
    pub handoff: crate::agents::handoff::Handoff,
    /// Set when this turn answers a direct message on a chat platform;
    /// `None` in a group and on every other turn.
    pub direct_message: Option<DirectMessage>,
    /// The agent's custom tools for this turn: the service while
    /// they are offered, the category snapshot, the call chain and the script router.
    pub custom: crate::custom_tools::CustomTurn,
    /// What this turn runs on, which the temporary workers it hires run on too. `None` where no
    /// turn is behind the context, such as a monitor's check.
    pub run_choice: Option<crate::schema::RunChoice>,
    /// What this turn may react to, and its reactions that still stand.
    pub reactions: react::ReactionTurn,
}

/// A chat platform's direct message, as its channel reader stamped it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirectMessage {
    /// The sender's platform id, only when they proved the account is theirs.
    pub verified_sender: Option<String>,
}

impl DirectMessage {
    /// Say in `metadata` whether a request answers a direct message, for a turn a reader starts
    /// from something other than a message, such as a pressed answer.
    pub fn mark(request: &mut crate::schema::VizierRequest, direct: bool) {
        if let Some(metadata) = request.metadata.as_object_mut() {
            metadata.insert("is_dm".into(), direct.into());
        }
    }

    /// Read off a request. `verified` and the metadata are the reader's own words: a client's
    /// are cleared on receipt, and only a platform conversation is asked.
    pub fn of(request: &crate::schema::VizierRequest) -> Option<Self> {
        if request.metadata.get("is_dm")?.as_bool() != Some(true) {
            return None;
        }
        let verified_sender = (request.verified == Some(true))
            .then(|| request.metadata.get("platform_user_id")?.as_str().map(str::to_string))
            .flatten();
        Some(Self { verified_sender })
    }
}

impl ToolContext {
    /// Whether this runs a monitor's check: a detached script on a
    /// trigger's conversation. A trigger run itself cannot detach, so nothing else matches.
    pub fn is_monitor_check(&self) -> bool {
        self.detached && self.session.is_trigger_run()
    }

    /// Whether this is a dream cycle's turn.
    pub fn in_dream(&self) -> bool {
        matches!(self.session.1, crate::schema::VizierChannelId::Dream(..))
    }

    /// Whether this is a turn where the agent learns, a dream or a reflection: nobody is there,
    /// and its scripts reach only [`VizierTools::LEARNING_TOOL_NAMES`] and the journal reader.
    pub fn in_learning(&self) -> bool {
        matches!(
            self.session.1,
            crate::schema::VizierChannelId::Dream(..)
                | crate::schema::VizierChannelId::Reflection(_)
        )
    }
}

/// Whether somebody is there to answer this turn.
///
/// The test is a whitelist on the request kind and then on the conversation, so a request kind
/// nobody has classified yet is unattended until someone says otherwise. The `match` is
/// exhaustive on purpose: adding a request kind fails the build here rather than silently
/// offering a question tool to a turn with no person on the other end.
pub fn is_interactive_turn(content: &VizierRequestContent, session: &VizierSession) -> bool {
    let somebody_may_answer = match content {
        // A person typed, spoke or clicked, and is waiting on this turn's reply.
        VizierRequestContent::Chat(_)
        | VizierRequestContent::AudioChat(..)
        | VizierRequestContent::ClientEvent(_) => true,
        // REST `prompt`: the reply is the response body and no socket is open to answer on.
        VizierRequestContent::Prompt(_) => false,
        // The agent is told to read, not to reply.
        VizierRequestContent::SilentRead(_) => false,
        // A machine wrote the prompt: a scheduled run, or a dream cycle's own work.
        VizierRequestContent::Unattended(_) => false,
        // A command is executed, not answered.
        VizierRequestContent::Command(_) => false,
        // An unattended voice turn, dispatched beside `Prompt`/`Unattended`.
        VizierRequestContent::AudioPrompt(..) => false,
        // A pre-058 report, read from history only (#82).
        VizierRequestContent::BackgroundReport(_) => false,
        // Finished detached scripts: the conversation the person is on,
        // continuing, so the agent may ask its follow-up question here. The conversation test
        // below still keeps it out of task, dream and sub-agent conversations.
        VizierRequestContent::DetachedDelivery(_) => true,
        // An off-the-record aside: nothing above or around it is saved, so an answer would have
        // nowhere to land.
        VizierRequestContent::Btw(_) => false,
        // A person just answered a set and is waiting on the reply, so this is as interactive as a
        // typed message — and the agent may ask its next question in it (US6 #6).
        VizierRequestContent::QuestionAnswer(_) => true,
        // A worker: nobody but its main agent reads it, and it asks that agent with
        // `ask_main_agent`, never a person.
        VizierRequestContent::SubagentTask(_) | VizierRequestContent::SubagentReply(_) => false,
        // A woken turn: the agent started it itself and nobody is waiting on the
        // answer in that conversation, so it may not ask a person a question.
        VizierRequestContent::Woken(_) | VizierRequestContent::AppScheduled(_) => false,
    };
    somebody_may_answer && session_has_person(session)
}

/// Whether people are on this conversation at all. A task, dream, subagent, consultation,
/// inter-agent or system conversation has no person on it, whatever the request kind says.
pub fn session_has_person(session: &VizierSession) -> bool {
    session.1.web_user().is_some() || session.1.platform().is_some()
}

#[derive(Clone, Default)]
pub struct VizierToolSet {
    pub tools: HashMap<String, Arc<Box<dyn VizierToolDyn + Send + Sync + 'static>>>,
}

impl VizierToolSet {
    pub fn new() -> Self {
        Self {
            tools: HashMap::new(),
        }
    }

    pub fn tool<Tool: VizierToolDyn + Sync + Send + 'static>(mut self, tool: Tool) -> Self {
        self.tools
            .insert(tool.tool_name(), Arc::new(Box::new(tool)));

        self
    }

    pub fn get_tool(&self, function_name: String) -> Result<VizierToolDef> {
        let tool = self
            .tools
            .get(&function_name)
            .ok_or(VizierError(format!("{function_name} does not exists")))?;

        Ok(tool.clone())
    }

    async fn call(
        &self,
        function_name: String,
        args: String,
        ctx: &ToolContext,
    ) -> Result<serde_json::Value, VizierError> {
        let _span = tracing::info_span!("tool_call", function = %function_name).entered();
        tracing::trace!(function = %function_name, "tool call started");
        let tool = self
            .tools
            .get(&function_name)
            .ok_or(VizierError(format!("{function_name} does not exists")))?;

        let output = tool.tool_call(args, ctx).await?;
        tracing::trace!(function = %function_name, "tool call completed");
        serde_json::from_str(&output).map_err(|err| VizierError(err.to_string()))
    }
}

/// The GenAI `execute_tool` span. `call_id` is the model's tool call id: a call made from a
/// script has none. Arguments and result are content, recorded only when the GenAI content
/// capture is on (`crate::llm::telemetry::capture_content`) and only after the call — a
/// script that retrieved a secret has armed the turn's redactor by then.
pub(crate) fn execute_tool_span(function_name: &str, call_id: Option<&str>) -> tracing::Span {
    tracing::info_span!(
        "execute_tool",
        otel.name = %format!("execute_tool {function_name}"),
        otel.status_code = tracing::field::Empty,
        gen_ai.operation.name = "execute_tool",
        gen_ai.tool.name = %function_name,
        gen_ai.tool.type = "function",
        gen_ai.tool.call.id = call_id,
        gen_ai.tool.call.arguments = tracing::field::Empty,
        gen_ai.tool.call.result = tracing::field::Empty,
        error.type = tracing::field::Empty,
        vizier.tool.ends_turn = tracing::field::Empty,
    )
}

/// Record what the tool was called with, with the turn's secrets scrubbed out. Called after
/// dispatch, never at span creation, so a value the call itself handled is covered.
pub(crate) fn record_tool_arguments(
    span: &tracing::Span,
    arguments: &str,
    redactor: Option<&crate::secrets::SecretRedactor>,
) {
    if let Some(recorded) =
        arguments_to_record(crate::llm::telemetry::capture_content(), arguments, redactor)
    {
        span.record("gen_ai.tool.call.arguments", recorded);
    }
}

/// What an `execute_tool` span records for the call's arguments: nothing at all unless content
/// capture is on, and with it on, the arguments with the turn's secrets scrubbed. One decision,
/// so the gate and the scrub cannot drift apart.
fn arguments_to_record(
    capture: bool,
    arguments: &str,
    redactor: Option<&crate::secrets::SecretRedactor>,
) -> Option<String> {
    if !capture {
        return None;
    }
    Some(match redactor {
        Some(redactor) if redactor.is_armed() => redact_arguments(arguments, redactor),
        _ => arguments.to_string(),
    })
}

/// A JSON argument object scrubbed value-by-value, so a secret containing quotes or line
/// breaks is matched before serialisation escapes it; anything else falls back to exact
/// text replacement.
fn redact_arguments(arguments: &str, redactor: &crate::secrets::SecretRedactor) -> String {
    match serde_json::from_str::<serde_json::Value>(arguments) {
        Ok(mut value) => {
            redactor.json(&mut value);
            value.to_string()
        }
        Err(_) => redactor.text(arguments),
    }
}

pub(crate) fn record_tool_result(
    span: &tracing::Span,
    result: &Result<VizierResponse>,
    redactor: Option<&crate::secrets::SecretRedactor>,
) {
    let capture = crate::llm::telemetry::capture_content();
    if result.is_err() {
        span.record("otel.status_code", "ERROR");
        span.record("error.type", "tool_error");
    }
    if let Some(recorded) = result_to_record(capture, result, redactor) {
        span.record("gen_ai.tool.call.result", recorded);
    }
}

/// What a call records as its result, under the same gate and scrub as the arguments.
fn result_to_record(
    capture: bool,
    result: &Result<VizierResponse>,
    redactor: Option<&crate::secrets::SecretRedactor>,
) -> Option<String> {
    if !capture {
        return None;
    }
    Some(match result {
        Ok(response) => recorded_tool_result(response, redactor),
        Err(err) => recorded_tool_error(&err.to_string(), redactor),
    })
}

/// What a successful call records as its result: the model's copy, without the response
/// envelope, with the turn's secrets scrubbed.
fn recorded_tool_result(
    response: &VizierResponse,
    redactor: Option<&crate::secrets::SecretRedactor>,
) -> String {
    match &response.content {
        crate::schema::VizierResponseContent::ToolResponse { response } => match redactor {
            Some(redactor) if redactor.is_armed() => {
                let mut response = response.clone();
                redactor.json(&mut response);
                response.to_string()
            }
            _ => response.to_string(),
        },
        other => {
            let text = serde_json::to_string(other).unwrap_or_default();
            match redactor {
                Some(redactor) => redactor.text(&text),
                None => text,
            }
        }
    }
}

fn recorded_tool_error(message: &str, redactor: Option<&crate::secrets::SecretRedactor>) -> String {
    match redactor {
        Some(redactor) => redactor.text(message),
        None => message.to_string(),
    }
}

/// Run one tool call the model asked for under its `execute_tool` span, cut off at `limit`.
pub async fn traced_tool_call(
    function_name: &str,
    call_id: &str,
    args: &str,
    limit: std::time::Duration,
    redactor: Option<&crate::secrets::SecretRedactor>,
    call: impl std::future::Future<Output = Result<VizierResponse>>,
) -> std::result::Result<Result<VizierResponse>, tokio::time::error::Elapsed> {
    let span = execute_tool_span(function_name, Some(call_id));
    let outcome = tokio::time::timeout(limit, call)
        .instrument(span.clone())
        .await;
    record_tool_arguments(&span, args, redactor);
    match &outcome {
        Ok(result) => record_tool_result(&span, result, redactor),
        Err(_) => {
            span.record("otel.status_code", "ERROR");
            span.record("error.type", "timeout");
        }
    }
    outcome
}

/// Name-based dispatch over the agent's script-callable tools: every native tool
/// with a category, the addons' tools, plus the MCP servers' tools.
#[derive(Clone)]
pub struct ToolRouter {
    pub default_toolset: VizierToolSet,
    pub user_toolset: VizierToolSet,
    /// Native tools contributed by the agent's channel connections, and its self-management
    /// tools while any family is granted.
    pub integration_toolset: VizierToolSet,
    /// Each attached addon's tools, listed under the addon id as their category.
    pub addons: BTreeMap<String, AddonTools>,
    pub mcp: HashMap<String, Arc<McpServer>>,
    /// Category names an MCP server may not take: every registered addon id, attached or not.
    pub reserved: Arc<Vec<String>>,
}

impl ToolRouter {
    /// A router with no tools: for tests and for contexts that call nothing.
    pub fn empty() -> Self {
        Self {
            default_toolset: VizierToolSet::new(),
            user_toolset: VizierToolSet::new(),
            integration_toolset: VizierToolSet::new(),
            addons: Default::default(),
            mcp: Default::default(),
            reserved: Arc::new(vec![]),
        }
    }

    /// Category names a client category may not take: the addon ids, the MCP server keys,
    /// and the categories those servers are listed under.
    pub fn client_reserved_categories(&self) -> Vec<String> {
        let mut reserved: Vec<String> = self.reserved.iter().cloned().collect();
        for server in self.mcp.keys() {
            reserved.push(server.clone());
            reserved.push(mcp_category_name(server, &self.reserved));
        }
        reserved
    }
}

/// One addon's tools and the description its category line carries.
#[derive(Clone)]
pub struct AddonTools {
    pub description: String,
    pub toolset: VizierToolSet,
}

/// What a catalogue name dispatches to.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolTarget {
    Native(String),
    /// `tool` is the server's own name for it.
    Mcp {
        server: String,
        tool: String,
    },
    /// A tool of one of this turn's [`turn_source::TurnToolSource`]s (the person's client, the
    /// agent's custom tools, an app's), by the source's id. Only
    /// [`turn_catalogue`] produces it, and only `RouterBridge` dispatches it.
    Turn { source: &'static str },
}

/// One script-callable function: the single source for its name, category and dispatch.
#[derive(Clone, Debug)]
pub struct CatalogueEntry {
    pub name: String,
    pub category: String,
    pub target: ToolTarget,
    pub definition: ToolDefinition,
    /// A successful call is the turn's final answer; the definition already carries the notice.
    pub ends_turn: bool,
}

/// Appended once to the description of every tool that ends the turn, wherever its
/// definition is built, so the agent learns it from the tool and not from standing prompts.
pub const ENDS_TURN_NOTICE: &str = "Calling this ends your turn: its result is your final answer, so finish all other work first and expect no further round. If the call fails you get the error and the turn continues.";

/// `description` with [`ENDS_TURN_NOTICE`] when `ends_turn`; unchanged otherwise, and never
/// twice.
pub fn with_ends_turn_notice(description: String, ends_turn: bool) -> String {
    if !ends_turn || description.contains(ENDS_TURN_NOTICE) {
        return description;
    }
    if description.is_empty() {
        ENDS_TURN_NOTICE.to_string()
    } else {
        format!("{description} {ENDS_TURN_NOTICE}")
    }
}

/// A native tool's definition, with the turn-ending notice when it is flagged.
pub(crate) fn flagged_definition(tool: &(impl VizierToolDyn + ?Sized)) -> ToolDefinition {
    let mut definition = tool.tool_def();
    definition.description = with_ends_turn_notice(definition.description, tool.ends_turn());
    definition
}

/// A category line of the system prompt.
#[derive(Clone, Debug, PartialEq)]
pub struct CategorySummary {
    pub name: String,
    pub description: String,
}

#[derive(Clone)]
pub struct VizierTools {
    pub router: ToolRouter,
    /// The only tools the model calls directly: `think`, `execute_python` and the docs tools.
    pub sandbox_toolset: VizierToolSet,
    /// Changes only when the composed tool set does, so the system prompt that lists them
    /// stays byte-identical across turns in between.
    pub categories: Vec<CategorySummary>,
    /// The integration layer this snapshot was composed from, kept for status and for the
    /// next refresh to reuse unchanged MCP connections.
    pub integrations: Arc<crate::integrations::IntegrationTools>,
}

#[async_trait::async_trait]
pub trait VizierToolDyn {
    fn tool_name(&self) -> String;

    fn category(&self) -> Option<ToolCategory>;

    /// Whether a successful call is the turn's final answer.
    fn ends_turn(&self) -> bool;

    /// Whether the tool's result comes from a model, so a
    /// custom tool that calls it is marked model-backed.
    fn model_backed(&self) -> bool;

    /// Whether this turn is offered the tool at all. False takes it out of the catalogue, out of
    /// the category lines and out of reach of a script, so an agent never sees a tool it cannot
    /// use here.
    fn available(&self, ctx: &ToolContext) -> bool;

    fn tool_def(&self) -> ToolDefinition;

    fn description(&self) -> String;

    fn input_schema(&self) -> serde_json::Value;

    fn output_schema(&self) -> serde_json::Value;

    /// A long reference read on demand through `describe_tool_function` (`guide`), for a tool
    /// whose use does not fit its description.
    fn guide(&self) -> Option<&'static str>;

    async fn tool_call(&self, args: String, ctx: &ToolContext) -> Result<String, VizierError>;
}

#[async_trait::async_trait]
impl<Tool: VizierTool + Sync + Send> VizierToolDyn for Tool {
    fn tool_name(&self) -> String {
        Self::name()
    }

    fn category(&self) -> Option<ToolCategory> {
        Self::category()
    }

    fn ends_turn(&self) -> bool {
        <Self as VizierTool>::ends_turn()
    }

    fn model_backed(&self) -> bool {
        <Self as VizierTool>::model_backed()
    }

    fn available(&self, ctx: &ToolContext) -> bool {
        <Self as VizierTool>::available(self, ctx)
    }

    fn tool_def(&self) -> ToolDefinition {
        ToolDefinition {
            name: Self::name(),
            description: self.description(),
            parameters: Self::input_schema(),
        }
    }

    fn description(&self) -> String {
        <Self as VizierTool>::description(self)
    }

    fn input_schema(&self) -> serde_json::Value {
        Self::input_schema()
    }

    fn output_schema(&self) -> serde_json::Value {
        Self::output_schema()
    }

    fn guide(&self) -> Option<&'static str> {
        <Self as VizierTool>::guide()
    }

    async fn tool_call(&self, args: String, ctx: &ToolContext) -> Result<String, VizierError> {
        let input = serde_json::from_str(&args).map_err(|err| VizierError(err.to_string()))?;
        let output = self.call(input, ctx).await?;

        serde_json::to_string(&output).map_err(|err| VizierError(err.to_string()))
    }
}

#[async_trait::async_trait]
pub trait VizierTool {
    type Input: JsonSchema + for<'a> Deserialize<'a> + Serialize;
    type Output: JsonSchema + for<'a> Deserialize<'a> + Serialize;

    fn name() -> String;

    /// The category a script lists this tool under; `None` only for the tools the model
    /// calls directly.
    fn category() -> Option<ToolCategory>;

    /// Whether a successful call is the turn's final answer, with no further model round.
    /// Only code mode acts on it: the call must be made from `execute_python`.
    fn ends_turn() -> bool {
        false
    }

    /// Whether the result comes from a model: sub-agents, other agents, image generation,
    /// vision, speech. Default false.
    fn model_backed() -> bool {
        false
    }

    /// Whether this turn is offered the tool. Every ordinary tool is; one that needs a person on
    /// the other end overrides this and decides per turn.
    fn available(&self, _ctx: &ToolContext) -> bool {
        true
    }

    /// A reference too long for the description, returned by `describe_tool_function` as
    /// `guide`. The description should say to read it. Default none.
    fn guide() -> Option<&'static str> {
        None
    }

    fn input_schema() -> serde_json::Value {
        serde_json::to_value(schema_for!(<Self as VizierTool>::Input)).unwrap()
    }

    fn output_schema() -> serde_json::Value {
        serde_json::to_value(schema_for!(<Self as VizierTool>::Output)).unwrap()
    }

    fn description(&self) -> String;

    async fn call(&self, args: Self::Input, ctx: &ToolContext)
    -> Result<Self::Output, VizierError>;
}

/// A tool's serialised output as a `VizierResponse`: tools that already answer
/// with one pass through, everything else is wrapped as a `ToolResponse`.
fn tool_output_to_response(output: &str) -> Result<VizierResponse> {
    let res = serde_json::from_str::<serde_json::Value>(output)?;

    if let Ok(vizier_response) = serde_json::from_value(res.clone()) {
        return Ok(vizier_response);
    }

    Ok(VizierResponse {
        timestamp: crate::time::now(),
        content: crate::schema::VizierResponseContent::ToolResponse { response: res },
        attachments: vec![],
        ..Default::default()
    })
}

/// `name`, or `{name}_{suffix}` when it is a built-in category's name or in `reserved`: the
/// one clash rule MCP servers and client categories share.
pub(crate) fn reserved_category_name(name: &str, reserved: &[String], suffix: &str) -> String {
    if ToolCategory::ALL
        .iter()
        .any(|category| category.name() == name)
        || reserved.iter().any(|taken| taken == name)
    {
        format!("{name}_{suffix}")
    } else {
        name.to_string()
    }
}

/// An MCP server's category: its key, unless that is a built-in category's or an addon's name.
fn mcp_category_name(server: &str, reserved: &[String]) -> String {
    reserved_category_name(server, reserved, "mcp")
}

/// A client category's name: as declared, unless that is a built-in category's name or in
/// `reserved` (the addon ids, the agent's MCP server keys and their category names).
pub fn client_category_name(category: &str, reserved: &[String]) -> String {
    reserved_category_name(category, reserved, "client")
}

/// The functions a script in this turn can call: the router's, then each turn source's
/// (client, custom).
pub async fn turn_catalogue(router: &ToolRouter, ctx: &ToolContext) -> Vec<CatalogueEntry> {
    let mut entries = router.catalogue(ctx).await;
    // First wins: a later source never takes a name an earlier one has, so a
    // custom tool whose name a tool attached later took is not offered until it is renamed.
    let mut taken: HashSet<String> = entries.iter().map(|entry| entry.name.clone()).collect();
    for source in turn_source::sources() {
        for entry in source.entries(router, ctx).await {
            if taken.insert(entry.name.clone()) {
                entries.push(entry);
            }
        }
    }
    // A monitor's check makes no model call.
    if ctx.is_monitor_check() {
        let model_backed = router.model_backed_names();
        entries.retain(|entry| check_may_call(entry, &model_backed));
    }
    // A detached script has no turn to end.
    if ctx.detached {
        entries.retain(|entry| !entry.ends_turn);
    }
    // A dream's scripts reach its own toolset only: a guessed name (`delete_custom_tool`, a
    // custom tool, `set_secret`) is not in the catalogue, so it is never dispatched.
    if ctx.in_learning() {
        entries.retain(|entry| VizierTools::learning_may_call(&entry.name));
    }
    entries
}

/// Whether a monitor's check may call `entry`: nothing that makes
/// a model call, hands work to a model, or wakes a conversation. Turn-ending tools go with every
/// detached script's.
fn check_may_call(entry: &CatalogueEntry, model_backed: &[String]) -> bool {
    let reaches_a_model = [ToolCategory::Subagents, ToolCategory::Consultations]
        .iter()
        .any(|category| entry.category == category.name());
    !reaches_a_model && entry.name != "wake_session" && !model_backed.contains(&entry.name)
}

/// The category lines of this turn: the agent's, then each turn source's — the client's in
/// declaration order, then the agent's custom categories as snapshotted at turn start.
///
/// A built-in category with no tool available this turn is dropped, so an unattended prompt never
/// advertises an area it cannot use. Addon, MCP,
/// client and custom categories are not built-ins and are left alone.
pub fn turn_categories(
    base: &[CategorySummary],
    router: &ToolRouter,
    ctx: &ToolContext,
) -> Vec<CategorySummary> {
    let offered: BTreeSet<ToolCategory> = router
        .native_tools()
        .chain(router.addon_tools().map(|(_, tool)| tool))
        .filter(|tool| tool.available(ctx))
        .filter(|tool| !ctx.in_learning() || VizierTools::learning_may_call(&tool.tool_name()))
        .filter_map(|tool| tool.category())
        .collect();
    let mut categories: Vec<CategorySummary> = base
        .iter()
        .filter(|category| {
            match ToolCategory::ALL
                .iter()
                .find(|built_in| built_in.name() == category.name)
            {
                Some(built_in) => offered.contains(built_in),
                // A dream reaches no addon or MCP tool, so it lists none of their categories.
                None => !ctx.in_learning(),
            }
        })
        .cloned()
        .collect();
    for source in turn_source::sources() {
        for line in source.categories(router, ctx) {
            if !categories.iter().any(|category| category.name == line.name) {
                categories.push(line);
            }
        }
    }
    categories
}

/// Names for MCP tools (`(server, tool)` pairs), aligned with `mcp`. Native names are
/// reserved first, so an MCP tool can never take one; MCP tools are then named in
/// `(server, tool)` order and a taken name gets `_2`, `_3`, …, so the result does not
/// depend on the order servers connected in.
pub(crate) fn assign_names(native: &[&str], mcp: &[(&str, &str)]) -> Vec<String> {
    let mut taken: HashSet<String> = native.iter().map(|name| python_identifier(name)).collect();
    let mut order: Vec<usize> = (0..mcp.len()).collect();
    order.sort_by_key(|&i| mcp[i]);

    let mut names = vec![String::new(); mcp.len()];
    for i in order {
        let (server, tool) = mcp[i];
        let base = python_identifier(&format!("{server}_{tool}"));
        let mut name = base.clone();
        let mut n = 2;
        while !taken.insert(name.clone()) {
            name = format!("{base}_{n}");
            n += 1;
        }
        names[i] = name;
    }
    names
}

/// Built-in categories in declaration order, then one per addon and one per MCP server, each
/// sorted by name.
fn summarise_categories<'a>(
    present: impl IntoIterator<Item = ToolCategory>,
    addons: impl IntoIterator<Item = (&'a String, &'a String)>,
    servers: impl IntoIterator<Item = &'a String>,
    reserved: &[String],
) -> Vec<CategorySummary> {
    let present: BTreeSet<ToolCategory> = present.into_iter().collect();
    let mut addons: Vec<CategorySummary> = addons
        .into_iter()
        .map(|(name, description)| CategorySummary {
            name: name.clone(),
            description: description.clone(),
        })
        .collect();
    addons.sort_by(|a, b| a.name.cmp(&b.name));
    let mut mcp: Vec<CategorySummary> = servers
        .into_iter()
        .map(|server| CategorySummary {
            name: mcp_category_name(server, reserved),
            description: format!("Tools from the {server} MCP server"),
        })
        .collect();
    mcp.sort_by(|a, b| a.name.cmp(&b.name));

    present
        .into_iter()
        .map(|category| CategorySummary {
            name: category.name().into(),
            description: category.description().into(),
        })
        .chain(addons)
        .chain(mcp)
        .collect()
}

/// The agent's categories, from its registered tools, attached addons and configured MCP
/// servers — never live listings, so a server that is down keeps its line.
fn category_summaries(router: &ToolRouter) -> Vec<CategorySummary> {
    summarise_categories(
        router.native_tools().filter_map(|tool| tool.category()),
        router
            .addons
            .iter()
            .filter(|(_, addon)| !addon.toolset.tools.is_empty())
            .map(|(name, addon)| (name, &addon.description)),
        router.mcp.keys(),
        &router.reserved,
    )
}

impl ToolRouter {
    /// Native tools listed under their own category.
    fn native_tools(&self) -> impl Iterator<Item = &VizierToolDef> {
        self.default_toolset
            .tools
            .values()
            .chain(self.user_toolset.tools.values())
            .chain(self.integration_toolset.tools.values())
    }

    /// Addon tools, each with the addon id it is listed under.
    fn addon_tools(&self) -> impl Iterator<Item = (&String, &VizierToolDef)> {
        self.addons
            .iter()
            .flat_map(|(id, addon)| addon.toolset.tools.values().map(move |tool| (id, tool)))
    }

    /// A native or addon tool by its own name.
    fn get_native(&self, name: &str) -> Option<VizierToolDef> {
        self.native_tools()
            .chain(self.addon_tools().map(|(_, tool)| tool))
            .find(|tool| tool.tool_name() == name)
            .cloned()
    }

    /// Every script-callable function this turn is offered, sorted by category (system-prompt
    /// order) then name.
    ///
    /// A native or addon tool that says it is not available here is left out entirely, so an
    /// agent cannot call what it cannot use.
    /// MCP tools have no such say: a server either lists a tool or it does not.
    pub async fn catalogue(&self, ctx: &ToolContext) -> Vec<CatalogueEntry> {
        self.entries(Some(ctx)).await
    }

    /// Every function name the router offers anywhere, availability aside: what a custom tool's
    /// calls are checked against, and what `agent.{id}.tool_names` publishes.
    pub async fn all_names(&self) -> Vec<String> {
        self.entries(None).await.into_iter().map(|entry| entry.name).collect()
    }

    /// [`Self::all_names`] with the category each is listed under.
    pub async fn all_tools(&self) -> Vec<(String, String)> {
        self.entries(None)
            .await
            .into_iter()
            .map(|entry| (entry.name, entry.category))
            .collect()
    }

    /// The catalogue names of the native and addon tools whose results come from a model.
    pub fn model_backed_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .native_tools()
            .chain(self.addon_tools().map(|(_, tool)| tool))
            .filter(|tool| tool.model_backed())
            .map(|tool| python_identifier(&tool.tool_name()))
            .collect();
        names.sort();
        names
    }

    async fn entries(&self, ctx: Option<&ToolContext>) -> Vec<CatalogueEntry> {
        let offered = |tool: &&VizierToolDef| ctx.is_none_or(|ctx| tool.available(ctx));
        let mut entries: Vec<CatalogueEntry> = self
            .native_tools()
            .filter(offered)
            .filter_map(|tool| {
                Some(CatalogueEntry {
                    name: python_identifier(&tool.tool_name()),
                    category: tool.category()?.name().into(),
                    target: ToolTarget::Native(tool.tool_name()),
                    definition: flagged_definition(&***tool),
                    ends_turn: tool.ends_turn(),
                })
            })
            .collect();
        entries.extend(
            self.addon_tools()
                .filter(|(_, tool)| ctx.is_none_or(|ctx| tool.available(ctx)))
                .map(|(addon, tool)| CatalogueEntry {
                    name: python_identifier(&tool.tool_name()),
                    category: addon.clone(),
                    target: ToolTarget::Native(tool.tool_name()),
                    definition: flagged_definition(&***tool),
                    ends_turn: tool.ends_turn(),
                }),
        );

        // Concurrently, so one slow server costs one listing timeout, not one per server. A
        // server that can't list leaves its tools out of this turn and never fails it (#53).
        let listings = futures::future::join_all(
            self.mcp
                .iter()
                .map(|(key, server)| async move { (key.clone(), server.tools().await) }),
        )
        .await;
        let mcp: Vec<(String, ToolDefinition)> = listings
            .into_iter()
            .flat_map(|(key, tools)| tools.into_iter().map(move |tool| (key.clone(), tool)))
            .collect();

        let native: Vec<String> = self
            .native_tools()
            .chain(self.addon_tools().map(|(_, tool)| tool))
            .map(|tool| tool.tool_name())
            .collect();
        let native: Vec<&str> = native.iter().map(String::as_str).collect();
        let pairs: Vec<(&str, &str)> = mcp
            .iter()
            .map(|(server, tool)| (server.as_str(), tool.name.as_str()))
            .collect();
        let names = assign_names(&native, &pairs);

        entries.extend(
            mcp.into_iter()
                .zip(names)
                .map(|((server, definition), name)| CatalogueEntry {
                    name,
                    category: mcp_category_name(&server, &self.reserved),
                    target: ToolTarget::Mcp {
                        server,
                        tool: definition.name.clone(),
                    },
                    definition,
                    ends_turn: false,
                }),
        );

        // Built-ins in declaration order, then addons, then MCP servers.
        let rank = |entry: &CatalogueEntry| match entry.target {
            ToolTarget::Native(_) => ToolCategory::ALL
                .iter()
                .position(|category| category.name() == entry.category)
                .unwrap_or(ToolCategory::ALL.len()),
            ToolTarget::Mcp { .. } => ToolCategory::ALL.len() + 1,
            ToolTarget::Turn { .. } => ToolCategory::ALL.len() + 2,
        };
        entries
            .sort_by(|a, b| (rank(a), &a.category, &a.name).cmp(&(rank(b), &b.category, &b.name)));
        entries
    }

    pub async fn call(
        &self,
        function_name: String,
        params: String,
        ctx: &ToolContext,
    ) -> Result<VizierResponse> {
        let span = execute_tool_span(&function_name, None);
        if self
            .get_native(&function_name)
            .is_some_and(|tool| tool.ends_turn())
        {
            span.record("vizier.tool.ends_turn", true);
        }
        let recorded = params.clone();
        let result = self
            .dispatch(function_name, params, ctx)
            .instrument(span.clone())
            .await;
        record_tool_arguments(&span, &recorded, Some(&ctx.secret_redactor));
        record_tool_result(&span, &result, Some(&ctx.secret_redactor));
        result
    }

    async fn dispatch(
        &self,
        function_name: String,
        params: String,
        ctx: &ToolContext,
    ) -> Result<VizierResponse> {
        if let Some(tool) = self.get_native(&function_name) {
            let output = tool.tool_call(params.clone(), ctx).await?;
            return tool_output_to_response(&output);
        }

        let target = self
            .catalogue(ctx)
            .await
            .into_iter()
            .find(|entry| entry.name == function_name)
            .map(|entry| entry.target);

        match target {
            Some(ToolTarget::Native(tool)) => {
                let tool = self
                    .get_native(&tool)
                    .ok_or_else(|| VizierError(format!("{tool} does not exists")))?;
                let output = tool.tool_call(params, ctx).await?;
                tool_output_to_response(&output)
            }
            Some(ToolTarget::Mcp { server, tool }) => {
                self.mcp
                    .get(&server)
                    .ok_or(VizierError("mcp not found".into()))?
                    .call(tool, serde_json::from_str(&params)?)
                    .await
            }
            // Per-turn tools are dispatched by `RouterBridge`, which owns the turn's catalogue;
            // reaching one here means it was called outside a script.
            Some(ToolTarget::Turn { .. }) => Err(VizierError(format!(
                "{function_name} is only callable from a script in this turn"
            ))
            .into()),
            None => Err(VizierError(format!("{} not found", function_name)).into()),
        }
    }
}

impl VizierTools {
    /// The tools the model calls directly in `session`. Decided by the conversation alone, never
    /// by what started a turn, so the list stays the same cached prefix from turn to turn.
    pub async fn tools(&self, session: &VizierSession) -> Result<Vec<ToolDefinition>> {
        let mut defs: Vec<ToolDefinition> = self
            .sandbox_toolset
            .tools
            .values()
            .map(|tool| tool.tool_def())
            .filter(|def| def.name != react::NAME || react::offered(session))
            .collect();
        // Toolsets are HashMaps, whose iteration order changes across process restarts and agent
        // respawns; a stable order keeps the tool list a cacheable prompt prefix.
        defs.sort_by(|a, b| a.name.cmp(&b.name));

        Ok(defs)
    }

    pub async fn call(
        &self,
        function_name: String,
        params: String,
        ctx: &ToolContext,
    ) -> Result<VizierResponse> {
        let tool = self.sandbox_toolset.get_tool(function_name.clone()).map_err(|_| {
            VizierError(format!(
                "{function_name} is not called directly; call it from an execute_python script (see list_tool_functions)"
            ))
        })?;
        let output = tool.tool_call(params, ctx).await?;
        tool_output_to_response(&output)
    }

    const LEARNING_TOOL_NAMES: &'static [&'static str] = &[
        // Memory (9)
        "memory_read",
        "memory_write",
        "memory_edit",
        "memory_list",
        "memory_search",
        "memory_follow",
        "memory_graph",
        "memory_delete",
        "memory_delete_bundle",
        // Workspace (2)
        // Scheduler (6)
        "schedule_one_time_task",
        "schedule_cron_task",
        "list_task",
        "delete_task",
        // `is_non_user_channel` excludes `task__` from the sessions the dream cycle
        // reflects on, so these two are the only route by which a task's outcome reaches
        // memory at all. Paired with `list_task`, the cycle can walk from "what tasks do I
        // have" to "how have they been going".
        "list_task_runs",
        "get_task_run_detail",
        // Trigger runs: like task runs, the only route by which a trigger's outcome
        // reaches memory, since `trigger__` conversations are not reflected on.
        "list_trigger_runs",
        "get_trigger_run_detail",
        // Skills (5)
        "create_skill",
        "update_skill",
        "list_skills",
        "get_skill_details",
        "use_skill",
        // Time (4): read-only, and a dream's schedule and night boundaries are in local time.
        "current_time",
        "convert_time",
        "shift_time",
        "time_between",
        // Scratchpad (3): each dream stage is its own session, so its own scratchpad.
        "write_tmp",
        "append_tmp",
        "read_tmp",
        // Source-conversation files and the artifact promotion path (`specs/035-add-artifacts`
        // R16): a dream may read its sources and keep something valuable, but never update or
        // delete an artifact, send an attachment, load one into a session, or clear files.
        "list_session_files",
        "read_document_file",
        "read_image_file",
        "promote_artifact",
        "list_artifacts",
        // Custom tools: a dream may write and tidy them, never delete, switch
        // off or call one.
        "list_custom_tools",
        "get_custom_tool",
        "custom_tool_history",
        "diff_custom_tool",
        "create_custom_tool",
        "update_custom_tool",
        "rollback_custom_tool",
        "update_custom_tool_category",
    ];

    /// Whether the scripts of a dream or a reflection may call `name`: the learning toolset plus
    /// the journal reader. Applied
    /// to the script catalogue by [`turn_catalogue`] and to the category lines by
    /// [`turn_categories`]; a dream is offered the sandbox tools like any other turn.
    pub fn learning_may_call(name: &str) -> bool {
        name == "read_learning_journal" || Self::LEARNING_TOOL_NAMES.contains(&name)
    }
}

/// Everything about an agent's tools that is not an integration: built once per instance, and
/// expensive (the shell container, STT/TTS clients, the indexer). Integration changes compose a
/// new [`VizierTools`] over it without rebuilding it.
pub struct BaseTools {
    pub default_toolset: VizierToolSet,
    pub user_toolset: VizierToolSet,
    limits: crate::sandbox::SandboxLimits,
    timeout: String,
    reserved: Arc<Vec<String>>,
    /// Where `execute_python` sends a detached script. `None` in tests of the
    /// integration layer, which never detach.
    detached: Option<crate::agents::detached::DetachedScripts>,
    react: react::ReactToMessage,
}

impl BaseTools {
    pub async fn new(
        agent_id: AgentId,
        deps: VizierDependencies,
        agent_config: &crate::schema::AgentConfig,
        indexer: Option<crate::indexer::VizierIndexer>,
        stt: Option<Arc<crate::stt::VizierStt>>,
        tts: Option<Arc<crate::tts::VizierTts>>,
        image_gen: Option<Arc<crate::image_generation::VizierImageGen>>,
    ) -> Result<Self> {
        let workspace = deps.config.workspace.clone();
        let agent_workspace_path = agent_workspace(&workspace, &agent_id);
        let agent_workspace = agent_workspace_path.to_string_lossy().to_string();

        let mut default_toolset = VizierToolSet::new();
        let mut user_toolset = VizierToolSet::new();

        default_toolset = default_toolset
            .tool(ScheduleOneTimeTask {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
            })
            .tool(ScheduleCronTask {
                agent_id: agent_id.clone(),
                db: deps.storage.clone(),
            })
            .tool(ListTask {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
            })
            .tool(DeleteTask {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
            })
            .tool(GetTaskDetail {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
            })
            .tool(ListTaskRuns {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
            })
            .tool(GetTaskRunDetail {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
            })
            // Offered in a dream's scripts only (`available`).
            .tool(ReadLearningJournal {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
            })
            // Workspaces: wake agents by mention inside one, and reach one from anywhere.
            // Subagents: the six management tools for the main agent, and
            // `ask_main_agent` for a worker; `available` decides which a turn sees.
            .tool(SpawnSubagentsTool::new(deps.clone()))
            .tool(WaitSubagentsTool::new(deps.clone()))
            .tool(ReplySubagentTool::new(deps.clone()))
            .tool(StopSubagentTool::new(deps.clone()))
            .tool(ListSubagentsTool::new(deps.clone()))
            .tool(GetSubagentTool::new(deps.clone()))
            .tool(AskMainAgentTool::new(deps.clone()))
            // Consultations: consult a real agent the person may use; the consulted
            // side asks back. `available` decides which a turn sees.
            .tool(ConsultAgentTool::new(deps.clone()))
            .tool(WaitConsultationsTool::new(deps.clone()))
            .tool(ReplyConsultationTool::new(deps.clone()))
            .tool(StopConsultationTool::new(deps.clone()))
            .tool(ListConsultationsTool::new(deps.clone()))
            .tool(GetConsultationTool::new(deps.clone()))
            .tool(ListConsultableAgentsTool::new(deps.clone()))
            .tool(AskConsultingAgentTool::new(deps.clone()))
            .tool(ListDetachedScripts { storage: deps.storage.clone() })
            .tool(GetDetachedScript { storage: deps.storage.clone() })
            .tool(CancelDetachedScript {
                storage: deps.storage.clone(),
                scripts: deps.detached.clone(),
            })
            .tool(CreateSkill::new(
                agent_id.clone(),
                deps.clone(),
                indexer.clone(),
            ))
            .tool(UpdateSkill::new(
                agent_id.clone(),
                deps.clone(),
                indexer.clone(),
            ))
            .tool(DeleteSkill::new(
                agent_id.clone(),
                deps.clone(),
                indexer.clone(),
            ))
            .tool(ListSkills::new(agent_id.clone(), deps.clone()))
            .tool(GetSkillDetails::new(agent_id.clone(), deps.clone()))
            .tool(UseSkill::new(agent_id.clone(), deps.clone()))
            .tool(ReadSkillResource::new(Some(agent_id.clone()), deps.clone()))
            .tool(ExecuteSkillResource::new(
                Some(agent_id.clone()),
                deps.clone(),
            ))
            .tool(ListSessionFiles {
                storage: deps.storage.clone(),
            })
            .tool(ReadDocumentFile {
                storage: deps.storage.clone(),
                file_manager: deps.file_manager.clone(),
            })
            .tool(ReadImageFile {
                storage: deps.storage.clone(),
                file_manager: deps.file_manager.clone(),
                vision: build_read_image_vision(&agent_id, &deps, agent_config).await,
            })
            .tool(SendAttachment {
                storage: deps.storage.clone(),
            })
            .tool(SendSessionFile {
                storage: deps.storage.clone(),
            })
            .tool(GetSessionFilePath {
                storage: deps.storage.clone(),
                file_manager: deps.file_manager.clone(),
            })
            .tool(artifacts::PromoteArtifact {
                artifacts: deps.artifacts.clone(),
            })
            .tool(artifacts::UpdateArtifact {
                artifacts: deps.artifacts.clone(),
            })
            .tool(artifacts::ListArtifacts {
                artifacts: deps.artifacts.clone(),
            })
            .tool(artifacts::DeleteArtifact {
                artifacts: deps.artifacts.clone(),
            })
            .tool(artifacts::LoadArtifactAsSessionFile {
                artifacts: deps.artifacts.clone(),
                storage: deps.storage.clone(),
                file_manager: deps.file_manager.clone(),
            })
            .tool(LoadPathAsSessionFile {
                storage: deps.storage.clone(),
                file_manager: deps.file_manager.clone(),
            })
            .tool(triggers::NothingToReport { storage: deps.storage.clone() })
            .tool(triggers::ListTriggerKinds { deps: deps.clone() })
            .tool(triggers::ListTriggers { deps: deps.clone() })
            .tool(triggers::CreateTrigger { deps: deps.clone() })
            .tool(triggers::UpdateTrigger { deps: deps.clone() })
            .tool(triggers::DeleteTrigger { deps: deps.clone() })
            .tool(triggers::TestTrigger { deps: deps.clone() })
            .tool(triggers::ListTriggerRuns { deps: deps.clone() })
            .tool(triggers::GetTriggerRunDetail { deps: deps.clone() })
            .tool(CurrentTime)
            .tool(ConvertTime)
            .tool(ShiftTime)
            .tool(TimeBetween)
            .tool(WriteTmp {
                storage: deps.storage.clone(),
            })
            .tool(AppendTmp {
                storage: deps.storage.clone(),
            })
            .tool(ReadTmp {
                storage: deps.storage.clone(),
            })
            // Pruned tool outputs read back: any conversation can have them; never
            // the dream cycle, which is not pruned.
            .tool(RecallHistory {
                storage: deps.storage.clone(),
            })
            // The agent's own custom tools: authoring is always available; the
            // tools themselves come from the per-turn custom source.
            .tool(custom_tools::CreateCustomTool::new(deps.custom_tools.clone()))
            .tool(custom_tools::UpdateCustomTool::new(deps.custom_tools.clone()))
            .tool(custom_tools::ListCustomTools::new(deps.custom_tools.clone()))
            .tool(custom_tools::GetCustomTool::new(deps.custom_tools.clone()))
            .tool(custom_tools::CustomToolHistory::new(deps.custom_tools.clone()))
            .tool(custom_tools::DiffCustomTool::new(deps.custom_tools.clone()))
            .tool(custom_tools::RollbackCustomTool::new(deps.custom_tools.clone()))
            .tool(custom_tools::DeleteCustomTool::new(deps.custom_tools.clone()))
            .tool(custom_tools::SetCustomToolEnabled::new(deps.custom_tools.clone()))
            .tool(custom_tools::UpdateCustomToolCategory::new(deps.custom_tools.clone()))
            // The agent's own credentials: always available, never
            // to the dream cycle, because a dream turn is unattended.
            .tool(SetSecret {
                deps: deps.clone(),
                agent_id: agent_id.clone(),
            })
            .tool(GetSecret {
                storage: deps.storage.clone(),
                agent_id: agent_id.clone(),
            })
            // Asking the person: always registered, offered
            // only in a turn somebody can answer — `available` decides, so an unattended prompt
            // never lists it.
            .tool(crate::questions::tool_question::AskQuestion::new(
                deps.storage.clone(),
                deps.transport.clone(),
                deps.questions.clone(),
            ))
            .tool(crate::questions::tool_sensitive::AskSensitiveInput::new(
                deps.storage.clone(),
                deps.transport.clone(),
            ))
            // Interactive pages: always registered, offered only in WebUI conversations by
            // `available`, so other prompts never list the `ui` category.
            .tool(ui_pages::UiRender::new(
                deps.ui_pages.clone(),
                deps.storage.clone(),
                deps.transport.clone(),
            ))
            .tool(ui_kit::UiDescribeElements)
            .tool(ui_kit::UiExamples)
            // The session tools: the agent's own conversations, and a turn in one
            // of them. Always registered; offered only where a person's access can be
            // decided, by their own `available`.
            .tool(sessions::ListSessions {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
            })
            .tool(sessions::WakeSession {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
                transport: deps.transport.clone(),
            });

        user_toolset = user_toolset
            .tool(SendWebuiMessage {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
                transport: deps.transport.clone(),
                notifications: deps.notifications.clone(),
            })
            .tool(CreateWebuiConversation {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
                transport: deps.transport.clone(),
            })
            .tool(ListWebuiTopics {
                agent_id: agent_id.clone(),
                storage: deps.storage.clone(),
            });

        // Shell and HTTP come from their addons, so they are contributed by the
        // integration layer rather than read from the agent's own config.

        if let Some(idx) = indexer.clone() {
            let (
                search_memory,
                write_memory,
                edit_memory,
                list_memory,
                read_memory,
                follow_memory,
                graph_memory,
                delete_memory,
                delete_memory_bundle,
            ) = init_vector_memory(
                agent_id.clone(),
                deps.storage.clone(),
                deps.file_manager.clone(),
                idx,
                RecallSettings {
                    chunking: agent_config.chunking.clone(),
                    limits: agent_config.limits.clone(),
                    search_limit: 10,
                    search_threshold: SEARCH_THRESHOLD,
                    per_document: agent_config.auto_context.per_document,
                },
            )?;

            default_toolset = default_toolset
                .tool(search_memory)
                .tool(write_memory)
                .tool(edit_memory)
                .tool(list_memory)
                .tool(read_memory)
                .tool(follow_memory)
                .tool(graph_memory)
                .tool(delete_memory)
                .tool(delete_memory_bundle);
        }

        if let Some(tts) = tts {
            let voice = agent_config
                .tools
                .tts
                .settings
                .voice
                .clone()
                .unwrap_or_else(|| {
                    agent_config
                        .tools
                        .tts
                        .settings
                        .provider
                        .default_voice()
                        .into()
                });
            let speed = agent_config.tools.tts.settings.speed.unwrap_or(1.0);
            user_toolset = user_toolset.tool(TtsGenerate {
                tts,
                storage: deps.storage.clone(),
                file_manager: deps.file_manager.clone(),
                voice,
                speed,
            });
        }

        if let Some(stt) = stt {
            let language = agent_config.tools.stt.settings.language.clone();
            user_toolset = user_toolset.tool(SttTranscribe {
                stt,
                storage: deps.storage.clone(),
                file_manager: deps.file_manager.clone(),
                language,
            });
        }

        if let Some(image_gen) = image_gen {
            let default_size = agent_config.tools.image_gen.settings.size.clone();
            user_toolset = user_toolset.tool(ImageGenerate {
                image_gen,
                storage: deps.storage.clone(),
                file_manager: deps.file_manager.clone(),
                default_size,
            });
        }

        let limits = crate::sandbox::SandboxLimits {
            timeout: *agent_config.tools.timeout,
            tools_enabled: true,
        };

        Ok(Self {
            default_toolset,
            user_toolset,
            limits,
            timeout: agent_config.tools.timeout.to_string(),
            reserved: Arc::new(deps.integration_kinds.addon_ids()),
            detached: Some(deps.detached.clone()),
            react: react::ReactToMessage {
                agent_name: agent_config.name.clone(),
                storage: deps.storage.clone(),
                transport: deps.transport.clone(),
            },
        })
    }
}

/// Test helpers shared outside the tools module.
#[cfg(test)]
pub(crate) mod tests_support {
    use std::sync::Arc;

    use super::ToolContext;
    use crate::schema::VizierSession;

    /// A plain turn's context on `session`: depth 0, nothing attached, no client.
    pub(crate) fn context(session: VizierSession) -> ToolContext {
        ToolContext {
            handoff: Default::default(),
            direct_message: None,
            session,
            pending_attachments: Default::default(),
            hooks: None,
            background_depth: 0,
            subagent_depth: 0,
            consultation_chain: vec![],
            deadline: None,
            loaded_images: Default::default(),
            client: None,
            questions: crate::questions::QuestionsHandle::new(Default::default()),
            interactive: false,
            asker: Default::default(),
            run_choice: None,
            reactions: Default::default(),
            dream_sources: vec![],
            secret_redactor: Arc::new(crate::secrets::SecretRedactor::default()),
            detached: false,
            parent_detached_id: None,
            custom: Default::default(),
        }
    }
}

/// An `execute_python` over `router`, for tests outside the tools module.
#[cfg(test)]
pub(crate) fn python_for_tests(
    router: ToolRouter,
    limits: crate::sandbox::SandboxLimits,
    detached: Option<crate::agents::detached::DetachedScripts>,
) -> python::ExecutePython {
    python::ExecutePython::new(router, limits, "5s").with_detached(detached)
}

#[cfg(test)]
impl BaseTools {
    /// No tools at all, for tests of the integration layer.
    pub fn empty_for_tests(reserved: Vec<String>) -> Self {
        Self {
            default_toolset: VizierToolSet::new(),
            user_toolset: VizierToolSet::new(),
            limits: crate::sandbox::SandboxLimits {
                timeout: std::time::Duration::from_secs(30),
                tools_enabled: true,
            },
            timeout: "30s".into(),
            reserved: Arc::new(reserved),
            detached: None,
            react: react::ReactToMessage::for_tests(),
        }
    }
}

/// The agent's tools: `base` plus the integration layer, with the sandbox tools and the
/// category list built over the result. Cheap (`Arc` clones and one category pass), so an
/// integration change composes a new snapshot instead of restarting the agent.
pub fn compose(
    base: &BaseTools,
    integrations: Arc<crate::integrations::IntegrationTools>,
) -> VizierTools {
    let mut integration_toolset = integrations.native.clone();
    integration_toolset
        .tools
        .extend(integrations.self_management.tools.clone());
    let router = ToolRouter {
        default_toolset: base.default_toolset.clone(),
        user_toolset: base.user_toolset.clone(),
        integration_toolset,
        addons: integrations.addons.clone(),
        mcp: integrations.mcp.clone(),
        reserved: base.reserved.clone(),
    };
    let categories = category_summaries(&router);

    let sandbox_toolset = VizierToolSet::new()
        .tool(ThinkTool)
        .tool(base.react.clone())
        .tool(
            ExecutePython::new(router.clone(), base.limits, &base.timeout)
                .with_detached(base.detached.clone()),
        )
        .tool(ListToolFunctions::new(router.clone(), categories.clone()))
        .tool(DescribeToolFunction::new(router.clone()));

    VizierTools {
        router,
        sandbox_toolset,
        categories,
        integrations,
    }
}

async fn build_read_image_vision(
    agent_id: &AgentId,
    deps: &VizierDependencies,
    agent_config: &crate::schema::AgentConfig,
) -> Option<crate::agents::agent::model::VizierModel> {
    if !agent_config.tools.read_image.enabled {
        return None;
    }

    let provider = agent_config.tools.read_image.settings.provider.clone();
    let model = agent_config.tools.read_image.settings.model.clone();

    let (provider, model) = match (provider, model) {
        (Some(p), Some(m)) if !m.trim().is_empty() => (p, m),
        // FR-033: no vision model of its own, so images go to the main model as
        // attachments. `llm::prepare` replaces them with a note for a model that can't see
        // images, and agent health warns about that case.
        _ => return None,
    };

    match crate::agents::agent::model::VizierModel::for_choice(
        agent_id,
        deps,
        agent_config,
        crate::schema::RunChoice { provider: provider.clone(), model: model.clone(), effort: None },
        crate::agents::agent::model::ForWhom::Owner,
    )
    .await
    {
        Ok(v) => Some(v),
        Err(e) => {
            tracing::error!(
                "failed to build read_image vision model for agent {} ({:?}:{}): {}",
                agent_config.name,
                provider,
                model,
                e
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::tools::{
        artifacts::{
            DeleteArtifact, ListArtifacts, LoadArtifactAsSessionFile, PromoteArtifact, UpdateArtifact,
        },
        brave_search::{BraveSearch, NewsOnlySearch, WebOnlySearch},
        
        vector_memory::{
            MemoryDelete, MemoryDeleteBundle, MemoryEdit, MemoryFollow, MemoryGraphTool,
            MemoryList, MemoryRead, MemorySearch, MemoryWrite,
        },
    };

    #[cfg(feature = "addon-searxng")]
    use crate::agents::tools::searxng::{NewsSearch, SearxngSearch, WebSearch};
    #[cfg(feature = "addon-documents")]
    use crate::agents::tools::office::{
        OfficeDocxRead, OfficeDocxWrite, OfficePdfRead, OfficePdfRenderPage,
        OfficePdfWriteFromDocx, OfficePdfWriteFromHtml, OfficeXlsxRead, OfficeXlsxReadCsv,
        OfficeXlsxWrite,
    };
    #[cfg(feature = "channel-discord")]
    use crate::agents::tools::discord::{
        GetDiscordChannelInfo, GetDiscordGuildInfo, GetDiscordMemberInfo, GetDiscordMessage,
        ReactDiscordMessage, SendDiscordMessage,
    };
    #[cfg(feature = "channel-telegram")]
    use crate::agents::tools::telegram::{
        GetTelegramMessage, ReactTelegramMessage, SendTelegramMessage,
    };

    fn entry<T: VizierTool>() -> (String, Option<ToolCategory>) {
        (T::name(), T::category())
    }

    /// data-model.md's tool → category table, read off the tools themselves.
    fn every_tool() -> Vec<(String, Option<ToolCategory>)> {
        vec![
            entry::<MemorySearch>(),
            entry::<MemoryRead>(),
            entry::<MemoryWrite>(),
            entry::<MemoryEdit>(),
            entry::<MemoryList>(),
            entry::<MemoryFollow>(),
            entry::<MemoryGraphTool>(),
            entry::<MemoryDelete>(),
            entry::<MemoryDeleteBundle>(),
            entry::<ScheduleOneTimeTask>(),
            entry::<ScheduleCronTask>(),
            entry::<ListTask>(),
            entry::<GetTaskDetail>(),
            entry::<DeleteTask>(),
            entry::<ListTaskRuns>(),
            entry::<GetTaskRunDetail>(),
            entry::<SpawnSubagentsTool>(),
            entry::<WaitSubagentsTool>(),
            entry::<ReplySubagentTool>(),
            entry::<StopSubagentTool>(),
            entry::<ListSubagentsTool>(),
            entry::<GetSubagentTool>(),
            entry::<AskMainAgentTool>(),
            entry::<ConsultAgentTool>(),
            entry::<WaitConsultationsTool>(),
            entry::<ReplyConsultationTool>(),
            entry::<StopConsultationTool>(),
            entry::<ListConsultationsTool>(),
            entry::<GetConsultationTool>(),
            entry::<ListConsultableAgentsTool>(),
            entry::<AskConsultingAgentTool>(),
            entry::<ListDetachedScripts>(),
            entry::<GetDetachedScript>(),
            entry::<CancelDetachedScript>(),
            entry::<CreateSkill>(),
            entry::<UpdateSkill>(),
            entry::<DeleteSkill>(),
            entry::<ListSkills>(),
            entry::<GetSkillDetails>(),
            entry::<UseSkill>(),
            entry::<ReadSkillResource>(),
            entry::<ExecuteSkillResource>(),
            entry::<ListSessionFiles>(),
            entry::<ReadDocumentFile>(),
            entry::<ReadImageFile>(),
            entry::<SendAttachment>(),
            entry::<SendSessionFile>(),
            entry::<GetSessionFilePath>(),
            entry::<LoadPathAsSessionFile>(),
            entry::<PromoteArtifact>(),
            entry::<UpdateArtifact>(),
            entry::<ListArtifacts>(),
            entry::<DeleteArtifact>(),
            entry::<LoadArtifactAsSessionFile>(),
            entry::<triggers::NothingToReport>(),
            entry::<triggers::ListTriggerKinds>(),
            entry::<triggers::ListTriggers>(),
            entry::<triggers::CreateTrigger>(),
            entry::<triggers::UpdateTrigger>(),
            entry::<triggers::DeleteTrigger>(),
            entry::<triggers::TestTrigger>(),
            entry::<triggers::ListTriggerRuns>(),
            entry::<triggers::GetTriggerRunDetail>(),
            entry::<CurrentTime>(),
            entry::<ConvertTime>(),
            entry::<ShiftTime>(),
            entry::<TimeBetween>(),
            entry::<WriteTmp>(),
            entry::<AppendTmp>(),
            entry::<ReadTmp>(),
            entry::<RecallHistory>(),
            entry::<custom_tools::CreateCustomTool>(),
            entry::<custom_tools::UpdateCustomTool>(),
            entry::<custom_tools::ListCustomTools>(),
            entry::<custom_tools::GetCustomTool>(),
            entry::<custom_tools::CustomToolHistory>(),
            entry::<custom_tools::DiffCustomTool>(),
            entry::<custom_tools::RollbackCustomTool>(),
            entry::<custom_tools::DeleteCustomTool>(),
            entry::<custom_tools::SetCustomToolEnabled>(),
            entry::<custom_tools::UpdateCustomToolCategory>(),
            entry::<BraveSearch<WebOnlySearch>>(),
            entry::<BraveSearch<NewsOnlySearch>>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::ListOptions>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::CreateAgent>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::ListAgents>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::GetAgent>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::UpdateAgent>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::RequestDeletion>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::ConfirmDeletion>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::ListAgentIntegrations>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::AddIntegration>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::ChangeIntegration>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::RemoveIntegration>(),
            #[cfg(feature = "addon-metavizier")]
            entry::<metavizier::ConnectAgentGlobalServer>(),
            #[cfg(feature = "addon-searxng")]
            entry::<SearxngSearch<WebSearch>>(),
            #[cfg(feature = "addon-searxng")]
            entry::<SearxngSearch<NewsSearch>>(),
            #[cfg(feature = "addon-documents")]
            entry::<OfficeDocxRead>(),
            #[cfg(feature = "addon-documents")]
            entry::<OfficeXlsxRead>(),
            #[cfg(feature = "addon-documents")]
            entry::<OfficeXlsxReadCsv>(),
            #[cfg(feature = "addon-documents")]
            entry::<OfficeDocxWrite>(),
            #[cfg(feature = "addon-documents")]
            entry::<OfficeXlsxWrite>(),
            #[cfg(feature = "addon-documents")]
            entry::<OfficePdfRead>(),
            #[cfg(feature = "addon-documents")]
            entry::<OfficePdfRenderPage>(),
            #[cfg(feature = "addon-documents")]
            entry::<OfficePdfWriteFromHtml>(),
            #[cfg(feature = "addon-documents")]
            entry::<OfficePdfWriteFromDocx>(),
            entry::<FetchWebpage>(),
            entry::<HttpClient>(),
            entry::<TtsGenerate>(),
            entry::<SttTranscribe>(),
            entry::<ImageGenerate>(),
            #[cfg(feature = "channel-discord")]
            entry::<SendDiscordMessage>(),
            #[cfg(feature = "channel-discord")]
            entry::<ReactDiscordMessage>(),
            #[cfg(feature = "channel-discord")]
            entry::<GetDiscordMessage>(),
            #[cfg(feature = "channel-discord")]
            entry::<GetDiscordGuildInfo>(),
            #[cfg(feature = "channel-discord")]
            entry::<GetDiscordChannelInfo>(),
            #[cfg(feature = "channel-discord")]
            entry::<GetDiscordMemberInfo>(),
            #[cfg(feature = "channel-telegram")]
            entry::<SendTelegramMessage>(),
            #[cfg(feature = "channel-telegram")]
            entry::<ReactTelegramMessage>(),
            #[cfg(feature = "channel-telegram")]
            entry::<GetTelegramMessage>(),
            entry::<SendWebuiMessage>(),
            entry::<CreateWebuiConversation>(),
            entry::<ListWebuiTopics>(),
            entry::<sessions::ListSessions>(),
            entry::<sessions::WakeSession>(),
            entry::<ShellExec>(),
            entry::<self_integrations::ListIntegrationKinds>(),
            entry::<self_integrations::ListIntegrations>(),
            entry::<self_integrations::CreateIntegration>(),
            entry::<self_integrations::UpdateIntegration>(),
            entry::<self_integrations::DeleteIntegration>(),
            entry::<self_integrations::ConnectGlobalServer>(),
            entry::<SetSecret>(),
            entry::<GetSecret>(),
            entry::<crate::questions::tool_question::AskQuestion>(),
            entry::<crate::questions::tool_sensitive::AskSensitiveInput>(),
            entry::<ui_pages::UiRender>(),
            entry::<ui_kit::UiDescribeElements>(),
            entry::<ui_kit::UiExamples>(),
            entry::<ThinkTool>(),
            entry::<ExecutePython>(),
            entry::<ListToolFunctions>(),
            entry::<DescribeToolFunction>(),
            entry::<ReadLearningJournal>(),
        ]
    }

    #[cfg(all(feature = "channel-discord", feature = "channel-telegram", feature = "addon-documents"))]
    #[test]
    fn every_tool_is_in_its_category() {
        use ToolCategory::*;
        const EXPECTED: &[(&str, ToolCategory)] = &[
            ("memory_search", Memory),
            ("memory_read", Memory),
            ("memory_write", Memory),
            ("memory_edit", Memory),
            ("memory_list", Memory),
            ("memory_follow", Memory),
            ("memory_graph", Memory),
            ("memory_delete", Memory),
            ("memory_delete_bundle", Memory),
            ("read_learning_journal", Memory),
            ("schedule_one_time_task", Scheduling),
            ("schedule_cron_task", Scheduling),
            ("list_task", Scheduling),
            ("get_task_detail", Scheduling),
            ("delete_task", Scheduling),
            ("list_task_runs", Scheduling),
            ("get_task_run_detail", Scheduling),
            ("spawn_subagents", Subagents),
            ("wait_subagents", Subagents),
            ("reply_subagent", Subagents),
            ("stop_subagent", Subagents),
            ("list_subagents", Subagents),
            ("get_subagent", Subagents),
            ("ask_main_agent", Subagents),
            ("consult_agent", Consultations),
            ("wait_consultations", Consultations),
            ("reply_consultation", Consultations),
            ("stop_consultation", Consultations),
            ("list_consultations", Consultations),
            ("get_consultation", Consultations),
            ("list_consultable_agents", Consultations),
            ("ask_consulting_agent", Consultations),
            ("list_detached_scripts", Agents),
            ("get_detached_script", Agents),
            ("cancel_detached_script", Agents),
            ("create_skill", Skills),
            ("update_skill", Skills),
            ("delete_skill", Skills),
            ("list_skills", Skills),
            ("get_skill_details", Skills),
            ("use_skill", Skills),
            ("read_skill_resource", Skills),
            ("execute_skill_resource", Skills),
            ("list_session_files", Files),
            ("read_document_file", Files),
            ("read_image_file", Files),
            ("send_attachment", Files),
            ("send_session_file", Files),
            ("get_session_file_path", Files),
            ("load_path_as_session_file", Files),
            ("promote_artifact", Files),
            ("update_artifact", Files),
            ("list_artifacts", Files),
            ("delete_artifact", Files),
            ("load_artifact_as_session_file", Files),
            ("nothing_to_report", Triggers),
            ("list_trigger_kinds", Triggers),
            ("list_triggers", Triggers),
            ("create_trigger", Triggers),
            ("update_trigger", Triggers),
            ("delete_trigger", Triggers),
            ("test_trigger", Triggers),
            ("list_trigger_runs", Triggers),
            ("get_trigger_run_detail", Triggers),
            ("current_time", Time),
            ("convert_time", Time),
            ("shift_time", Time),
            ("time_between", Time),
            ("write_tmp", Scratchpad),
            ("append_tmp", Scratchpad),
            ("read_tmp", Scratchpad),
            ("recall_history", History),
            ("create_custom_tool", CustomTools),
            ("update_custom_tool", CustomTools),
            ("list_custom_tools", CustomTools),
            ("get_custom_tool", CustomTools),
            ("custom_tool_history", CustomTools),
            ("diff_custom_tool", CustomTools),
            ("rollback_custom_tool", CustomTools),
            ("delete_custom_tool", CustomTools),
            ("set_custom_tool_enabled", CustomTools),
            ("update_custom_tool_category", CustomTools),
            ("fetch", Web),
            ("http_client", Web),
            ("tts_generate", Audio),
            ("stt_transcribe", Audio),
            ("image_generate", Media),
            #[cfg(feature = "channel-discord")]
            ("discord_send_message", Discord),
            #[cfg(feature = "channel-discord")]
            ("discord_react_message", Discord),
            #[cfg(feature = "channel-discord")]
            ("discord_get_message_by_id", Discord),
            #[cfg(feature = "channel-discord")]
            ("discord_get_guild_info", Discord),
            #[cfg(feature = "channel-discord")]
            ("discord_get_channel_info", Discord),
            #[cfg(feature = "channel-discord")]
            ("discord_get_member_info", Discord),
            #[cfg(feature = "channel-telegram")]
            ("telegram_send_message", Telegram),
            #[cfg(feature = "channel-telegram")]
            ("telegram_react_message", Telegram),
            #[cfg(feature = "channel-telegram")]
            ("telegram_get_message_by_id", Telegram),
            ("webui_send_message", Webui),
            ("webui_create_conversation", Webui),
            ("webui_list_topics", Webui),
            ("list_sessions", Sessions),
            ("wake_session", Sessions),
            ("shell_exec", Shell),
            ("list_integration_kinds", Integrations),
            ("list_integrations", Integrations),
            ("create_integration", Integrations),
            ("update_integration", Integrations),
            ("delete_integration", Integrations),
            ("connect_global_server", Integrations),
            ("set_secret", Secrets),
            ("get_secret", Secrets),
            // Beside `set_secret`/`get_secret`: the value goes to a script.
            ("ask_sensitive_input", Secrets),
            ("ask_question", Questions),
            ("ui_render", Ui),
            ("ui_describe_elements", Ui),
            ("ui_examples", Ui),
        ];
        // Listed under their addon's id rather than a built-in category.
        const ADDON: &[(&str, &str)] = &[
            ("brave_search_web", "brave_search"),
            ("brave_search_news", "brave_search"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_list_options", "metavizier"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_create_agent", "metavizier"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_list_agents", "metavizier"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_get_agent", "metavizier"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_update_agent", "metavizier"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_request_deletion", "metavizier"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_confirm_deletion", "metavizier"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_list_integrations", "metavizier"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_add_integration", "metavizier"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_update_integration", "metavizier"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_remove_integration", "metavizier"),
            #[cfg(feature = "addon-metavizier")]
            ("metavizier_connect_global_server", "metavizier"),
            #[cfg(feature = "addon-searxng")]
            ("searxng_search_web", "searxng"),
            #[cfg(feature = "addon-searxng")]
            ("searxng_search_news", "searxng"),
            #[cfg(feature = "addon-documents")]
            ("office_docx_read_as_md", "office"),
            #[cfg(feature = "addon-documents")]
            ("office_xlsx_read_as_cells", "office"),
            #[cfg(feature = "addon-documents")]
            ("office_xlsx_read_as_csv", "office"),
            #[cfg(feature = "addon-documents")]
            ("office_docx_write_from_md", "office"),
            #[cfg(feature = "addon-documents")]
            ("office_xlsx_write_from_sheets", "office"),
            #[cfg(feature = "addon-documents")]
            ("office_pdf_read_as_md", "office"),
            #[cfg(feature = "addon-documents")]
            ("office_pdf_render_page_as_png", "office"),
            #[cfg(feature = "addon-documents")]
            ("office_pdf_write_from_html", "office"),
            #[cfg(feature = "addon-documents")]
            ("office_pdf_write_from_docx", "office"),
        ];
        const UNCATEGORISED: &[&str] = &[
            "brave_search_web",
            "brave_search_news",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_list_options",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_create_agent",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_list_agents",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_get_agent",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_update_agent",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_request_deletion",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_confirm_deletion",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_list_integrations",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_add_integration",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_update_integration",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_remove_integration",
            #[cfg(feature = "addon-metavizier")]
            "metavizier_connect_global_server",
            #[cfg(feature = "addon-searxng")]
            "searxng_search_web",
            #[cfg(feature = "addon-searxng")]
            "searxng_search_news",
            #[cfg(feature = "addon-documents")]
            "office_docx_read_as_md",
            #[cfg(feature = "addon-documents")]
            "office_xlsx_read_as_cells",
            #[cfg(feature = "addon-documents")]
            "office_xlsx_read_as_csv",
            #[cfg(feature = "addon-documents")]
            "office_docx_write_from_md",
            #[cfg(feature = "addon-documents")]
            "office_xlsx_write_from_sheets",
            #[cfg(feature = "addon-documents")]
            "office_pdf_read_as_md",
            #[cfg(feature = "addon-documents")]
            "office_pdf_render_page_as_png",
            #[cfg(feature = "addon-documents")]
            "office_pdf_write_from_html",
            #[cfg(feature = "addon-documents")]
            "office_pdf_write_from_docx",
            "think",
            "execute_python",
            "list_tool_functions",
            "describe_tool_function",
        ];

        let tools = every_tool();
        let categorised: Vec<(&str, ToolCategory)> = tools
            .iter()
            .filter_map(|(name, category)| Some((name.as_str(), (*category)?)))
            .collect();
        let mut expected = EXPECTED.to_vec();
        let mut actual = categorised.clone();
        expected.sort();
        actual.sort();
        assert_eq!(actual, expected);

        let mut uncategorised: Vec<&str> = tools
            .iter()
            .filter(|(_, category)| category.is_none())
            .map(|(name, _)| name.as_str())
            .collect();
        let mut expected_none = UNCATEGORISED.to_vec();
        uncategorised.sort();
        expected_none.sort();
        assert_eq!(uncategorised, expected_none);

        for category in ToolCategory::ALL {
            // `coding` keeps its place in the order but has no tools: projects were removed.
            if category == Coding {
                continue;
            }
            // `workspaces` keeps its place in the order but has no tools: Workspaces were removed,
            // and a category with no tools is never listed.
            if category == Workspaces {
                continue;
            }
            assert!(
                EXPECTED.iter().any(|(_, c)| *c == category),
                "{category:?} has no tool"
            );
        }

        for (name, addon) in ADDON {
            assert!(
                name.starts_with(&format!("{addon}_")),
                "{name} is not namespaced"
            );
            assert!(tools.iter().any(|(n, c)| n == name && c.is_none()));
        }
    }

    #[test]
    fn retired_names_point_at_what_replaced_them() {
        // Spec 059: both fan-out names point at the worker tools, never at a retired name.
        for name in ["paralel_subtasks", "parallel_subagents"] {
            let hint = retired_hint(name).unwrap_or_else(|| panic!("{name} has a hint"));
            assert!(hint.contains("spawn_subagents") && hint.contains("wait_subagents"), "{hint}");
        }
        for (_, hint) in RETIRED_TOOL_NAMES {
            for (retired, _) in RETIRED_TOOL_NAMES {
                let told_to_call = format!("call {retired}");
                let told_to_use = format!("use {retired}");
                assert!(
                    !hint.contains(&told_to_call) && !hint.contains(&told_to_use),
                    "{hint} sends the agent to the retired {retired}"
                );
            }
        }
        // Spec 063: the generative UI client tools point at the built-in and its guide.
        for name in ["ui_render_interactive_ui", "render_interactive_ui", "ui_components"] {
            let hint = retired_hint(name).unwrap_or_else(|| panic!("{name} has a hint"));
            assert!(hint.contains("ui_render") && hint.contains("describe_tool_function"), "{hint}");
        }
        assert_eq!(retired_hint("ui_render"), None, "ui_render is the built-in, not retired");
        // Spec 064: the Workspace tools and delegate_agent point at the consultation tools, and
        // consult_agent is live again.
        for name in [
            "delegate_agent",
            "mention_agent",
            "send_message_to_workspace",
            "list_workspaces",
            "read_workspace_messages",
        ] {
            let hint = retired_hint(name).unwrap_or_else(|| panic!("{name} has a hint"));
            assert!(hint.contains("consult_agent") && hint.contains("wait_consultations"), "{hint}");
            for (retired, _) in RETIRED_TOOL_NAMES {
                assert!(!hint.contains(retired), "{hint} names the retired {retired}");
            }
        }
        assert_eq!(retired_hint("consult_agent"), None, "consult_agent is live again");
        // Spec 058 contracts/detached-flag.md §5.
        for name in ["background_subagents", "list_background_jobs", "cancel_background_job"] {
            let hint = retired_hint(name).unwrap_or_else(|| panic!("{name} has a hint"));
            assert!(hint.starts_with("background_subagents was replaced: run execute_python with detached=true"), "{hint}");
        }
    }

    #[test]
    fn subagent_tools_never_reach_the_dream_cycle() {
        for name in [
            "spawn_subagents",
            "wait_subagents",
            "reply_subagent",
            "stop_subagent",
            "list_subagents",
            "get_subagent",
            "ask_main_agent",
            "list_detached_scripts",
            "get_detached_script",
            "cancel_detached_script",
        ] {
            assert!(
                !VizierTools::LEARNING_TOOL_NAMES.contains(&name),
                "{name} is a dream tool"
            );
        }
    }

    #[test]
    fn self_management_tools_never_reach_the_dream_cycle() {
        for name in [
            "list_integration_kinds",
            "list_integrations",
            "create_integration",
            "update_integration",
            "delete_integration",
            "connect_global_server",
        ] {
            assert!(
                !VizierTools::LEARNING_TOOL_NAMES.contains(&name),
                "{name} is a dream tool"
            );
        }
    }

    #[test]
    fn secrets_tools_never_reach_the_dream_cycle() {
        for name in [SetSecret::name(), GetSecret::name()] {
            assert!(
                !VizierTools::LEARNING_TOOL_NAMES.contains(&name.as_str()),
                "{name} is a dream tool"
            );
        }
        // Nor does the list grow a name the dream cycle would not find in the toolset.
        assert!(!VizierTools::LEARNING_TOOL_NAMES.contains(&"set_secret"));
        assert!(!VizierTools::LEARNING_TOOL_NAMES.contains(&"get_secret"));
    }

    /// A dream writes and tidies custom tools; it never deletes, switches off or calls one.
    #[test]
    fn custom_tool_authoring_reaches_the_dream_cycle_but_not_delete_toggle_or_calls() {
        for name in ["create_custom_tool", "update_custom_tool", "list_custom_tools", "update_custom_tool_category"] {
            assert!(VizierTools::LEARNING_TOOL_NAMES.contains(&name), "{name}");
        }
        for name in ["delete_custom_tool", "set_custom_tool_enabled"] {
            assert!(!VizierTools::LEARNING_TOOL_NAMES.contains(&name), "{name} is a dream tool");
        }
        // A guessed name is refused at dispatch, not only left out of the offer.
        for name in ["delete_custom_tool", "set_custom_tool_enabled", "echo_sum", "set_secret"] {
            assert!(!VizierTools::learning_may_call(name), "{name}");
        }
        assert!(VizierTools::learning_may_call("create_custom_tool"));
        assert!(VizierTools::learning_may_call("read_learning_journal"));
    }

    /// A new category is appended, never slotted in among the categories older prompts and
    /// scripts already saw. `questions` is the last; `secrets` is the one before it.
    /// `identity` left the list in spec 043 — identity is reached through the memory tools now.
    #[test]
    fn a_new_category_is_appended_to_the_end_of_the_list() {
        let names: Vec<&str> = ToolCategory::ALL
            .iter()
            .map(|category| category.name())
            .collect();
        // `triggers` is the last, after `sessions`.
        assert_eq!(names.last(), Some(&"triggers"));
        assert_eq!(names[names.len() - 1], "triggers");
        assert_eq!(names[names.len() - 2], "sessions");
        assert_eq!(names[names.len() - 3], "consultations");
        assert_eq!(names[names.len() - 4], "ui");
        assert_eq!(names[names.len() - 5], "custom_tools");
        assert_eq!(names.len(), 26);
        // `coding` keeps its place before `integrations`, with no tools: projects were removed.
        assert_eq!(names[13], "coding");
        assert!(
            !names.contains(&"identity"),
            "the identity category is gone: identity is a memory (spec 043)"
        );
        assert_eq!(ToolCategory::Secrets.name(), "secrets");
        assert_eq!(ToolCategory::Questions.name(), "questions");
        assert_eq!(ToolCategory::Time.name(), "time");
    }

    /// An `execute_tool` span records a scrubbed result and scrubbed arguments once the turn
    /// has handled a secret.
    #[test]
    fn execute_tool_telemetry_never_records_a_secret() {
        const TOKEN: &str = "agent-token-abc123";
        let redactor = crate::secrets::SecretRedactor::default();
        redactor.arm(TOKEN);

        let response = VizierResponse {
            timestamp: crate::time::now(),
            content: crate::schema::VizierResponseContent::ToolResponse {
                response: serde_json::json!({ "status": "found", "value": TOKEN }),
            },
            attachments: vec![],
            ..Default::default()
        };
        let recorded = recorded_tool_result(&response, Some(&redactor));
        assert!(!recorded.contains(TOKEN), "{recorded}");
        assert!(recorded.contains("[redacted]"));

        let arguments = redact_arguments(&format!(r#"{{"header":"Bearer {TOKEN}"}}"#), &redactor);
        assert!(!arguments.contains(TOKEN), "{arguments}");
        assert!(arguments.contains("[redacted]"));

        let err = VizierError(format!("request failed for {TOKEN}"));
        let recorded = recorded_tool_error(&err.to_string(), Some(&redactor));
        assert!(!recorded.contains(TOKEN), "{recorded}");
        assert!(recorded.contains("[redacted]"));

        // Unarmed, the same helpers leave the text alone.
        let plain = crate::secrets::SecretRedactor::default();
        assert!(!recorded_tool_result(&response, Some(&plain)).contains("[redacted]"));
        assert_eq!(
            recorded_tool_error(&err.to_string(), Some(&plain)),
            err.to_string()
        );
    }

    /// With content capture off — the default — a span records no argument or result at all, so a
    /// secret has nowhere to be; with it on, only the marker (FR-042, US5 #2).
    #[test]
    fn execute_tool_telemetry_records_the_marker_with_capture_on_and_nothing_off() {
        const TOKEN: &str = "agent-token-abc123";
        let redactor = crate::secrets::SecretRedactor::default();
        redactor.arm(TOKEN);
        let arguments = format!(r#"{{"header":"Bearer {TOKEN}"}}"#);
        let ok: Result<VizierResponse> = Ok(VizierResponse {
            timestamp: crate::time::now(),
            content: crate::schema::VizierResponseContent::ToolResponse {
                response: serde_json::json!({ "value": TOKEN }),
            },
            attachments: vec![],
            ..Default::default()
        });
        let failed: Result<VizierResponse> = Err(VizierError(format!("refused {TOKEN}")).into());

        assert_eq!(arguments_to_record(false, &arguments, Some(&redactor)), None);
        assert_eq!(result_to_record(false, &ok, Some(&redactor)), None);
        assert_eq!(result_to_record(false, &failed, Some(&redactor)), None);

        let recorded = [
            arguments_to_record(true, &arguments, Some(&redactor)),
            result_to_record(true, &ok, Some(&redactor)),
            result_to_record(true, &failed, Some(&redactor)),
        ];
        for recorded in recorded {
            let recorded = recorded.expect("capture is on");
            assert!(!recorded.contains(TOKEN), "{recorded}");
            assert!(recorded.contains("[redacted]"), "{recorded}");
        }
    }

    #[test]
    fn scratchpad_tools_reach_the_dream_cycle() {
        for name in [WriteTmp::name(), AppendTmp::name(), ReadTmp::name()] {
            assert!(
                VizierTools::LEARNING_TOOL_NAMES.contains(&name.as_str()),
                "{name} is not a dream tool"
            );
        }
    }

    #[test]
    fn no_integrations_category_without_its_tools() {
        let present = [ToolCategory::Memory, ToolCategory::Shell];
        let names: Vec<String> = summarise_categories(present, [], &[], &[])
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert!(!names.iter().any(|n| n == "integrations"));
        let names: Vec<String> = summarise_categories([ToolCategory::Integrations], [], &[], &[])
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(names, ["integrations"]);
    }

    #[test]
    fn every_dream_tool_name_is_a_real_tool() {
        let names: Vec<String> = every_tool().into_iter().map(|(name, _)| name).collect();
        for name in VizierTools::LEARNING_TOOL_NAMES {
            assert!(names.iter().any(|n| n == name), "{name} is not a tool");
        }
    }

    #[test]
    fn categories_list_built_ins_in_order_then_mcp_servers_by_name() {
        use ToolCategory::*;
        let servers: Vec<String> = ["memory", "github", "a"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        // No Discord, Telegram, TTS, STT, image or shell tools registered.
        let present = [
            Webui, Memory, Agents, Memory, Skills, Files, Scheduling,
        ];
        let (addon, description) = ("brave_search".to_string(), "Search the web".to_string());
        let summaries = summarise_categories(present, [(&addon, &description)], &servers, &[]);
        let names: Vec<&str> = summaries.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "memory",
                "scheduling",
                "agents",
                "skills",
                "files",
                "webui",
                "brave_search",
                "a",
                "github",
                "memory_mcp"
            ]
        );
        assert_eq!(summaries[6].description, "Search the web");
        assert_eq!(
            summaries[9].description,
            "Tools from the memory MCP server"
        );
        assert_eq!(
            summaries,
            summarise_categories(present, [(&addon, &description)], &servers, &[])
        );
    }

    #[test]
    fn mcp_tools_are_named_server_then_tool() {
        assert_eq!(
            assign_names(&[], &[("github", "create_issue")]),
            ["github_create_issue"]
        );
        assert_eq!(
            assign_names(&[], &[("my-srv", "do-thing")]),
            ["my_srv_do_thing"]
        );
    }

    #[test]
    fn native_names_win_and_collisions_are_suffixed_in_server_order() {
        assert_eq!(
            assign_names(&["memory_search"], &[("memory", "search")]),
            ["memory_search_2"]
        );
        assert_eq!(
            assign_names(&[], &[("a", "b_c"), ("a_b", "c")]),
            ["a_b_c", "a_b_c_2"]
        );
        assert_eq!(
            assign_names(&[], &[("a_b", "c"), ("a", "b_c")]),
            ["a_b_c_2", "a_b_c"]
        );
    }

    #[test]
    fn no_mcp_name_keeps_the_old_prefix() {
        let names = assign_names(
            &["memory_read"],
            &[("github", "create_issue"), ("fs", "read_file")],
        );
        assert!(names.iter().all(|name| !name.starts_with("mcp_")));
        assert!(!names.contains(&"mcp_github__create_issue".to_string()));
    }

    #[test]
    fn a_server_named_like_a_built_in_category_gets_a_suffix() {
        assert_eq!(mcp_category_name("memory", &[]), "memory_mcp");
        assert_eq!(mcp_category_name("discord", &[]), "discord_mcp");
        assert_eq!(mcp_category_name("secrets", &[]), "secrets_mcp");
        assert_eq!(mcp_category_name("time", &[]), "time_mcp", "time is a built-in category (spec 052)");
        assert_eq!(mcp_category_name("subagents", &[]), "subagents_mcp", "subagents is a built-in category (spec 059)");
        assert_eq!(mcp_category_name("history", &[]), "history_mcp", "history is a built-in category (spec 060)");
        assert_eq!(client_category_name("subagents", &[]), "subagents_client");
        assert_eq!(mcp_category_name("github", &[]), "github");
    }

    #[test]
    fn a_server_named_like_an_addon_gets_a_suffix_and_cannot_take_its_tools() {
        let reserved = vec!["brave_search".to_string()];
        assert_eq!(
            mcp_category_name("brave_search", &reserved),
            "brave_search_mcp"
        );
        assert_eq!(
            assign_names(&["brave_search_web"], &[("brave_search", "web")]),
            ["brave_search_web_2"]
        );
    }

    #[test]
    fn a_client_category_named_like_a_reserved_one_gets_a_suffix() {
        let router_reserved = vec![
            "brave_search".to_string(),
            "github".to_string(),
            "memory_mcp".to_string(),
        ];
        assert_eq!(
            client_category_name("memory", &router_reserved),
            "memory_client"
        );
        assert_eq!(
            client_category_name("github", &router_reserved),
            "github_client"
        );
        assert_eq!(
            client_category_name("brave_search", &router_reserved),
            "brave_search_client"
        );
        assert_eq!(
            client_category_name("memory_mcp", &router_reserved),
            "memory_mcp_client"
        );
        assert_eq!(client_category_name("palette", &router_reserved), "palette");
        assert_eq!(client_category_name("client", &router_reserved), "client");
        // MCP keeps its own suffix.
        assert_eq!(mcp_category_name("memory", &[]), "memory_mcp");
    }

    fn ctx(client: Option<Arc<crate::agents::client::ClientTools>>) -> ToolContext {
        ToolContext {
            handoff: Default::default(),
            direct_message: None,
            session: VizierSession("a".into(), crate::schema::VizierChannelId::System, None),
            pending_attachments: Default::default(),
            hooks: None,
            background_depth: 0,
            subagent_depth: 0,
            consultation_chain: vec![],
            deadline: None,
            loaded_images: Default::default(),
            client,
            questions: crate::questions::QuestionsHandle::new(Default::default()),
            interactive: false,
            asker: Default::default(),
            run_choice: None,
            reactions: Default::default(),
            dream_sources: vec![],
            secret_redactor: Arc::new(crate::secrets::SecretRedactor::default()),
            detached: false,
            parent_detached_id: None,
            custom: Default::default(),
        }
    }

    fn empty_router() -> ToolRouter {
        ToolRouter {
            default_toolset: VizierToolSet::new(),
            user_toolset: VizierToolSet::new(),
            integration_toolset: VizierToolSet::new(),
            addons: BTreeMap::new(),
            mcp: HashMap::new(),
            reserved: Arc::new(vec![]),
        }
    }

    /// With no client, a turn sees exactly what the agent has.
    #[tokio::test]
    async fn a_turn_without_a_client_sees_only_the_agents_tools() {
        let router = empty_router();
        let base = category_summaries(&router);
        let names =
            |entries: Vec<CatalogueEntry>| entries.into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(
            names(turn_catalogue(&router, &ctx(None)).await),
            names(router.catalogue(&ctx(None)).await)
        );
        assert_eq!(turn_categories(&base, &router, &ctx(None)), base);

        let list = python::ListToolFunctions::new(router.clone(), base.clone());
        let out = list
            .call(
                python::ListToolFunctionsInput {
                    category: Some("palette".into()),
                },
                &ctx(None),
            )
            .await
            .unwrap();
        assert_eq!(out["available"], false);
        assert!(out.get("did_you_mean").is_some(), "{out}");
    }

    /// A tool that says it is unavailable this turn is gone: out of the catalogue, out of reach
    /// of a script, and its category line gone with it.
    #[tokio::test]
    async fn a_tool_that_is_unavailable_this_turn_is_offered_nowhere() {
        let router = ToolRouter {
            default_toolset: VizierToolSet::new()
                .tool(GatedForTests { open: true })
                .tool(UngatedForTests),
            ..empty_router()
        };
        let base = category_summaries(&router);
        assert!(base.iter().any(|category| category.name == "questions"));

        let open = ToolContext { interactive: true, ..ctx(None) };
        let names = |entries: Vec<CatalogueEntry>| entries.into_iter().map(|e| e.name).collect::<Vec<_>>();
        // Catalogue order is built-in category order, so `memory` comes before `questions`.
        assert_eq!(
            names(router.catalogue(&open).await),
            vec!["ungated_tool", "gated_tool"]
        );
        assert!(turn_categories(&base, &router, &open)
            .iter()
            .any(|category| category.name == "questions"));

        // The same router, an unattended turn: the gated tool and its category both disappear.
        let closed = ToolContext { interactive: false, ..ctx(None) };
        assert_eq!(names(router.catalogue(&closed).await), vec!["ungated_tool"]);
        assert!(!turn_categories(&base, &router, &closed)
            .iter()
            .any(|category| category.name == "questions"));
    }

    /// A dream's scripts reach only the dream toolset, and its prompt lists only the categories
    /// that toolset has: everything else is out of the catalogue, so a script cannot call it.
    #[tokio::test]
    async fn a_dream_sees_only_the_dream_toolset() {
        let router = ToolRouter {
            default_toolset: VizierToolSet::new()
                .tool(time::CurrentTime)
                .tool(UngatedForTests),
            ..empty_router()
        };
        let base = category_summaries(&router);
        let names = |entries: Vec<CatalogueEntry>| entries.into_iter().map(|e| e.name).collect::<Vec<_>>();
        let lines = |ctx: &ToolContext| {
            turn_categories(&base, &router, ctx).into_iter().map(|c| c.name).collect::<Vec<_>>()
        };

        let chat = ctx(None);
        assert_eq!(names(turn_catalogue(&router, &chat).await), ["ungated_tool", "current_time"]);
        assert_eq!(lines(&chat), ["memory", "time"]);

        let source = chat.session.clone();
        let dream = ToolContext {
            handoff: Default::default(),
            direct_message: None,
            session: VizierSession(
                "a".into(),
                crate::schema::VizierChannelId::Dream(
                    Box::new(source),
                    crate::schema::DreamStage::Extraction,
                ),
                None,
            ),
            ..ctx(None)
        };
        assert!(dream.in_dream());
        assert_eq!(names(turn_catalogue(&router, &dream).await), ["current_time"]);
        assert_eq!(lines(&dream), ["time"]);

        // A reflection's scripts reach the same list, and nothing beside it.
        let reflection = ToolContext {
            handoff: Default::default(),
            session: VizierSession(
                "a".into(),
                crate::schema::VizierChannelId::Reflection(Box::new(chat.session.clone())),
                Some("r1".into()),
            ),
            ..ctx(None)
        };
        assert!(reflection.in_learning() && !reflection.in_dream());
        assert_eq!(names(turn_catalogue(&router, &reflection).await), ["current_time"]);
        assert_eq!(lines(&reflection), ["time"]);
    }

    /// A tool whose offer depends on the turn, for the test above.
    struct GatedForTests {
        open: bool,
    }

    #[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
    struct NoArgs {}

    #[async_trait::async_trait]
    impl VizierTool for GatedForTests {
        type Input = NoArgs;
        type Output = NoArgs;

        fn name() -> String {
            "gated_tool".into()
        }

        fn category() -> Option<ToolCategory> {
            Some(ToolCategory::Questions)
        }

        fn available(&self, ctx: &ToolContext) -> bool {
            ctx.interactive && self.open
        }

        fn description(&self) -> String {
            "Only offered in a turn somebody can answer.".into()
        }

        async fn call(&self, _args: Self::Input, _ctx: &ToolContext) -> Result<Self::Output, VizierError> {
            Ok(NoArgs {})
        }
    }

    struct UngatedForTests;

    #[async_trait::async_trait]
    impl VizierTool for UngatedForTests {
        type Input = NoArgs;
        type Output = NoArgs;

        fn name() -> String {
            "ungated_tool".into()
        }

        fn category() -> Option<ToolCategory> {
            Some(ToolCategory::Memory)
        }

        fn description(&self) -> String {
            "Every turn has this one.".into()
        }

        async fn call(&self, _args: Self::Input, _ctx: &ToolContext) -> Result<Self::Output, VizierError> {
            Ok(NoArgs {})
        }
    }

    /// The whitelist itself: a turn somebody answers, and the ones nobody does.
    #[test]
    fn only_a_turn_with_a_person_on_it_is_interactive() {
        let web = VizierSession(
            "a".into(),
            crate::schema::VizierChannelId::HTTP("alice".into(), "webui".into()),
            Some("t".into()),
        );
        let discord = VizierSession(
            "a".into(),
            crate::schema::VizierChannelId::DiscordChanel(7),
            None,
        );
        let task = VizierSession(
            "a".into(),
            crate::schema::VizierChannelId::Task("sched".into(), crate::time::now()),
            None,
        );
        assert!(is_interactive_turn(&VizierRequestContent::Chat("hi".into()), &web));
        assert!(is_interactive_turn(&VizierRequestContent::Chat("hi".into()), &discord));
        assert!(is_interactive_turn(
            &VizierRequestContent::ClientEvent(crate::schema::ClientEvent {
                text: "clicked".into(),
                data: None,
                source_call_id: None,
                page: None,
            }),
            &web
        ));

        // Nobody is there: a prompt with no socket, a read, a machine-written prompt, a command,
        // a background report, an aside, and any kind of request in a task's own conversation.
        for content in [
            VizierRequestContent::Prompt("hi".into()),
            VizierRequestContent::SilentRead("hi".into()),
            VizierRequestContent::Unattended("hi".into()),
            VizierRequestContent::Command("abort".into()),
            VizierRequestContent::Btw(crate::schema::SideChat {
                question: "hi".into(),
                turns: vec![],
            }),
        ] {
            assert!(
                !is_interactive_turn(&content, &web),
                "{content:?} must not be an interactive turn"
            );
        }
        assert!(!is_interactive_turn(
            &VizierRequestContent::Chat("hi".into()),
            &task
        ));
    }

    /// The client's functions and categories follow the agent's own.
    #[tokio::test]
    async fn a_turn_with_a_client_sees_its_tools_after_the_agents() {
        let router = empty_router();
        let base = category_summaries(&router);
        let client = crate::agents::client::ClientTools::for_tests(
            &router.catalogue(&ctx(None)).await,
            &[],
            "palette",
            "pick_color",
        );
        let ctx = ctx(Some(client));
        let catalogue = turn_catalogue(&router, &ctx).await;
        let last = catalogue.last().unwrap();
        assert_eq!(last.name, "palette_pick_color");
        assert_eq!(
            last.target,
            ToolTarget::Turn { source: "client" }
        );
        let categories = turn_categories(&base, &router, &ctx);
        assert_eq!(&categories[..base.len()], &base[..]);
        assert_eq!(categories.last().unwrap().name, "palette");
    }
}

#[cfg(test)]
mod ends_turn_tests {
    use super::*;

    #[test]
    fn the_notice_is_appended_once_and_only_when_flagged() {
        let flagged = with_ends_turn_notice("Draws a page.".into(), true);
        assert_eq!(flagged, format!("Draws a page. {ENDS_TURN_NOTICE}"));
        assert_eq!(flagged.matches(ENDS_TURN_NOTICE).count(), 1);
        assert_eq!(with_ends_turn_notice(flagged.clone(), true), flagged);
        assert_eq!(
            with_ends_turn_notice("Draws a page.".into(), false),
            "Draws a page."
        );
        assert_eq!(with_ends_turn_notice(String::new(), true), ENDS_TURN_NOTICE);
    }

    struct Finisher;

    #[async_trait::async_trait]
    impl VizierTool for Finisher {
        type Input = ();
        type Output = ();
        fn name() -> String {
            "finisher".into()
        }
        fn category() -> Option<ToolCategory> {
            Some(ToolCategory::Web)
        }
        fn ends_turn() -> bool {
            true
        }
        fn description(&self) -> String {
            "Finishes.".into()
        }
        async fn call(&self, _: (), _: &ToolContext) -> Result<(), VizierError> {
            Ok(())
        }
    }

    #[test]
    fn a_flagged_tool_reports_it_through_the_dyn_trait_and_its_definition() {
        let tool: &dyn VizierToolDyn = &Finisher;
        assert!(tool.ends_turn());
        assert!(
            flagged_definition(tool)
                .description
                .ends_with(ENDS_TURN_NOTICE)
        );
    }
}
