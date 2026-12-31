//! Conversations in and out of an archive.
//!
//! Each conversation is `history/<n>.jsonl`: a first line with its title and where it was held,
//! then one line per message. Authors travel as the names they had, never as user ids, which
//! mean nothing on another install. Tool calls and thinking are left out; the words remain.
//!
//! The files of a conversation go with it, as `chat-files/<n>`: what its messages carry, and
//! what the agent saved while it worked. They sit outside `history/`, where every file is a
//! conversation, so an older Vizier still reads the words and ignores the files.

use std::collections::HashMap;

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

use crate::auth::Principal;
use crate::dependencies::VizierDependencies;
use crate::file_manager::UPLOAD_URL;
use crate::schema::{
    SessionFileRecord, SessionHistoryContent, VizierAttachment, VizierAttachmentContent, VizierChannelId, VizierRequest, VizierRequestContent, VizierResponse,
    VizierResponseContent, VizierSession, VizierSessionDetail,
};
use crate::storage::{history::HistoryStorage, session::SessionStorage, session_file::SessionFileStorage};

use super::archive::{AgentFile, ArchiveWriter};
use super::{Part, PartSize};

const CHAT_FILES: &str = "chat-files/";

/// The first line of a conversation file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationHead {
    pub title: String,
    /// RFC 3339.
    pub started_at: String,
    /// Where it was held, in words: "Chat", "Discord", "Telegram".
    pub channel_label: String,
    /// The files the conversation holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<HeldFile>,
}

/// One file a conversation holds, sent or saved by the agent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeldFile {
    pub name: String,
    pub mime_type: String,
    /// RFC 3339.
    pub added_at: String,
    /// Who sent it, by name; `None` for the agent.
    #[serde(default)]
    pub sender: Option<String>,
    /// The message it arrived with, counted from 0.
    #[serde(default)]
    pub message: Option<usize>,
    /// Where its bytes are in the archive.
    pub file: String,
}

/// A file a message carries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageFile {
    pub name: String,
    /// Where its bytes are in the archive.
    pub file: String,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<MessageFile>,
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
            VizierRequestContent::AudioChat(_, said) | VizierRequestContent::AudioPrompt(_, said) => {
                Some(("user", Some(request.user.clone()), said.clone().unwrap_or_default()))
            }
            _ => None,
        },
        SessionHistoryContent::Response(response) => match &response.content {
            VizierResponseContent::Message { content, .. } => Some(("agent", None, content.clone())),
            VizierResponseContent::AudioReply(_, said, _) => Some(("agent", None, said.clone().unwrap_or_default())),
            _ => None,
        },
        SessionHistoryContent::AssistantMessage(text) => Some(("agent", None, text.clone())),
        _ => None,
    }
}

/// Every file a message carries, its recording included.
fn carried(entry: &SessionHistoryContent) -> Vec<&VizierAttachment> {
    let mut files = entry.attachments();
    if let SessionHistoryContent::Request(request) = entry
        && let VizierRequestContent::AudioChat(recording, _) | VizierRequestContent::AudioPrompt(recording, _) = &request.content
    {
        files.push(recording);
    }
    files
}

/// Writes files into the archive, each upload once however many messages carry it.
#[derive(Default)]
struct FilesOut {
    written: HashMap<String, Option<String>>,
    n: u64,
}

impl FilesOut {
    fn put(&mut self, writer: &mut ArchiveWriter, bytes: &[u8]) -> Result<String> {
        self.n += 1;
        let path = format!("{CHAT_FILES}{}", self.n);
        writer.add_chat_file(&path, bytes)?;
        Ok(path)
    }

    /// Where the upload is in the archive; `None` when its bytes are gone, as they are once
    /// cleanup has taken them.
    async fn upload(&mut self, deps: &VizierDependencies, writer: &mut ArchiveWriter, file_id: &str) -> Result<Option<String>> {
        if let Some(path) = self.written.get(file_id) {
            return Ok(path.clone());
        }
        let path = match deps.file_manager.get(file_id).await {
            Ok((_, bytes)) => Some(self.put(writer, &bytes)?),
            Err(e) => {
                tracing::warn!(file_id, "a chat's file can't be read and is not exported: {e}");
                None
            }
        };
        self.written.insert(file_id.to_string(), path.clone());
        Ok(path)
    }

