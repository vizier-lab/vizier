//! The conversation picker's list: every conversation the person could open
//! with an agent, across the WebUI, Discord and Telegram, newest first, in key-set pages.

use base64::Engine;
use chrono::{DateTime, TimeZone, Local};
use serde::{Deserialize, Serialize};

use super::{ServiceError, Services};
use crate::{
    access::{AgentAction, allows, can_view_agent},
    schema::AgentConfig,
    auth::Principal,
    storage::{
        agent::AgentStorage,
        conversation_pin::ConversationPinStorage,
        session::{ConversationRow, SessionStorage, conversation_key, is_per_topic},
    },
    usage::{NameBook, slug_place},
};

const DEFAULT_LIMIT: usize = 25;
const MAX_LIMIT: usize = 100;
/// How long one request spends looking up every channel's name, to search and group by them.
const NAMES_DEADLINE: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ConversationKind {
    Webui,
    Discord,
    Telegram,
    #[serde(rename = "whatsapp")]
    WhatsApp,
    /// Consultations another agent sent this one: read-only, listed to people
    /// who may edit this agent. One item per consulting agent; each consultation is a topic.
    Consultation,
    /// Conversations of the caller's apps with this agent, only the caller's: those on a
    /// WebUI side channel, and the ones apps left behind. One item per conversation.
    App,
}

