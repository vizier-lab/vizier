//! The Learning page: what the agent learned from chats and what its dreams did with that, in
//! one list. Reading it needs permission to edit the agent, and it cannot be edited.

use std::collections::HashMap;

use chrono::{DateTime, Local};
use serde::Serialize;

use super::{
    ServiceError, Services,
    dream::{all_cycles, editable_agent, price_cycles},
};
use crate::{
    access::{AgentAction, allows},
    auth::Principal,
    schema::{
        APP_CHANNEL_PREFIX, AgentConfig, DreamStage, VizierChannelId, VizierSession,
        dream_journal::{ChangeKind as DreamKind, DreamCycle, DreamCycleState},
        learning::{ChangeAction, ChangeKind, LearningChange, LearningEntry},
        usage::UsageActivity,
    },
    storage::{
        custom_tool::CustomToolStorage,
        dream_journal::DreamJournalStorage,
        learning::LearningStorage,
        memory::MemoryStorage,
        task::TaskStorage,
        usage::{UsageGrouping, UsageQuery, UsageStorage},
    },
    usage::{Pricer, saved_entries},
};

const DEFAULT_LIMIT: usize = 20;
const MAX_LIMIT: usize = 50;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct LearningPage {
    /// Newest first.
    pub items: Vec<LearningItem>,
    /// Pass as `before` for the next page; `null` at the end.
    pub next: Option<DateTime<Local>>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LearningItem {
    Reflection(ReflectionItem),
    Dream(DreamItem),
}

impl LearningItem {
    fn at(&self) -> DateTime<Local> {
        match self {
            Self::Reflection(item) => item.at,
            Self::Dream(item) => item.started_at,
        }
    }
}

/// What the agent saved or noticed after one chat.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ReflectionItem {
    pub id: String,
    pub at: DateTime<Local>,
    /// `null` when you may not open the chat, or it was deleted.
    pub chat: Option<LearningChat>,
    pub learned: Vec<String>,
    /// Seen, but not acted on.
    pub noticed: Vec<String>,
    pub changes: Vec<LearningItemChange>,
    /// `null` until a dream reviewed the entry.
    pub reviewed: Option<LearningReview>,
    pub cost_usd: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct LearningChat {
    pub title: String,
    /// `http`, `app`, `discord`, `telegram` or `whatsapp`.
    pub channel: String,
    /// Where the WebUI opens it.
    pub href: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct LearningReview {
    pub cycle_id: String,
    pub at: Option<DateTime<Local>>,
}

/// One thing that was changed.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct LearningItemChange {
    #[serde(flatten)]
    pub change: LearningChange,
    /// Whether it is still there to open.
    pub exists: bool,
}

/// One dream.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct DreamItem {
    pub cycle_id: String,
    pub started_at: DateTime<Local>,
    pub ended_at: Option<DateTime<Local>>,
    pub state: DreamCycleState,
    /// Journal entries it reviewed.
    pub reviewed_entries: usize,
    /// Chats a dream from before the journal read.
    pub sessions_read: usize,
    pub duration_ms: Option<u64>,
    /// The dream's closing text, or why it stopped.
    pub report: Option<String>,
    pub changes: Vec<LearningItemChange>,
    /// Changes left out of `changes`.
    pub more: u32,
    pub model: Option<String>,
    pub cost_usd: Option<f64>,
}

fn internal(e: impl std::fmt::Display) -> ServiceError {
    ServiceError::Internal(e.to_string())
}

/// Reflections and dreams written before `before`, newest first.
pub async fn page(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    before: Option<DateTime<Local>>,
    limit: Option<usize>,
) -> Result<LearningPage, ServiceError> {
    let config = editable_agent(s, who, agent_id).await?;
    let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);

    let entries = s
        .deps()
        .storage
        .learning_entries(agent_id, before, limit + 1)
        .await
        .map_err(internal)?;
    let mut cycles = all_cycles(s, agent_id).await;
    if let Some(before) = before {
        cycles.retain(|cycle| cycle.started_at < before);
    }
    cycles.truncate(limit + 1);

    // Which of both make the page, before anything is looked up for them.
    let mut times: Vec<_> = entries
        .iter()
        .map(|entry| entry.created_at)
        .chain(cycles.iter().map(|cycle| cycle.started_at))
        .collect();
    times.sort_by(|a, b| b.cmp(a));
    let next = (times.len() > limit).then(|| times[limit - 1]);
    let on_page = |at: DateTime<Local>| next.is_none_or(|last| at >= last);
    let entries: Vec<_> = entries.into_iter().filter(|e| on_page(e.created_at)).collect();
    cycles.retain(|cycle| on_page(cycle.started_at));
    price_cycles(s, agent_id, &mut cycles).await;

    let mut there = Existing::default();
    let mut items = reflection_items(s, who, &config, agent_id, entries, &mut there).await?;
    items.extend(dream_items(s, agent_id, cycles, &mut there).await?);
    items.sort_by_key(|item| std::cmp::Reverse(item.at()));

    Ok(LearningPage { items, next })
}