    async fn attachment(
        &mut self,
        deps: &VizierDependencies,
        writer: &mut ArchiveWriter,
        agent_id: &str,
        attachment: &VizierAttachment,
    ) -> Result<Option<MessageFile>> {
        let file = match &attachment.content {
            VizierAttachmentContent::Local(url) => {
                self.upload(deps, writer, url.strip_prefix(UPLOAD_URL).unwrap_or(url)).await?
            }
            // An artifact travels as the file it is now: its id means nothing elsewhere, and
            // the Artifacts part may be left out. Another agent's isn't this one's to give.
            VizierAttachmentContent::Artifact { agent_id: of, artifact_id, .. } if of == agent_id => {
                let key = format!("artifact:{artifact_id}");
                match self.written.get(&key) {
                    Some(path) => path.clone(),
                    None => {
                        let path = match deps.artifacts.read_content(agent_id, artifact_id).await {
                            Ok(bytes) => Some(self.put(writer, &bytes)?),
                            Err(e) => {
                                tracing::warn!(artifact_id, "a chat's artifact can't be read and is not exported: {e}");
                                None
                            }
                        };
                        self.written.insert(key, path.clone());
                        path
                    }
                }
            }
            VizierAttachmentContent::Bytes(_) | VizierAttachmentContent::Base64(_) => {
                match deps.file_manager.resolve(attachment).await {
                    Ok((_, bytes)) => Some(self.put(writer, &bytes)?),
                    Err(e) => {
                        tracing::warn!("a chat's file can't be read and is not exported: {e}");
                        None
                    }
                }
            }
            // An address isn't a file held here, and an export asks nothing of the network.
            VizierAttachmentContent::Artifact { .. } | VizierAttachmentContent::Url(_) => None,
        };
        Ok(file.map(|file| MessageFile { name: attachment.filename.clone(), file }))
    }
}