/// Which kind of conversation a channel slug is, and whether the person may open it: a WebUI
/// conversation is only ever its owner's.
pub(crate) fn kind_of(channel: &str, username: &str) -> Option<ConversationKind> {
    // The leftovers of removed Workspaces and projects are never listed.
    if channel.starts_with("workspace__") || channel.starts_with("project__") {
        return None;
    }
    if channel.starts_with("consultation__") {
        Some(ConversationKind::Consultation)
    } else if channel.starts_with("discord__") {
        Some(ConversationKind::Discord)
    } else if channel.starts_with("telegram__") {
        Some(ConversationKind::Telegram)
    } else if channel.starts_with("whatsapp__") {
        Some(ConversationKind::WhatsApp)
    } else if !username.is_empty()
        && let Some(client) = channel.strip_prefix(&format!("http__{username}__"))
    {
        if client.starts_with(crate::schema::WEBUI_SIDE_PREFIX) {
            Some(ConversationKind::App)
        } else {
            Some(ConversationKind::Webui)
        }
    } else if !username.is_empty() && channel.starts_with(&format!("app__{username}__")) {
        Some(ConversationKind::App)
    } else {
        None
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ConversationItem {
    /// The channel slug. A WebUI or app conversation is the one topic `latest_topic` of its
    /// channel.
    pub channel: String,
    pub kind: ConversationKind,
    pub title: String,
    /// Under the title: "topic 3 of 5", or the server a Discord channel is in.
    pub place: String,
    pub topics: u64,
    pub last_activity: DateTime<Local>,
    /// The WebUI topic to open, or a Discord or Telegram conversation's newest; empty without topics.
    pub latest_topic: String,
    /// The caller pinned it to the top of this agent's list. Only theirs: nobody else sees it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ConversationCounts {
    pub all: usize,
    pub webui: usize,
    pub discord: usize,
    pub telegram: usize,
    #[serde(default)]
    pub whatsapp: usize,
    #[serde(default)]
    pub consultation: usize,
    #[serde(default)]
    pub app: usize,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ConversationPage {
    pub items: Vec<ConversationItem>,
    /// Matches per kind after `q`, ignoring `channel`.
    pub counts: ConversationCounts,
    /// Matches after `q` and `channel`, before paging.
    pub total: usize,
    /// Pass as `cursor` for the next page.
    pub next: Option<String>,
    /// Asked for Discord: the servers its conversations are in, for `place`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<ConversationPlace>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ConversationPlace {
    /// A server's name, as `place` on its conversations.
    pub name: String,
    pub count: usize,
}

fn encode_cursor(row: &ConversationRow) -> String {
    let json = serde_json::json!({ "at": row.last_activity.timestamp_millis(), "channel": row.key() });
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json.to_string())
}

fn decode_cursor(cursor: &str) -> Option<(DateTime<Local>, String)> {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(cursor).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    Some((
        Local.timestamp_millis_opt(value.get("at")?.as_i64()?).single()?,
        value.get("channel")?.as_str()?.to_string(),
    ))
}

/// Whether the caller's list of this agent shows conversations of this kind.
pub(crate) fn may_list(
    s: &Services,
    who: &Principal,
    config: &AgentConfig,
    kind: ConversationKind,
) -> bool {
    match kind {
        ConversationKind::Webui => true,
        ConversationKind::Discord | ConversationKind::Telegram | ConversationKind::WhatsApp => {
            allows(who, config, AgentAction::ReadPlatformChats)
        }
        ConversationKind::Consultation => allows(who, config, AgentAction::EditConfig),
        // Conversations once held beside an app open as ordinary ones.
        ConversationKind::App => true,
    }
}

/// A platform conversation's title and place: its names when they are known, otherwise its id.
fn platform_names(
    kind: ConversationKind,
    channel: &str,
    names: Option<&NameBook>,
) -> (String, String) {
    let id = channel.split_once("__").map_or("", |(_, id)| id);
    if kind == ConversationKind::WhatsApp {
        let title = if id.ends_with("@g.us") {
            "WhatsApp group".to_string()
        } else if id.chars().all(|c| c.is_ascii_digit()) {
            format!("+{id}")
        } else {
            "WhatsApp chat".to_string()
        };
        return (title, "WhatsApp".to_string());
    }
    let (noun, platform) = if kind == ConversationKind::Discord {
        ("Discord channel", "Discord")
    } else {
        ("Telegram chat", "Telegram")
    };
    let found = slug_place(channel).and_then(|p| names.and_then(|n| n.names(&p)).cloned());
    let title = found
        .as_ref()
        .and_then(|n| n.conversation.clone())
        .unwrap_or_else(|| format!("{noun} {id}"));
    let place = found.and_then(|n| n.space).unwrap_or_else(|| platform.to_string());
    (title, place)
}

/// What to call a conversation that has no title of its own.
pub(crate) fn untitled(kind: ConversationKind, channel: &str, names: Option<&NameBook>) -> String {
    match kind {
        ConversationKind::Discord | ConversationKind::Telegram | ConversationKind::WhatsApp => {
            platform_names(kind, channel, names).0
        }
        ConversationKind::Consultation => {
            format!("Asked by {}", channel.strip_prefix("consultation__").unwrap_or(channel))
        }
        ConversationKind::Webui | ConversationKind::App => "Untitled".into(),
    }
}

/// The rows after `cursor` in `(last_activity, channel)` order, newest first, up to `limit`, and
/// whether there are more.
fn page_of(
    rows: &[ConversationRow],
    cursor: Option<&(DateTime<Local>, String)>,
    limit: usize,
) -> (Vec<ConversationRow>, bool) {
    let mut after: Vec<&ConversationRow> = rows
        .iter()
        .filter(|r| cursor.is_none_or(|(at, channel)| (r.last_activity, r.key().as_str()) < (*at, channel.as_str())))
        .collect();
    let more = after.len() > limit;
    after.truncate(limit);
    (after.into_iter().cloned().collect(), more)
}

/// The servers among `rows` whose names are known, by name, with how many are in each.
fn places_of(rows: &[ConversationRow], names: &NameBook) -> Vec<ConversationPlace> {
    let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
    for r in rows {
        if let Some(space) = space_of(&r.channel, names) {
            *counts.entry(space).or_default() += 1;
        }
    }
    counts.into_iter().map(|(name, count)| ConversationPlace { name, count }).collect()
}

fn space_of(channel: &str, names: &NameBook) -> Option<String> {
    slug_place(channel).and_then(|p| names.names(&p).and_then(|n| n.space.clone()))
}

/// Whether the channel's or its server's name holds `needle`, which is lowercase.
fn named(channel: &str, names: &NameBook, needle: &str) -> bool {
    slug_place(channel)
        .and_then(|p| names.names(&p).cloned())
        .is_some_and(|n| {
            [n.space, n.conversation]
                .into_iter()
                .flatten()
                .any(|name| name.to_lowercase().contains(needle))
        })
}

/// The agent's conversations on the WebUI (the caller's own), Discord and Telegram, newest
/// first. `q` searches titles and what was said, and asked for one platform its channel and
/// server names too.
pub async fn list(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    q: Option<&str>,
    channel: Option<ConversationKind>,
    cursor: Option<&str>,
    limit: Option<usize>,
) -> Result<ConversationPage, ServiceError> {
    list_where(s, who, agent_id, q, channel, None, cursor, limit, false).await
}

/// [`list`], and with `pinned_only` only the conversations the caller pinned. Counts and
/// `total` then count only those too.
#[allow(clippy::too_many_arguments)]
pub async fn list_where(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    q: Option<&str>,
    channel: Option<ConversationKind>,
    place: Option<&str>,
    cursor: Option<&str>,
    limit: Option<usize>,
    pinned_only: bool,
) -> Result<ConversationPage, ServiceError> {
    let storage = &s.deps().storage;
    let config = match storage.get_agent(agent_id).await {
        Ok(Some(config)) if can_view_agent(who, &config) => config,
        Ok(Some(_)) => return Err(ServiceError::Forbidden("Access denied".into())),
        Ok(None) => return Err(ServiceError::NotFound("agent not found".into())),
        Err(e) => return Err(ServiceError::Internal(e.to_string())),
    };
    let cursor = match cursor.map(decode_cursor) {
        Some(Some(c)) => Some(c),
        Some(None) => return Err(ServiceError::invalid("malformed cursor")),
        None => None,
    };
    let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);

    // One platform asked for: its names are looked up for every conversation, not just a page.
    let by_name = matches!(channel, Some(ConversationKind::Discord | ConversationKind::Telegram));
    let needle = q.map(|q| q.trim().to_lowercase()).filter(|q| !q.is_empty());
    let rows = storage
        .conversation_rows(agent_id, if by_name { None } else { q })
        .await
        .map_err(|e| ServiceError::Internal(e.to_string()))?;
    let pins: std::collections::HashSet<String> = storage
        .pinned_conversations(&who.user_id, agent_id)
        .await
        .map_err(|e| ServiceError::Internal(e.to_string()))?
        .into_iter()
        .collect();
    let rows: Vec<(ConversationKind, ConversationRow)> = rows
        .into_iter()
        .filter(|r| !pinned_only || pins.contains(&r.key()))
        .filter_map(|r| Some((kind_of(&r.channel, &who.username)?, r)))
        .filter(|(kind, _)| may_list(s, who, &config, *kind))
        // Side chats are listed only to who asks for them.
        .filter(|(kind, r)| {
            channel == Some(ConversationKind::App)
                || !(*kind == ConversationKind::App && r.channel.starts_with("http__"))
        })
        .collect();

    let mut book = None;
    let mut places = Vec::new();
    let mut rows = rows;
    if by_name {
        let of_kind: Vec<ConversationRow> = rows
            .iter()
            .filter(|(kind, _)| channel == Some(*kind))
            .map(|(_, r)| r.clone())
            .collect();
        let slugs: Vec<String> = of_kind.iter().filter_map(|r| slug_place(&r.channel)).collect();
        let names = NameBook::resolve_all(
            storage,
            &s.deps().integration_kinds,
            agent_id,
            &slugs.iter().map(String::as_str).collect::<Vec<_>>(),
            NAMES_DEADLINE,
        )
        .await;
        if channel == Some(ConversationKind::Discord) {
            places = places_of(&of_kind, &names);
        }
        if let Some(needle) = &needle {
            let said: std::collections::HashSet<String> = storage
                .conversation_rows(agent_id, q)
                .await
                .map_err(|e| ServiceError::Internal(e.to_string()))?
                .iter()
                .map(ConversationRow::key)
                .collect();
            rows.retain(|(_, r)| said.contains(&r.key()) || named(&r.channel, &names, needle));
        }
        book = Some(names);
    }

    let mut counts = ConversationCounts { all: rows.len(), ..Default::default() };
    for (kind, _) in &rows {
        match kind {
            ConversationKind::Webui => counts.webui += 1,
            ConversationKind::Discord => counts.discord += 1,
            ConversationKind::Telegram => counts.telegram += 1,
            ConversationKind::WhatsApp => counts.whatsapp += 1,
            ConversationKind::Consultation => counts.consultation += 1,
            ConversationKind::App => counts.app += 1,
        }
    }
    let wanted: Vec<ConversationRow> = rows
        .iter()
        .filter(|(kind, _)| channel.is_none_or(|c| c == *kind))
        .filter(|(_, r)| {
            place.is_none_or(|p| book.as_ref().and_then(|n| space_of(&r.channel, n)).as_deref() == Some(p))
        })
        .map(|(_, r)| r.clone())
        .collect();
    let total = wanted.len();
    let (page, more) = page_of(&wanted, cursor.as_ref(), limit);

    // Names for this page's Discord and Telegram conversations, looked up through the agent's
    // own connections and cached; what can't be found keeps its id.
    let names = match book {
        Some(names) => names,
        None => {
            NameBook::resolve(
                storage,
                &s.deps().integration_kinds,
                agent_id,
                page.iter().filter_map(|r| slug_place(&r.channel)).collect::<Vec<_>>().iter().map(String::as_str),
            )
            .await
        }
    };
    // The consulting agents' names, for "Asked by <name>"; a deleted one keeps its id.
    let mut consulting: std::collections::HashMap<String, String> = Default::default();
    for r in &page {
        if let Some(from) = r.channel.strip_prefix("consultation__")
            && !consulting.contains_key(from)
        {
            let name = match storage.get_agent(from).await {
                Ok(Some(config)) => config.name,
                _ => from.to_string(),
            };
            consulting.insert(from.to_string(), name);
        }
    }

    let items = page
        .iter()
        .filter_map(|r| {
            let kind = kind_of(&r.channel, &who.username)?;
            let (title, place) = match kind {
                ConversationKind::Webui => (
                    r.title.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| "Untitled".into()),
                    if r.topics > 1 { format!("topic {} of {}", r.latest_ordinal, r.topics) } else { "1 topic".into() },
                ),
                ConversationKind::Discord
                | ConversationKind::Telegram
                | ConversationKind::WhatsApp => platform_names(kind, &r.channel, Some(&names)),
                ConversationKind::Consultation => {
                    let from = r.channel.strip_prefix("consultation__").unwrap_or("");
                    let name = consulting.get(from).cloned().unwrap_or_else(|| from.to_string());
                    let place = if r.topics == 1 {
                        "1 consultation".into()
                    } else {
                        format!("{} consultations", r.topics)
                    };
                    (format!("Asked by {name}"), place)
                }
                ConversationKind::App => (
                    r.title.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| "Untitled".into()),
                    "App".into(),
                ),
            };
            Some(ConversationItem {
                channel: r.channel.clone(),
                kind,
                title,
                place,
                topics: r.topics,
                last_activity: r.last_activity,
                latest_topic: r.latest_topic.clone(),
                pinned: pins.contains(&r.key()),
            })
        })
        .collect();
    let next = more.then(|| page.last().map(encode_cursor)).flatten();

    Ok(ConversationPage { items, counts, total, next, places })
}

