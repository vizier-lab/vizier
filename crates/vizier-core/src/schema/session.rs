use chrono::{DateTime, Local};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};


pub type AgentId = String;

pub type TopicId = String;

/// A WebUI topic id is a nanoid of this length.
pub const TOPIC_ID_LEN: usize = 10;
/// The title of a conversation created empty; replaced after the first request, like a topic slug.
pub const NEW_SESSION_TITLE: &str = "New session";

/// The wire prefix of an app conversation's channel id (`app__<app id>`,
/// `specs/072-agent-apps` research D2).
pub const APP_CHANNEL_PREFIX: &str = "app__";

/// The WebUI's own channel.
pub const WEBUI_CHANNEL_ID: &str = "vizier-webui";

/// The prefix of the WebUI's side channels (`vizier-webui-<name>`): chats a screen keeps for
/// itself. They behave as WebUI chats but stay out of the main conversation list.
pub const WEBUI_SIDE_PREFIX: &str = "vizier-webui-";

/// Whether a web channel id is the WebUI's own or one of its side channels.
pub fn is_webui_channel(channel_id: &str) -> bool {
    channel_id == WEBUI_CHANNEL_ID || channel_id.starts_with(WEBUI_SIDE_PREFIX)
}

/// The prefix of every app id.
pub const APP_ID_PREFIX: &str = "ap_";

/// The app id in a web wire channel id, `None` when it names no app.
pub fn app_channel_app_id(channel_id: &str) -> Option<&str> {
    channel_id
        .strip_prefix(APP_CHANNEL_PREFIX)
        .filter(|id| id.starts_with(APP_ID_PREFIX) && !id.contains("__"))
}

#[derive(Debug, Clone, Hash, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct VizierSession(pub AgentId, pub VizierChannelId, pub Option<TopicId>);

impl VizierSession {
    /// A scheduled task run — not a dream cycle, not an interactive turn.
    ///
    /// The question the scheduled-run framing needs answered, with one home. The
    /// request content kind cannot answer it: the dream cycle sends
    /// `VizierRequestContent::Unattended` too, while carrying its own framing.
    pub fn is_scheduled_task(&self) -> bool {
        matches!(self.1, VizierChannelId::Task(..))
    }

    /// A trigger run. Like [`Self::is_scheduled_task`], the framing is
    /// selected on the channel, never on the request content kind.
    pub fn is_trigger_run(&self) -> bool {
        matches!(self.1, VizierChannelId::Trigger(..))
    }

    /// The Channel-breakdown key of the usage page: one per
    /// Discord channel, Telegram chat and WebUI topic; every run of one task together; dreams and
    /// background work each as one place.
    pub fn usage_place(&self) -> String {
        match &self.1 {
            VizierChannelId::DiscordChanel(id) => format!("discord:{id}"),
            VizierChannelId::TelegramChannel(id) => format!("telegram:{id}"),
            VizierChannelId::WhatsApp(id) => format!("whatsapp:{id}"),
            // The whole slug: the same user talks through several HTTP channels (the WebUI, the
            // REST API's `channel_id`), and the label lookup needs the exact one.
            VizierChannelId::HTTP(..) => {
                format!("http:{}:{}", self.1.to_slug(), self.2.as_deref().unwrap_or(""))
            }
            VizierChannelId::Project(..) => {
                format!("project:{}:{}", self.1.to_slug(), self.2.as_deref().unwrap_or(""))
            }
            VizierChannelId::Workspace(id) => {
                format!("workspace:{id}:{}", self.2.as_deref().unwrap_or(""))
            }
            VizierChannelId::Consultation(from) => {
                format!("consultation:{from}:{}", self.2.as_deref().unwrap_or(""))
            }
            // Every conversation of one app together.
            VizierChannelId::App(_, app_id) => format!("app:{app_id}"),
            VizierChannelId::Task(slug, _) => format!("task:{slug}"),
            VizierChannelId::Trigger(slug, _) => format!("trigger:{slug}"),
            VizierChannelId::Subagent | VizierChannelId::InterAgent(_) => "background".into(),
            VizierChannelId::Dream(..) => "dreams".into(),
            VizierChannelId::Reflection(..) => "reflections".into(),
            VizierChannelId::System => "system".into(),
        }
    }

    pub fn to_slug(&self) -> String {
        format!(
            "{}__{}__{}",
            self.0,
            self.1.to_slug(),
            self.2.clone().unwrap_or("DEFAULT".to_string())
        )
    }
}