pub async fn write(deps: &VizierDependencies, agent_id: &str, writer: &mut ArchiveWriter) -> Result<()> {
    // Each file is one conversation, so `add` counts them.
    let mut n = 0u64;
    let mut out_files = FilesOut::default();
    for detail in conversations(deps, agent_id).await? {
        let session = VizierSession(agent_id.to_string(), detail.channel.clone(), detail.topic.clone());
        let entries = deps.storage.list_session_history(session.clone(), None, None, None).await?;
        let mut lines: Vec<MessageLine> = Vec::new();
        let mut line_by_uid = HashMap::new();
        for entry in &entries {
            let Some((role, author, content)) = line_of(&entry.content) else { continue };
            let mut files = Vec::new();
            for attachment in carried(&entry.content) {
                files.extend(out_files.attachment(deps, writer, agent_id, attachment).await?);
            }
            line_by_uid.insert(entry.uid.as_str(), lines.len());
            lines.push(MessageLine { at: entry.timestamp.to_rfc3339(), role: role.into(), author, content, files });
        }
        let Some(first) = lines.first() else { continue };
        n += 1;
        let mut held = Vec::new();
        for record in deps.storage.list_session_files(&session).await? {
            let Some(file) = out_files.upload(deps, writer, &record.file_id).await? else { continue };
            held.push(HeldFile {
                name: record.filename,
                mime_type: record.mime_type,
                added_at: record.added_at.to_rfc3339(),
                sender: record.sender.filter(|sender| sender != agent_id),
                message: record.history_uid.and_then(|uid| line_by_uid.get(uid.as_str()).copied()),
                file,
            });
        }
        let head = ConversationHead {
            title: detail.title.clone(),
            started_at: first.at.clone(),
            channel_label: label(&detail.channel).unwrap_or("Chat").into(),
            files: held,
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
    let slugs: std::collections::HashSet<String> = conversations(deps, agent_id)
        .await?
        .into_iter()
        .map(|d| VizierSession(agent_id.to_string(), d.channel, d.topic).to_slug())
        .collect();
    let files = deps.storage.list_agent_files(agent_id).await?;
    let bytes = files.iter().filter(|f| slugs.contains(&f.session_slug)).map(|f| f.size).sum();
    Ok(PartSize { count: slugs.len() as u64, bytes })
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

/// A name any system this runs on can store a file under. The conversation keeps the name as
/// it was.
fn stored_name(name: &str) -> String {
    let leaf = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let clean: String = leaf.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let usable = !clean.is_empty()
        && clean != "."
        && clean != ".."
        && crate::storage::blob::windows_segment_problem(&clean).is_none();
    if usable { clean } else { "file".into() }
}

/// Stores the archive's chat files as uploads, each once, noting them in `uploads`.
struct FilesIn<'a> {
    deps: &'a VizierDependencies,
    stored: HashMap<String, (String, u64)>,
    uploads: &'a mut Vec<String>,
}

impl FilesIn<'_> {
    /// The upload's id and size.
    async fn store(&mut self, archive: &mut AgentFile, path: &str, name: &str) -> Result<(String, u64)> {
        if let Some(stored) = self.stored.get(path) {
            return Ok(stored.clone());
        }
        let bytes = archive.read(path)?;
        let record = self.deps.file_manager.upload(&stored_name(name), bytes).await.with_context(|| format!("saving '{name}'"))?;
        self.uploads.push(record.id.clone());
        let stored = (record.id, record.size);
        self.stored.insert(path.to_string(), stored.clone());
        Ok(stored)
    }
}

/// Writes the file's conversations under `agent_id`, as chats of the importer's that keep each
/// message's time, author and files. The uploads it makes are added to `uploads`, for a failed
/// import to take away.
pub async fn import(
    deps: &VizierDependencies,
    who: &Principal,
    agent_id: &str,
    file: &mut AgentFile,
    uploads: &mut Vec<String>,
) -> Result<()> {
    let mut files = FilesIn { deps, stored: HashMap::new(), uploads };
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
            let mut attachments = Vec::new();
            for carried in &message.files {
                let (id, _) = files.store(file, &carried.file, &carried.name).await?;
                attachments.push(VizierAttachment {
                    filename: carried.name.clone(),
                    content: VizierAttachmentContent::Local(format!("{UPLOAD_URL}{id}")),
                });
            }
            let content = if message.role == "agent" {
                SessionHistoryContent::Response(VizierResponse {
                    timestamp: at,
                    content: VizierResponseContent::Message { content: message.content, stats: None },
                    attachments,
                    ..Default::default()
                })
            } else {
                SessionHistoryContent::Request(VizierRequest {
                    timestamp: at,
                    // A name label only: the old install's people aren't this one's.
                    user: message.author.unwrap_or_else(|| "someone".into()),
                    content: VizierRequestContent::Chat(message.content),
                    attachments,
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
        let uids = deps.storage.import_session_history(session.clone(), entries).await?;
        let slug = session.to_slug();
        let mut records = Vec::new();
        for held in head.files {
            let (file_id, size) = files.store(file, &held.file, &held.name).await?;
            records.push(SessionFileRecord {
                id: format!("{slug}/{}", held.name),
                session_slug: slug.clone(),
                agent_id: agent_id.to_string(),
                filename: held.name,
                mime_type: held.mime_type,
                size,
                file_id,
                added_at: chrono::DateTime::parse_from_rfc3339(&held.added_at)
                    .with_context(|| format!("the time of a file in {name}"))?
                    .with_timezone(&chrono::Local),
                sender: Some(held.sender.unwrap_or_else(|| agent_id.to_string())),
                history_uid: held.message.and_then(|i| uids.get(i).cloned()),
            });
        }
        if !records.is_empty() {
            deps.storage.import_session_files(&session, records).await?;
        }
    }
    Ok(())
}