/// Pin one of the agent's conversations to the top of the caller's list, or unpin it. A WebUI
/// or app conversation is one topic of its channel, so it is named by both; elsewhere the
/// channel is enough and `topic` is ignored. Only a conversation the caller could list can be
/// pinned; a pin is theirs alone.
pub async fn set_pin(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    channel: &str,
    topic: Option<&str>,
    pinned: bool,
) -> Result<(), ServiceError> {
    let storage = &s.deps().storage;
    let config = match storage.get_agent(agent_id).await {
        Ok(Some(config)) if can_view_agent(who, &config) => config,
        Ok(Some(_)) => return Err(ServiceError::Forbidden("Access denied".into())),
        Ok(None) => return Err(ServiceError::NotFound("agent not found".into())),
        Err(e) => return Err(ServiceError::Internal(e.to_string())),
    };
    // Unpinning is always allowed, so a pin on something no longer visible can be cleared.
    if pinned {
        let visible = kind_of(channel, &who.username).is_some_and(|kind| may_list(s, who, &config, kind));
        if !visible {
            return Err(ServiceError::NotFound("conversation not found".into()));
        }
    }
    let topic = topic.unwrap_or("");
    if is_per_topic(channel) && topic.is_empty() {
        return Err(ServiceError::invalid("a WebUI or app conversation is named by its channel and its topic"));
    }
    storage
        .set_conversation_pin(&who.user_id, agent_id, &conversation_key(channel, topic), pinned)
        .await
        .map_err(|e| ServiceError::Internal(e.to_string()))
}