/// What cleanup does with an old conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retention {
    /// One bounded chat: deleted whole once its last message is older than the period.
    Whole,
    /// One conversation that never ends: messages older than the period are trimmed, and the
    /// conversation stays.
    Stream,
    /// A subagent worker's: it goes with the conversation that hired it.
    WithParent,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub enum VizierChannelId {
    DiscordChanel(u64),
    TelegramChannel(i64),
    HTTP(String, String),
    /// A project chat. Projects were removed; the variant is never constructed and stays only
    /// so stored rows that name it still parse (#82).
    Project(String, String),
    /// A Workspace topic. Workspaces were removed by spec 064;
    /// the variant is never constructed and stays only so stored rows that name it still parse
    /// (#82).
    Workspace(String),
    /// A consultation: the consulted agent's own conversation for
    /// one consultation, holding the consulting agent's id. The topic is the consultation's.
    Consultation(String),
    /// The time stays UTC when serialized: the channel's JSON is a text key in several tables, so
    /// its form must not depend on the instance's zone.
    Task(String, #[serde(serialize_with = "crate::time::serialize_utc")] DateTime<Local>),
    /// One run of a trigger: the trigger's slug and when the run started.
    /// The time stays UTC when serialized, as a task's does.
    Trigger(String, #[serde(serialize_with = "crate::time::serialize_utc")] DateTime<Local>),
    InterAgent(Vec<String>),
    System,
    Subagent,
    Dream(Box<VizierSession>, DreamStage),
    /// A conversation of an agent app: the owner's
    /// username, then the app id. The session's agent is the app's driver. Always part of the
    /// type; only an apps-enabled host ever runs one.
    App(String, String),
    /// A WhatsApp chat: a person's phone number (digits), or a group's address.
    WhatsApp(String),
    /// A reflection on a chat: the chat it reads. The topic is the reflection's id.
    Reflection(Box<VizierSession>),
}

impl VizierChannelId {
    /// The channel a web client means by `channel_id`, for the signed-in `username`.
    /// One constructor, so no call site has to remember the app carve-out.
    pub fn from_web(username: &str, channel_id: &str) -> Self {
        match app_channel_app_id(channel_id) {
            Some(app_id) => Self::App(username.to_string(), app_id.to_string()),
            None => Self::HTTP(username.to_string(), channel_id.to_string()),
        }
    }

    /// Whether the agent learns from this conversation afterwards: the ones a person talks in.
    /// Exhaustive on purpose, so a new channel has to be placed.
    pub fn reflects(&self) -> bool {
        match self {
            Self::HTTP(..)
            | Self::App(..)
            | Self::DiscordChanel(_)
            | Self::TelegramChannel(_)
            | Self::WhatsApp(_) => true,
            Self::Project(..)
            | Self::Workspace(_)
            | Self::Consultation(_)
            | Self::Task(..)
            | Self::Trigger(..)
            | Self::InterAgent(_)
            | Self::System
            | Self::Subagent
            | Self::Dream(..)
            | Self::Reflection(_) => false,
        }
    }

    /// How cleanup treats this conversation once it is old. Exhaustive on purpose, so a new
    /// channel has to be placed.
    pub fn retention(&self) -> Retention {
        match self {
            Self::HTTP(..)
            | Self::App(..)
            | Self::Consultation(_)
            | Self::Task(..)
            | Self::Trigger(..)
            | Self::Dream(..)
            | Self::Reflection(_)
            | Self::Project(..)
            | Self::Workspace(_) => Retention::Whole,
            Self::DiscordChanel(_)
            | Self::TelegramChannel(_)
            | Self::WhatsApp(_)
            | Self::InterAgent(_)
            | Self::System => Retention::Stream,
            Self::Subagent => Retention::WithParent,
        }
    }

    /// The person whose WebUI or app chat this is.
    pub fn web_user(&self) -> Option<&str> {
        match self {
            Self::HTTP(user, _) | Self::App(user, _) => Some(user),
            _ => None,
        }
    }

    /// The wire `channel_id` of a web channel: `HTTP` → its id, `App` → `app__<id>`.
    pub fn web_channel_id(&self) -> Option<String> {
        match self {
            Self::HTTP(_, id) => Some(id.clone()),
            Self::App(_, id) => Some(format!("{APP_CHANNEL_PREFIX}{id}")),
            _ => None,
        }
    }

    /// The app id of an `App` channel.
    pub fn app_id(&self) -> Option<&str> {
        match self {
            Self::App(_, id) => Some(id),
            _ => None,
        }
    }

    /// The chat platform a conversation is happening on, if it is on one.
    pub fn platform(&self) -> Option<crate::schema::ChannelPlatform> {
        match self {
            Self::DiscordChanel(_) => Some(crate::schema::ChannelPlatform::Discord),
            Self::TelegramChannel(_) => Some(crate::schema::ChannelPlatform::Telegram),
            Self::WhatsApp(_) => Some(crate::schema::ChannelPlatform::WhatsApp),
            _ => None,
        }
    }

    /// What a turn in this conversation is, for usage accounting (`specs/018-usage-accounting/`
    /// R4). Handovers and vision reads are classified by their purpose instead.
    pub fn usage_activity(&self) -> crate::schema::usage::UsageActivity {
        use crate::schema::usage::UsageActivity;
        match self {
            Self::DiscordChanel(_)
            | Self::TelegramChannel(_)
            | Self::WhatsApp(_)
            | Self::HTTP(..) => UsageActivity::Chat,
            Self::Project(..) => UsageActivity::Project,
            Self::App(..) => UsageActivity::App,
            Self::Workspace(_) => UsageActivity::Workspace,
            Self::Consultation(_) => UsageActivity::Consultation,
            Self::Task(..) => UsageActivity::Scheduled,
            Self::Trigger(..) => UsageActivity::Trigger,
            Self::Subagent | Self::InterAgent(_) => UsageActivity::Background,
            Self::Dream(..) => UsageActivity::Dreams,
            Self::Reflection(..) => UsageActivity::Reflection,
            Self::System => UsageActivity::Other,
        }
    }

    pub fn to_slug(&self) -> String {
        match self {
            Self::DiscordChanel(id) => format!("discord__{}", id),
            Self::TelegramChannel(id) => format!("telegram__{}", id),
            Self::WhatsApp(id) => format!("whatsapp__{id}"),
            Self::HTTP(user, id) => format!("http__{}__{}", user, id),
            Self::Project(user, id) => format!("project__{}__{}", user, id),
            Self::Workspace(id) => format!("workspace__{id}"),
            Self::Consultation(from) => format!("consultation__{from}"),
            Self::Task(id, datetime) => {
                // The full timestamp, so each firing of a task gets its own
                // conversation. This used to render `timestamp_subsec_nanos()` of
                // a second-truncated time, which is always `0` — so every run of a
                // task collided into `task__{id}__0`.
                format!("task__{}__{}", id, datetime.timestamp_millis())
            }
            // The full time, so each run gets its own conversation (see `Task`).
            Self::Trigger(slug, datetime) => {
                format!("trigger__{}__{}", slug, datetime.timestamp_millis())
            }
            Self::InterAgent(set) => {
                let participants = set.join("__");

                format!("inter_agent__[{participants}]")
            }
            Self::System => "SYSTEM".into(),
            Self::Dream(session, stage) => {
                let stage_str = match stage {
                    DreamStage::Extraction => "extraction",
                    DreamStage::Consolidation => "consolidation",
                    DreamStage::Review => "review",
                };
                format!("DREAM__{}__{}", session.to_slug(), stage_str)
            }
            Self::Subagent => "SUBAGENT".into(),
            Self::App(user, id) => format!("{APP_CHANNEL_PREFIX}{user}__{id}"),
            Self::Reflection(session) => format!("REFLECTION__{}", session.to_slug()),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct VizierSessionDetail {
    pub agent_id: AgentId,
    pub channel: VizierChannelId,
    pub topic: Option<TopicId>,
    pub title: String,
    #[serde(default)]
    pub is_thinking: bool,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum DreamStage {
    /// Only read: dreams made before there was one stage (#82).
    Extraction,
    /// Only read, like [`Self::Extraction`].
    Consolidation,
    Review,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DreamStatus {
    Idle,
    Reviewing {
        started_at: DateTime<Local>,
        cycle_id: String,
        total_entries: usize,
        reviewed_entries: usize,
    },
}
#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn at(seconds: i64) -> DateTime<Local> {
        Local.timestamp_opt(seconds, 0).single().unwrap()
    }

    fn task_session(slug: &str, seconds: i64) -> VizierSession {
        VizierSession(
            "agent-1".to_string(),
            VizierChannelId::Task(slug.to_string(), at(seconds)),
            None,
        )
    }

    #[test]
    fn cleanup_deletes_chats_trims_streams_and_leaves_workers_to_their_parent() {
        let web = VizierChannelId::HTTP("ana".into(), "vizier-webui".into());
        assert_eq!(web.retention(), Retention::Whole);
        assert_eq!(task_session("tick", 1).1.retention(), Retention::Whole);
        assert_eq!(VizierChannelId::TelegramChannel(7).retention(), Retention::Stream);
        assert_eq!(VizierChannelId::DiscordChanel(7).retention(), Retention::Stream);
        assert_eq!(VizierChannelId::InterAgent(vec!["a".into(), "b".into()]).retention(), Retention::Stream);
        assert_eq!(VizierChannelId::Subagent.retention(), Retention::WithParent);
    }

    /// **The highest-leverage line in the feature.** The slug used to render
    /// `timestamp_subsec_nanos()` of a time the scheduler had already truncated to the whole
    /// second — always `0` — so every run of a task collided into `task__{slug}__0`. A
    /// recurring task replayed every previous run as history on each fire, and there was
    /// nothing for a run list to list.
    #[test]
    fn to_slug_yields_a_distinct_key_per_timestamp() {
        let first = task_session("tick", 1_700_000_000).to_slug();
        let second = task_session("tick", 1_700_000_060).to_slug();
        let third = task_session("tick", 1_700_000_120).to_slug();

        assert_ne!(first, second);
        assert_ne!(second, third);
        assert_ne!(first, third);

        assert_eq!(first, "agent-1__task__tick__1700000000000__DEFAULT");
    }

    #[test]
    fn each_trigger_run_has_its_own_conversation() {
        let run = |seconds| {
            VizierSession("agent-1".into(), VizierChannelId::Trigger("ci".into(), at(seconds)), None)
        };
        assert_ne!(run(1_700_000_000).to_slug(), run(1_700_000_001).to_slug());
        assert_eq!(run(1_700_000_000).to_slug(), "agent-1__trigger__ci__1700000000000__DEFAULT");
        assert!(run(1).is_trigger_run());
        assert!(!run(1).is_scheduled_task());
        assert!(!task_session("ci", 1).is_trigger_run());
    }

    /// Two tasks firing at the same instant stay separate, so the timestamp is not the whole
    /// identity.
    #[test]
    fn two_tasks_firing_at_once_do_not_collide() {
        assert_ne!(
            task_session("tick", 1_700_000_000).to_slug(),
            task_session("tock", 1_700_000_000).to_slug()
        );
    }

    /// A legacy conversation under the old `__0` key stays addressable: the variant's shape
    /// is unchanged and only its rendering moved, so the epoch still renders `0` and nothing
    /// pre-existing becomes unreachable. Those surface as one run per task and are not split
    /// retroactively — inferring run boundaries from timestamps inside one merged
    /// conversation would be guesswork.
    #[test]
    fn a_legacy_zero_suffixed_key_is_still_reachable() {
        assert_eq!(
            task_session("tick", 0).to_slug(),
            "agent-1__task__tick__0__DEFAULT"
        );
    }

    /// The question the scheduled-run framing asks, and the one place it is answered.
    #[test]
    fn is_scheduled_task_is_true_only_for_a_task_channel() {
        assert!(task_session("tick", 1_700_000_000).is_scheduled_task());

        let dream = VizierSession(
            "agent-1".to_string(),
            VizierChannelId::Dream(
                Box::new(task_session("tick", 1_700_000_000)),
                DreamStage::Extraction,
            ),
            None,
        );
        assert!(
            !dream.is_scheduled_task(),
            "the dream cycle sends the same request content kind and must not be framed"
        );

        for channel in [
            VizierChannelId::HTTP("someone".to_string(), "webui".to_string()),
            VizierChannelId::System,
            VizierChannelId::Subagent,
            VizierChannelId::DiscordChanel(1),
            VizierChannelId::TelegramChannel(1),
            VizierChannelId::InterAgent(vec!["agent-2".to_string()]),
        ] {
            assert!(
                !VizierSession("agent-1".to_string(), channel.clone(), None).is_scheduled_task(),
                "{channel:?} is not a scheduled task"
            );
        }
    }

    #[test]
    fn learning_happens_only_from_chats_people_talk_in() {
        let chat = VizierSession("a".into(), VizierChannelId::DiscordChanel(7), None);
        let learns = [
            VizierChannelId::HTTP("alice".into(), "webui".into()),
            VizierChannelId::App("alice".into(), "notes".into()),
            VizierChannelId::DiscordChanel(7),
            VizierChannelId::TelegramChannel(-5),
            VizierChannelId::WhatsApp("628".into()),
        ];
        for channel in learns {
            assert!(channel.reflects(), "{channel:?}");
        }
        for channel in [
            VizierChannelId::Project("alice".into(), "p".into()),
            VizierChannelId::Workspace("w".into()),
            VizierChannelId::Consultation("nova".into()),
            VizierChannelId::Task("brief".into(), at(1)),
            VizierChannelId::Trigger("mail".into(), at(1)),
            VizierChannelId::InterAgent(vec!["nova".into()]),
            VizierChannelId::System,
            VizierChannelId::Subagent,
            VizierChannelId::Dream(Box::new(chat.clone()), DreamStage::Extraction),
            VizierChannelId::Reflection(Box::new(chat.clone())),
        ] {
            assert!(!channel.reflects(), "{channel:?}");
        }
    }

    #[test]
    fn learning_a_reflection_has_its_own_conversation_slug() {
        let chat = VizierSession("a".into(), VizierChannelId::DiscordChanel(7), None);
        let reflection = VizierChannelId::Reflection(Box::new(chat));

        assert_eq!(reflection.to_slug(), "REFLECTION__a__discord__7__DEFAULT");
        let json = serde_json::to_string(&reflection).unwrap();
        assert_eq!(
            serde_json::from_str::<VizierChannelId>(&json).unwrap(),
            reflection
        );
    }

    #[test]
    fn every_channel_has_a_usage_activity_and_place() {
        use crate::schema::usage::UsageActivity as A;
        let s = |channel, topic: Option<&str>| {
            VizierSession("a".into(), channel, topic.map(str::to_string))
        };
        let cases = [
            (s(VizierChannelId::DiscordChanel(7), None), A::Chat, "discord:7"),
            (s(VizierChannelId::TelegramChannel(-5), None), A::Chat, "telegram:-5"),
            (
                s(VizierChannelId::HTTP("alice".into(), "webui".into()), Some("t1")),
                A::Chat,
                "http:http__alice__webui:t1",
            ),
            (task_session("brief", 1_700_000_000), A::Scheduled, "task:brief"),
            (s(VizierChannelId::Subagent, None), A::Background, "background"),
            (
                s(VizierChannelId::InterAgent(vec!["a".into(), "b".into()]), None),
                A::Background,
                "background",
            ),
            (
                s(
                    VizierChannelId::Dream(
                        Box::new(s(VizierChannelId::DiscordChanel(7), None)),
                        DreamStage::Extraction,
                    ),
                    None,
                ),
                A::Dreams,
                "dreams",
            ),
            (s(VizierChannelId::System, None), A::Other, "system"),
            (
                s(
                    VizierChannelId::Reflection(Box::new(s(VizierChannelId::DiscordChanel(7), None))),
                    Some("r1"),
                ),
                A::Reflection,
                "reflections",
            ),
        ];
        for (session, activity, place) in cases {
            assert_eq!(session.1.usage_activity(), activity, "{session:?}");
            assert_eq!(session.usage_place(), place, "{session:?}");
        }
    }

    // Apps moved to the person's computer; what the engine stored about them still loads.
    #[test]
    fn records_from_when_apps_ran_here_still_load() {
        use serde_json::{from_value, json};

        let channel = VizierChannelId::from_web("ana", "app__ap_1");
        assert_eq!(channel, VizierChannelId::App("ana".into(), "ap_1".into()));
        assert_eq!(channel.to_slug(), "app__ana__ap_1");
        let content: crate::schema::VizierRequestContent =
            from_value(json!({"app_scheduled": {"schedule": "daily", "instruction": "count"}})).unwrap();
        assert_eq!(content.to_string(), "count");
        for category in ["app_driver_lost", "app_schedule_failed"] {
            from_value::<crate::schema::NotificationCategory>(json!(category)).unwrap();
        }
        from_value::<crate::schema::usage::UsageActivity>(json!("app")).unwrap();
    }
}