/// One reflection's entry.
pub async fn entry(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    entry_id: &str,
) -> Result<LearningItem, ServiceError> {
    let config = editable_agent(s, who, agent_id).await?;
    let found = s
        .deps()
        .storage
        .learning_entry(agent_id, entry_id)
        .await
        .map_err(internal)?
        .ok_or_else(|| ServiceError::NotFound(format!("entry {entry_id} not found")))?;
    let mut there = Existing::default();
    let mut items =
        reflection_items(s, who, &config, agent_id, vec![found], &mut there).await?;
    items.pop().ok_or_else(|| internal("the entry was not built"))
}

async fn reflection_items(
    s: &Services,
    who: &Principal,
    config: &AgentConfig,
    agent_id: &str,
    entries: Vec<LearningEntry>,
    there: &mut Existing,
) -> Result<Vec<LearningItem>, ServiceError> {
    let costs = reflection_costs(s, agent_id, &entries).await;
    let mut items = Vec::with_capacity(entries.len());
    for entry in entries {
        let changes = s
            .deps()
            .storage
            .learning_changes(agent_id, &entry.id)
            .await
            .map_err(internal)?;
        items.push(LearningItem::Reflection(ReflectionItem {
            chat: chat_of(s, who, config, &entry.session).await,
            changes: there.check(s, agent_id, collapsed(changes)).await,
            reviewed: entry.reviewed_by.map(|cycle_id| LearningReview {
                cycle_id,
                at: entry.reviewed_at,
            }),
            cost_usd: costs.get(&entry.id).copied(),
            id: entry.id,
            at: entry.created_at,
            learned: entry.learned,
            noticed: entry.noticed,
        }));
    }
    Ok(items)
}

/// The chat `who` can open from an entry. `None` for one they may not open and for one that is
/// gone, so the two look the same.
async fn chat_of(
    s: &Services,
    who: &Principal,
    config: &AgentConfig,
    session: &VizierSession,
) -> Option<LearningChat> {
    let VizierSession(agent_id, channel, topic) = session;
    let slug = channel.to_slug();
    let storage = &s.deps().storage;
    let topic = topic.as_deref();
    let platform = |kind: &'static str, fallback: &'static str| {
        allows(who, config, AgentAction::ReadPlatformChats).then(|| {
            let href = format!("/{agent_id}/chat/read?channel={slug}");
            (kind, fallback, href)
        })
    };

    let (kind, fallback, href) = match channel {
        VizierChannelId::HTTP(owner, channel_id) if *owner == who.username => {
            let mut href = match topic {
                Some(topic) => format!("/{agent_id}/chat/{topic}"),
                None => format!("/{agent_id}/chat"),
            };
            if channel_id != "vizier-webui" {
                href.push_str(&format!("?channel={channel_id}"));
            }
            ("http", "Chat", href)
        }
        VizierChannelId::App(owner, app_id) if *owner == who.username => {
            let channel_id = format!("{APP_CHANNEL_PREFIX}{app_id}");
            super::topics::authorize_web_channel(s, who, &channel_id)
                .await
                .ok()?;
            let href = match topic {
                Some(topic) => format!("/apps/{app_id}/{topic}"),
                None => format!("/apps/{app_id}"),
            };
            ("app", "App chat", href)
        }
        VizierChannelId::DiscordChanel(_) => platform("discord", "Discord channel")?,
        VizierChannelId::TelegramChannel(_) => platform("telegram", "Telegram chat")?,
        VizierChannelId::WhatsApp(_) => platform("whatsapp", "WhatsApp chat")?,
        _ => return None,
    };

    // A web or app chat is gone with its detail row; a platform's with its history.
    let exists = match kind {
        "http" | "app" => storage.session_detail_exists(agent_id, &slug, topic).await,
        _ => storage.conversation_exists(agent_id, &slug, topic).await,
    };
    if !exists.unwrap_or(false) {
        return None;
    }
    let title = storage.session_title(agent_id, &slug, topic).await;
    Some(LearningChat {
        title: title.ok().flatten().unwrap_or_else(|| fallback.to_string()),
        channel: kind.to_string(),
        href,
    })
}