/// One conversation on Home's Recent list: the agent's conversation item, with the agent.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RecentConversation {
    pub agent_id: String,
    #[serde(flatten)]
    pub item: ConversationItem,
    /// A turn is running in this conversation now.
    pub working: bool,
    /// Where it opens in the WebUI.
    pub href: String,
}

/// Kinds Home lists under Recent: the person's own chats and the platform chats they may read.
/// Consultations and app conversations open elsewhere and are left out.
fn on_home(kind: ConversationKind) -> bool {
    !matches!(kind, ConversationKind::Consultation | ConversationKind::App)
}

/// The conversations the person had most recently, whichever agent they were with, newest
/// first. Each agent's list is read with the same rules as its conversation picker; `skip`
/// holds `(agent, topic)` pairs already shown elsewhere on Home.
pub async fn recent(
    s: &Services,
    who: &Principal,
    limit: usize,
    skip: &std::collections::HashSet<(String, String)>,
) -> Result<Vec<RecentConversation>, ServiceError> {
    let limit = limit.clamp(1, 10);
    let agents = super::overview::visible_agents(s, who).await?;
    let mut all: Vec<RecentConversation> = Vec::new();
    for (agent_id, _) in &agents {
        // A few extra per agent, so what is skipped still leaves `limit`.
        let page = match list(s, who, agent_id, None, None, None, Some(limit + skip.len())).await {
            Ok(page) => page,
            Err(ServiceError::Forbidden(_)) | Err(ServiceError::NotFound(_)) => continue,
            Err(e) => return Err(e),
        };
        for item in page.items.into_iter().filter(|i| on_home(i.kind)) {
            if skip.contains(&(agent_id.clone(), item.latest_topic.clone())) {
                continue;
            }
            let href = if item.latest_topic.is_empty() || item.kind != ConversationKind::Webui {
                format!("/{agent_id}/chat")
            } else {
                format!("/{agent_id}/chat/{}", item.latest_topic)
            };
            all.push(RecentConversation { agent_id: agent_id.clone(), item, working: false, href });
        }
    }
    all.sort_by(|a, b| b.item.last_activity.cmp(&a.item.last_activity).then(a.agent_id.cmp(&b.agent_id)));
    all.truncate(limit);

    let storage = &s.deps().storage;
    for r in &mut all {
        if r.item.kind != ConversationKind::Webui {
            continue;
        }
        let Some(channel) = webui_channel(&r.item.channel) else { continue };
        let topic = (!r.item.latest_topic.is_empty()).then(|| r.item.latest_topic.clone());
        r.working = storage
            .get_session_detail_by_topic(r.agent_id.clone(), channel, topic)
            .await
            .ok()
            .flatten()
            .is_some_and(|d| d.is_thinking);
    }
    Ok(all)
}

