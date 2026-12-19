//! Conversations in and out of an archive.
//!
//! Each conversation is `history/<n>.jsonl`: a first line with its title and where it was held,
//! then one line per message. Authors travel as the names they had, never as user ids, which
//! mean nothing on another install. Tool calls and thinking are left out; the words remain.

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

use crate::auth::Principal;
use crate::dependencies::VizierDependencies;
use crate::schema::{
    SessionHistoryContent, VizierChannelId, VizierRequest, VizierRequestContent, VizierResponse,
    VizierResponseContent, VizierSession, VizierSessionDetail,
};
use crate::storage::{history::HistoryStorage, session::SessionStorage};

use super::archive::{AgentFile, ArchiveWriter};
use super::{Part, PartSize};

/// The first line of a conversation file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationHead {
    pub title: String,
    /// RFC 3339.
    pub started_at: String,
    /// Where it was held, in words: "Chat", "Discord", "Telegram".
    pub channel_label: String,
}

/// One message of a conversation file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageLine {
    /// RFC 3339.
    pub at: String,
    /// `user` or `agent`.
    pub role: String,
    /// The writer's name; `None` for the agent.
    pub author: Option<String>,
    pub content: String,
}

/// The conversations people had with the agent, by where they were held. Its own work (tasks,
/// triggers, dreams, reflections, subagents) isn't a conversation and stays.
fn label(channel: &VizierChannelId) -> Option<&'static str> {
    match channel {
        VizierChannelId::HTTP(..) => Some("Chat"),
        VizierChannelId::App(..) => Some("App"),
        VizierChannelId::DiscordChanel(_) => Some("Discord"),
        VizierChannelId::TelegramChannel(_) => Some("Telegram"),
        VizierChannelId::WhatsApp(_) => Some("WhatsApp"),
        _ => None,
    }
}

async fn conversations(deps: &VizierDependencies, agent_id: &str) -> Result<Vec<VizierSessionDetail>> {
    let list = deps.storage.get_session_list(agent_id.to_string(), None).await?;
    Ok(list.into_iter().filter(|d| label(&d.channel).is_some()).collect())
}

fn line_of(entry: &SessionHistoryContent) -> Option<(&'static str, Option<String>, String)> {
    match entry {
        SessionHistoryContent::Request(request) => match &request.content {
            VizierRequestContent::Chat(text) | VizierRequestContent::Prompt(text) => {
                Some(("user", Some(request.user.clone()), text.clone()))
            }
            _ => None,
        },
        SessionHistoryContent::Response(response) => match &response.content {
            VizierResponseContent::Message { content, .. } => Some(("agent", None, content.clone())),
            _ => None,
        },
        SessionHistoryContent::AssistantMessage(text) => Some(("agent", None, text.clone())),
        _ => None,
    }
}

pub async fn write(deps: &VizierDependencies, agent_id: &str, writer: &mut ArchiveWriter) -> Result<()> {
    // Each file is one conversation, so `add` counts them.
    let mut n = 0u64;
    for detail in conversations(deps, agent_id).await? {
        let session = VizierSession(agent_id.to_string(), detail.channel.clone(), detail.topic.clone());
        let entries = deps.storage.list_session_history(session, None, None, None).await?;
        let lines: Vec<MessageLine> = entries
            .iter()
            .filter_map(|e| {
                line_of(&e.content).map(|(role, author, content)| MessageLine {
                    at: e.timestamp.to_rfc3339(),
                    role: role.into(),
                    author,
                    content,
                })
            })
            .collect();
        let Some(first) = lines.first() else { continue };
        n += 1;
        let head = ConversationHead {
            title: detail.title.clone(),
            started_at: first.at.clone(),
            channel_label: label(&detail.channel).unwrap_or("Chat").into(),
        };
        let mut out = serde_json::to_string(&head)?;
        out.push('\n');
        for line in &lines {
            out.push_str(&serde_json::to_string(line)?);
            out.push('\n');
        }
        writer.add(&format!("history/{n}.jsonl"), out.as_bytes(), Some(Part::History))?;
    }
    Ok(())
}

pub async fn size(deps: &VizierDependencies, agent_id: &str) -> Result<PartSize> {
    Ok(PartSize { count: conversations(deps, agent_id).await?.len() as u64, bytes: 0 })
}

/// How many people other than `user_id` wrote in the agent's conversations, for the export's
/// warning that their words go with the file.
pub async fn other_authors(deps: &VizierDependencies, agent_id: &str, user_id: &str) -> Result<u64> {
    use crate::storage::user::UserStorage;
    let username = deps.storage.get_user_by_id(user_id).await?.map(|u| u.username);
    let mut others = std::collections::HashSet::new();
    for detail in conversations(deps, agent_id).await? {
        let session = VizierSession(agent_id.to_string(), detail.channel.clone(), detail.topic.clone());
        for entry in deps.storage.list_session_history(session, None, None, None).await? {
            if let Some(("user", Some(author), _)) = line_of(&entry.content)
                && Some(&author) != username.as_ref()
            {
                others.insert(author);
            }
        }
    }
    Ok(others.len() as u64)
}

/// Writes the file's conversations under `agent_id`, as chats of the importer's that keep each
/// message's time and author.
pub async fn import(deps: &VizierDependencies, who: &Principal, agent_id: &str, file: &mut AgentFile) -> Result<()> {
    let mut names = file.names_under(Part::History.dir());
    names.sort();
    for name in names {
        let bytes = file.read(&name)?;
        let text = std::str::from_utf8(&bytes).with_context(|| format!("{name} isn't text"))?;
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let head: ConversationHead =
            serde_json::from_str(lines.next().ok_or_else(|| anyhow!("{name} is empty"))?).with_context(|| format!("the first line of {name}"))?;
        let mut entries = Vec::new();
        for (i, line) in lines.enumerate() {
            let message: MessageLine = serde_json::from_str(line).with_context(|| format!("line {} of {name}", i + 2))?;
            let at = chrono::DateTime::parse_from_rfc3339(&message.at)
                .with_context(|| format!("the time on line {} of {name}", i + 2))?
                .with_timezone(&chrono::Local);
            let content = if message.role == "agent" {
                SessionHistoryContent::Response(VizierResponse {
                    timestamp: at,
                    content: VizierResponseContent::Message { content: message.content, stats: None },
                    ..Default::default()
                })
            } else {
                SessionHistoryContent::Request(VizierRequest {
                    timestamp: at,
                    // A name label only: the old install's people aren't this one's.
                    user: message.author.unwrap_or_else(|| "someone".into()),
                    content: VizierRequestContent::Chat(message.content),
                    ..Default::default()
                })
            };
            entries.push((at, content));
        }
        let channel = VizierChannelId::HTTP(who.username.clone(), "vizier-webui".into());
        let topic = Some(format!("imported-{}", uuid::Uuid::new_v4().simple()));
        let session = VizierSession(agent_id.to_string(), channel.clone(), topic.clone());
        let title = if head.channel_label == "Chat" { head.title } else { format!("{} ({})", head.title, head.channel_label) };
        deps.storage
            .save_session_detail(VizierSessionDetail { agent_id: agent_id.to_string(), channel, topic, title, is_thinking: false })
            .await?;
        deps.storage.import_session_history(session, entries).await?;
    }
    Ok(())
}