/// One line per thing changed, however many times it was written: what it came to.
fn collapsed(changes: Vec<LearningChange>) -> Vec<LearningChange> {
    let mut lines: Vec<LearningChange> = vec![];
    for change in changes {
        let same = lines.iter_mut().find(|line| {
            line.kind == change.kind && line.bundle == change.bundle && line.name == change.name
        });
        match same {
            Some(line) => {
                if !(line.action == ChangeAction::Created && change.action == ChangeAction::Updated)
                {
                    line.action = change.action;
                }
                line.seq = change.seq;
            }
            None => lines.push(change),
        }
    }
    lines
}

/// What still exists, looked up once per page.
#[derive(Default)]
struct Existing(HashMap<(ChangeKind, String, String), bool>);

impl Existing {
    async fn check(
        &mut self,
        s: &Services,
        agent_id: &str,
        changes: Vec<LearningChange>,
    ) -> Vec<LearningItemChange> {
        let storage = &s.deps().storage;
        let mut out = Vec::with_capacity(changes.len());
        for change in changes {
            let key = (change.kind, change.bundle.clone(), change.name.clone());
            let exists = match self.0.get(&key) {
                Some(exists) => *exists,
                None => {
                    let (name, bundle) = (change.name.clone(), change.bundle.clone());
                    // A failed lookup leaves the link: its page says what is wrong.
                    let exists = match change.kind {
                        ChangeKind::Memory => storage
                            .get_memory_detail(agent_id.to_string(), Some(bundle), name)
                            .await
                            .map(|memory| memory.is_some()),
                        ChangeKind::Function => storage
                            .get_custom_tool(agent_id, &name)
                            .await
                            .map(|tool| tool.is_some()),
                        ChangeKind::Task => storage
                            .get_task(agent_id.to_string(), name)
                            .await
                            .map(|task| task.is_some()),
                        // Skills are folders; a removed one says so on its page.
                        ChangeKind::Skill => Ok(true),
                    }
                    .unwrap_or(true);
                    self.0.insert(key, exists);
                    exists
                }
            };
            out.push(LearningItemChange { change, exists });
        }
        out
    }
}

async fn dream_items(
    s: &Services,
    agent_id: &str,
    cycles: Vec<DreamCycle>,
    there: &mut Existing,
) -> Result<Vec<LearningItem>, ServiceError> {
    let storage = &s.deps().storage;
    let reviewed = storage
        .learning_reviewed_counts(agent_id)
        .await
        .map_err(internal)?;
    let mut items = Vec::with_capacity(cycles.len());
    for cycle in cycles {
        let journal = storage
            .list_dream_entries_by_cycle(agent_id.to_string(), &cycle.cycle_id, None)
            .await
            .map_err(internal)?;
        // Why it stopped, else what the last stage said.
        let report = journal
            .iter()
            .rev()
            .find(|entry| entry.failed)
            .or_else(|| {
                journal
                    .iter()
                    .rev()
                    .find(|entry| entry.stage != DreamStage::Extraction)
            })
            .map(|entry| entry.content.clone());
        let durations: Vec<u64> = journal.iter().filter_map(|e| e.duration_ms).collect();

        let mut changes: Vec<LearningChange> = cycle
            .changes
            .iter()
            .filter_map(|change| {
                Some(LearningChange {
                    kind: ChangeKind::Memory,
                    action: match change.kind {
                        DreamKind::Wrote => ChangeAction::Created,
                        DreamKind::Removed => ChangeAction::Deleted,
                        DreamKind::Revised | DreamKind::Core => ChangeAction::Updated,
                    },
                    bundle: change.bundle.clone()?,
                    name: change.path.clone()?,
                    seq: change.seq,
                })
            })
            .collect();
        let functions = storage
            .list_dream_function_versions(agent_id.to_string(), &cycle.cycle_id)
            .await
            .map_err(internal)?;
        changes.extend(functions.into_iter().map(|(name, seq)| LearningChange {
            kind: ChangeKind::Function,
            action: match seq {
                1 => ChangeAction::Created,
                _ => ChangeAction::Updated,
            },
            bundle: String::new(),
            name,
            seq,
        }));

        items.push(LearningItem::Dream(DreamItem {
            reviewed_entries: reviewed.get(&cycle.cycle_id).copied().unwrap_or(0),
            sessions_read: cycle.sessions_read,
            duration_ms: (!durations.is_empty()).then(|| durations.iter().sum()),
            report,
            changes: there.check(s, agent_id, collapsed(changes)).await,
            cycle_id: cycle.cycle_id,
            started_at: cycle.started_at,
            ended_at: cycle.ended_at,
            state: cycle.state,
            more: cycle.more,
            model: cycle.model,
            cost_usd: cycle.cost_usd,
        }));
    }
    Ok(items)
}