/// The channel of a WebUI conversation's slug, `http__{user}__{client}`.
fn webui_channel(slug: &str) -> Option<crate::schema::VizierChannelId> {
    let rest = slug.strip_prefix("http__")?;
    let (user, client) = rest.split_once("__")?;
    Some(crate::schema::VizierChannelId::HTTP(user.to_string(), client.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_leaves_out_consultations_and_apps() {
        assert!(on_home(ConversationKind::Webui));
        assert!(on_home(ConversationKind::Telegram));
        assert!(!on_home(ConversationKind::Consultation));
        assert!(!on_home(ConversationKind::App));
    }

    fn row(channel: &str, ms: i64) -> ConversationRow {
        ConversationRow {
            channel: channel.into(),
            topics: 1,
            last_activity: Local.timestamp_millis_opt(ms).single().unwrap(),
            latest_topic: String::new(),
            latest_ordinal: 1,
            title: None,
        }
    }

    #[test]
    fn a_webui_conversation_is_only_its_owners() {
        assert_eq!(kind_of("http__ana__vizier-webui", "ana"), Some(ConversationKind::Webui));
        assert_eq!(kind_of("http__rio__vizier-webui", "ana"), None);
        assert_eq!(kind_of("http__ana__vizier-webui-ap_1", "ana"), Some(ConversationKind::App));
        assert_eq!(kind_of("http__rio__vizier-webui-ap_1", "ana"), None);
        assert_eq!(kind_of("http__anabel__x", "ana"), None, "a longer username is not a prefix match");
        assert_eq!(kind_of("http__ana__x", ""), None, "a caller with no name has no WebUI conversations");
        assert_eq!(kind_of("discord__1", "ana"), Some(ConversationKind::Discord));
        assert_eq!(kind_of("telegram__-9", "ana"), Some(ConversationKind::Telegram));
        assert_eq!(kind_of("whatsapp__628111", "ana"), Some(ConversationKind::WhatsApp));
        assert_eq!(kind_of("task__x__1", "ana"), None);
        assert_eq!(kind_of("consultation__support", "ana"), Some(ConversationKind::Consultation));
        assert_eq!(kind_of("workspace__w1", "ana"), None);
        assert_eq!(kind_of("app__ana__ap_1", "ana"), Some(ConversationKind::App));
        assert_eq!(kind_of("app__rio__ap_1", "ana"), None);
    }

    #[test]
    fn a_removed_project_session_is_never_listed() {
        assert_eq!(
            kind_of("project__ana__p3xY9aQ2mZ", "ana"),
            None,
            "a project session must not appear in the picker, counts or search"
        );
        // An ordinary WebUI channel is unchanged.
        assert_eq!(kind_of("http__ana__vizier-webui", "ana"), Some(ConversationKind::Webui));
    }

    #[test]
    fn pages_continue_after_the_cursor_without_skipping_ties() {
        // Newest first; two share an instant and are ordered by channel, descending.
        let all = vec![row("d__3", 300), row("d__2", 200), row("d__1", 200), row("d__0", 100)];
        let (first, more) = page_of(&all, None, 2);
        assert_eq!(first.iter().map(|r| r.channel.as_str()).collect::<Vec<_>>(), ["d__3", "d__2"]);
        assert!(more);
        let cursor = decode_cursor(&encode_cursor(first.last().unwrap())).unwrap();
        let (second, more) = page_of(&all, Some(&cursor), 2);
        assert_eq!(second.iter().map(|r| r.channel.as_str()).collect::<Vec<_>>(), ["d__1", "d__0"]);
        assert!(!more);
    }

    #[test]
    fn a_bad_cursor_is_none() {
        assert!(decode_cursor("???").is_none());
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;
    use crate::integrations::kind::ConversationNames;

    fn row(channel: &str) -> ConversationRow {
        ConversationRow {
            channel: channel.into(),
            title: None,
            topics: 1,
            last_activity: crate::time::from_millis_opt(0).unwrap(),
            latest_topic: String::new(),
            latest_ordinal: 1,
        }
    }

    #[test]
    fn channels_are_found_and_grouped_by_their_names() {
        let names = |space: &str, conversation: &str| ConversationNames {
            space: Some(space.into()),
            conversation: Some(conversation.into()),
        };
        let book = NameBook::of([
            ("discord:1".to_string(), names("Vizier Lab", "#general")),
            ("discord:2".to_string(), names("Vizier Lab", "#research")),
        ]);
        let rows = [row("discord__1"), row("discord__2"), row("discord__3")];
        assert_eq!(places_of(&rows, &book), [ConversationPlace { name: "Vizier Lab".into(), count: 2 }]);
        assert!(named("discord__1", &book, "gener"));
        assert!(named("discord__2", &book, "vizier"));
        assert!(!named("discord__3", &book, "vizier"));
    }
}