/// What each entry's reflection cost, from the usage rows its conversation wrote.
async fn reflection_costs(
    s: &Services,
    agent_id: &str,
    entries: &[LearningEntry],
) -> HashMap<String, f64> {
    let mut costs = HashMap::new();
    let Some(from) = entries.iter().map(|e| e.created_at).min() else {
        return costs;
    };
    let query = UsageQuery {
        agent_id: agent_id.to_string(),
        // A reflection is written after its calls, retries included.
        start: from - chrono::Duration::days(1),
        end: crate::time::now() + chrono::Duration::minutes(1),
        activity: Some(UsageActivity::Reflection),
        kind: None,
        conversation: None,
    };
    let storage = &s.deps().storage;
    let Ok(groups) = storage.usage_groups(&query, UsageGrouping::Conversation).await else {
        return costs;
    };
    let mut pricer = Pricer::with_entries(&s.deps().catalogue, saved_entries(storage).await);
    for group in &groups {
        let Some(topic) = group.topic.as_deref() else {
            continue;
        };
        if entries.iter().any(|e| e.id == topic)
            && let Some(cost) = pricer.group_cost(group)
        {
            *costs.entry(topic.to_string()).or_default() += cost;
        }
    }
    costs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        schema::{
            Preset, SessionHistoryContent, Share, VizierSessionDetail,
            dream_journal::DreamJournalEntry,
        },
        storage::{
            agent::AgentStorage, history::HistoryStorage, learning::Finished,
            session::SessionStorage,
        },
    };

    /// `mo` manages every agent of the instance; the others have no such permission.
    fn person(name: &str) -> Principal {
        let permissions = match name {
            "mo" => vec![crate::access::perm::MANAGE_ALL.to_string()],
            _ => vec![],
        };
        let role = crate::storage::user::Role {
            role_id: "r".into(),
            name: "r".into(),
            permissions: permissions.clone(),
            is_system: false,
            created_at: crate::time::now(),
            models: None,
        };
        Principal {
            user_id: name.into(),
            username: name.into(),
            permissions,
            role,
            method: crate::auth::AuthMethod::Jwt,
        }
    }

    /// `ana`'s agent, shared in full with `bob`, which does not let them read its journal.
    async fn setup() -> (Services, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let deps = crate::dependencies::VizierDependencies::new(
            crate::config::VizierConfig::with_workspace(dir.path().to_path_buf()),
        )
        .await
        .unwrap();
        let mut config = crate::tests_support::agent_config("atlas");
        config.owner_id = Some("ana".into());
        config.shared_to = vec![Share::new("bob", Preset::Full)];
        deps.storage.create_agent("atlas", &config).await.unwrap();
        (Services::new(deps), dir)
    }

    fn web(user: &str, topic: &str) -> VizierSession {
        VizierSession(
            "atlas".into(),
            VizierChannelId::HTTP(user.into(), "vizier-webui".into()),
            Some(topic.into()),
        )
    }

    async fn write(s: &Services, id: &str, session: &VizierSession) {
        let storage = &s.deps().storage;
        let now = crate::time::now();
        storage.learning_make_due(session, now).await.unwrap();
        storage.learning_claim(session, now).await.unwrap().unwrap();
        let entry = LearningEntry {
            id: id.into(),
            agent_id: "atlas".into(),
            session: session.clone(),
            learned: vec![format!("from {id}")],
            noticed: vec![],
            created_at: now,
            reviewed_by: None,
            reviewed_at: None,
        };
        let finished = Finished {
            reflected_seq: 1,
            entry: Some(entry),
            more_left: false,
        };
        storage.learning_finish(session, finished, now).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }

    async fn titled(s: &Services, session: &VizierSession, title: &str) {
        let VizierSession(agent_id, channel, topic) = session.clone();
        let detail = VizierSessionDetail {
            agent_id,
            channel,
            topic,
            title: title.into(),
            is_thinking: false,
        };
        s.deps().storage.save_session_detail(detail).await.unwrap();
    }

    /// The chat of each entry of a page, by the entry's id.
    async fn chats(s: &Services, who: &str) -> Vec<(String, Option<(String, String)>)> {
        let page = page(s, &person(who), "atlas", None, None).await.unwrap();
        page.items
            .into_iter()
            .filter_map(|item| match item {
                LearningItem::Reflection(item) => {
                    Some((item.id, item.chat.map(|c| (c.title, c.href))))
                }
                LearningItem::Dream(_) => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn learning_a_chat_shows_only_to_who_may_open_it() {
        let (s, _dir) = setup().await;
        let discord = VizierSession("atlas".into(), VizierChannelId::DiscordChanel(7), None);
        titled(&s, &web("ana", "a1"), "Release prep").await;
        titled(&s, &web("bob", "b1"), "Bob's chat").await;
        let said = SessionHistoryContent::AssistantMessage("hi".into());
        s.deps()
            .storage
            .save_session_history(discord.clone(), said)
            .await
            .unwrap();
        write(&s, "discord", &discord).await;
        // Deleted since: no detail row.
        write(&s, "deleted", &web("ana", "gone")).await;
        write(&s, "bobs", &web("bob", "b1")).await;
        write(&s, "anas", &web("ana", "a1")).await;

        let ana = chats(&s, "ana").await;
        let own = ("Release prep".to_string(), "/atlas/chat/a1".to_string());
        let channel = (
            "Discord channel".to_string(),
            "/atlas/chat/read?channel=discord__7".to_string(),
        );
        assert_eq!(
            ana,
            [
                ("anas".to_string(), Some(own)),
                ("bobs".to_string(), None),
                ("deleted".to_string(), None),
                ("discord".to_string(), Some(channel)),
            ]
        );
        // A manager reads the journal, and only their own web chats open.
        write(&s, "mos", &web("mo", "m1")).await;
        titled(&s, &web("mo", "m1"), "Mo's chat").await;
        let mo = chats(&s, "mo").await;
        let open: Vec<_> = mo.iter().filter(|(_, c)| c.is_some()).map(|(id, _)| id.as_str()).collect();
        assert_eq!(open, ["mos", "discord"]);

        let refused = page(&s, &person("bob"), "atlas", None, None).await;
        assert!(matches!(refused, Err(ServiceError::Forbidden(_))));
        let refused = entry(&s, &person("bob"), "atlas", "anas").await;
        assert!(matches!(refused, Err(ServiceError::Forbidden(_))));
        let missing = entry(&s, &person("ana"), "atlas", "nope").await;
        assert!(matches!(missing, Err(ServiceError::NotFound(_))));
    }

    #[tokio::test]
    async fn learning_reflections_and_dreams_share_one_timeline() {
        let (s, _dir) = setup().await;
        write(&s, "first", &web("ana", "a1")).await;
        s.deps()
            .storage
            .save_dream_entry(DreamJournalEntry {
                id: "d".into(),
                dream_cycle_id: "cycle".into(),
                agent_id: "atlas".into(),
                timestamp: crate::time::now(),
                stage: DreamStage::Review,
                source_sessions: vec![],
                session_context: None,
                content: "Tidied.".into(),
                duration_ms: Some(1500),
                provider_used: None,
                model_used: None,
                failed: false,
            })
            .await
            .unwrap();
        s.deps()
            .storage
            .learning_mark_reviewed("atlas", &["first".into()], "cycle", crate::time::now())
            .await
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
        write(&s, "second", &web("ana", "a1")).await;

        let who = person("ana");
        let top = page(&s, &who, "atlas", None, Some(2)).await.unwrap();
        let [LearningItem::Reflection(newest), LearningItem::Dream(dream)] = &top.items[..] else {
            panic!("{:?}", top.items);
        };
        assert_eq!(newest.id, "second");
        assert!(newest.reviewed.is_none());
        assert_eq!(dream.report.as_deref(), Some("Tidied."));
        assert_eq!((dream.reviewed_entries, dream.duration_ms), (1, Some(1500)));

        let older = page(&s, &who, "atlas", top.next, Some(2)).await.unwrap();
        let [LearningItem::Reflection(oldest)] = &older.items[..] else {
            panic!("{:?}", older.items);
        };
        assert_eq!(oldest.reviewed.as_ref().unwrap().cycle_id, "cycle");
        assert!(older.next.is_none());
    }

    #[test]
    fn learning_one_line_per_thing_however_often_it_was_written() {
        let change = |action, name: &str, seq| LearningChange {
            kind: ChangeKind::Memory,
            action,
            bundle: "work".into(),
            name: name.into(),
            seq,
        };
        use ChangeAction::{Created, Deleted, Updated};
        let lines = collapsed(vec![
            change(Created, "new", 1),
            change(Updated, "old", 4),
            change(Updated, "new", 2),
            change(Deleted, "old", 5),
        ]);
        assert_eq!(lines, [change(Created, "new", 2), change(Deleted, "old", 5)]);
    }
}
