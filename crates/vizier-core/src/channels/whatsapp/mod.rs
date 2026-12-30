//! The WhatsApp channel: vizier linked to a WhatsApp account as one of its devices, the way
//! WhatsApp Web is, through the `whatsapp-rust` library. It connects outwards, so it needs no
//! public address. It is not Meta's official Business API, and using it can get a number
//! suspended; `docs/src/configuration/whatsapp.md` says what to expect.
//!
//! Pairing replaces a bot token: the connection names a phone number, the reader asks WhatsApp
//! for a code, and the person types it on that phone. The device's keys are then kept in
//! vizier's database (`store`).

mod format;
mod http;
mod inbound;
mod outbox;
mod queue;
mod store;

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use anyhow::Result;
use async_trait::async_trait;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use wacore::download::Downloadable;
use wacore::proto_helpers::MessageExt;
use wacore::store::traits::DeviceStore;
use wacore::types::events::{Event, InboundMessage};
use wacore::types::message::EditAttribute;
use whatsapp_rust::bot::{Bot, EventDelivery};
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::transport::TokioWebSocketTransportFactory;
use whatsapp_rust::wacore_binary::JidExt;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{Client, Jid, TokioRuntime};

pub use inbound::digits;
use inbound::{Facts, Rules, Verdict};
use outbox::{ClientOutbox, Outbox, TurnRenderer, send_text};
use queue::ChatQueues;
use store::DeviceBackend;

use crate::channels::commands::ClearConfirmations;
use crate::channels::connections::Pairing;
use crate::channels::woken;
use crate::channels::{FatalChannelError, VizierChannel, over_limit_note, unheard_note, with_notes};
use crate::dependencies::VizierDependencies;
use crate::platform_links::{
    self, PlatformPerson, PlatformSender,
    sender::{command_request, stamp},
};
use crate::schema::{
    ChannelPlatform, PlatformMessageId, TopicId, VizierAttachment, VizierAttachmentContent,
    VizierChannelId, VizierRequest, VizierRequestContent, VizierResponseContent, VizierSession,
};
use crate::storage::session::SessionStorage;
use crate::storage::state::StateStorage;
use crate::storage::whatsapp::{WhatsAppStorage, WhatsAppWrite};

/// Pairing codes shown before giving up. WhatsApp limits how often a number may ask.
const MAX_PAIRING_CODES: u32 = 3;
/// How often a waiting code is checked for expiry.
const EXPIRY_CHECK: std::time::Duration = std::time::Duration::from_secs(5);
/// The item naming the number the stored device belongs to.
const PHONE_ITEM: &str = "phone_number";
/// Message ids remembered, so a redelivery does not start a second turn.
const SEEN_LIMIT: usize = 1024;
/// A larger file is not fetched.
const MAX_MEDIA_BYTES: u64 = 50 * 1024 * 1024;
/// Events waiting for the reader.
const EVENT_CAPACITY: usize = 1024;

pub struct WhatsAppSettings {
    /// The account's number, digits only.
    pub phone_number: String,
    pub allowed_numbers: Vec<String>,
    pub groups: bool,
}

pub struct WhatsAppChannelReader {
    integration_id: String,
    agent_id: String,
    deps: VizierDependencies,
    phone_number: String,
    rules: Rules,
    /// The live client, so `shutdown` can close it.
    client: Mutex<Option<Arc<Client>>>,
    /// Codes shown since the account was last connected.
    pairing_codes: AtomicU32,
    stopping: AtomicBool,
    seen: Mutex<VecDeque<String>>,
    /// Accepted messages, waiting on their chat's task (`queue`).
    chats: ChatQueues<Job>,
}

/// What a message needs once it is accepted. Cloneable, so each chat's messages are handled
/// on a task of the chat's own and the event loop goes on reading.
#[derive(Clone)]
struct Handler {
    agent_id: String,
    deps: VizierDependencies,
    /// Pending `/clear_files` two-step confirmations.
    clear_confirmations: Arc<ClearConfirmations>,
}

/// One accepted message on its chat's queue.
struct Job {
    client: Arc<Client>,
    person: PlatformPerson,
    incoming: Incoming,
    /// The message, kept when it carries a file to fetch.
    media: Option<wa::Message>,
}

/// Closes the connection when `run` ends or is aborted, and forgets the pairing code.
struct Connection<'a> {
    reader: &'a WhatsAppChannelReader,
    client: Arc<Client>,
}

impl Drop for Connection<'_> {
    fn drop(&mut self) {
        self.reader.set_pairing(None);
        self.reader.client.lock().take();
        self.reader.chats.clear();
        let client = self.client.clone();
        tokio::spawn(async move { client.disconnect().await });
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct ChatState {
    active_topic: Option<TopicId>,
    #[serde(default)]
    show_thinking: bool,
}

async fn chat_state(deps: &VizierDependencies, agent_id: &str, channel: &VizierChannelId) -> ChatState {
    let key = format!("{agent_id}__{}", channel.to_slug());
    match deps.storage.get_state(key).await {
        Ok(Some(value)) => serde_json::from_value(value).unwrap_or_default(),
        _ => ChatState::default(),
    }
}

fn fatal(reason: impl Into<String>) -> anyhow::Error {
    FatalChannelError(reason.into()).into()
}

impl WhatsAppChannelReader {
    pub fn new(
        integration_id: String,
        agent_id: String,
        settings: WhatsAppSettings,
        deps: VizierDependencies,
    ) -> Self {
        let handler = Handler {
            agent_id: agent_id.clone(),
            deps: deps.clone(),
            clear_confirmations: Arc::new(ClearConfirmations::new()),
        };
        Self {
            integration_id,
            agent_id,
            deps,
            rules: Rules::parse(&settings.allowed_numbers, settings.groups),
            phone_number: settings.phone_number,
            client: Mutex::new(None),
            pairing_codes: AtomicU32::new(0),
            stopping: AtomicBool::new(false),
            seen: Mutex::new(VecDeque::new()),
            chats: ChatQueues::new(move |job| {
                let handler = handler.clone();
                async move { handler.handle(job).await }
            }),
        }
    }

    fn set_pairing(&self, pairing: Option<Pairing>) {
        let mut board = self
            .deps
            .channel_pairing
            .write()
            .unwrap_or_else(|p| p.into_inner());
        match pairing {
            Some(pairing) => board.insert(self.integration_id.clone(), pairing),
            None => board.remove(&self.integration_id),
        };
    }

    /// The device keys, emptied first when they belong to another number.
    async fn open_store(&self) -> Result<Arc<DeviceBackend>> {
        let storage = &self.deps.storage;
        let id = &self.integration_id;
        let owner = storage
            .get_whatsapp_item(id, store::META, PHONE_ITEM)
            .await?;
        if owner.as_deref() != Some(self.phone_number.as_str()) {
            storage.clear_whatsapp(id).await?;
            storage
                .write_whatsapp(
                    id,
                    vec![WhatsAppWrite::Put {
                        space: store::META,
                        item: PHONE_ITEM.into(),
                        value: self.phone_number.clone(),
                    }],
                )
                .await?;
        }
        Ok(Arc::new(DeviceBackend::new(storage.clone(), id.clone())))
    }

    /// Forget the device, so the next start pairs afresh.
    async fn forget_device(&self) {
        if let Err(e) = self
            .deps
            .storage
            .clear_whatsapp(&self.integration_id)
            .await
        {
            tracing::warn!("could not remove the whatsapp device keys: {e:#}");
        }
    }

    async fn on_event(&self, client: &Arc<Client>, event: &Event) -> Result<()> {
        match event {
            Event::PairingCode(pairing) => {
                self.pairing_codes.fetch_add(1, Ordering::SeqCst);
                let valid = chrono::Duration::from_std(pairing.timeout).unwrap_or_default();
                self.set_pairing(Some(Pairing {
                    code: Some(pairing.code.clone()),
                    expires_at: Some(crate::time::now() + valid),
                }));
            }
            Event::PairingCodeRefresh(_) => {
                self.may_show_another_code()?;
                client
                    .pair_with_code(self.pair_options())
                    .await
                    .map_err(|e| anyhow::anyhow!("no new pairing code: {e}"))?;
            }
            Event::PairingCodeError(error) => {
                return Err(anyhow::anyhow!(
                    "WhatsApp gave no pairing code: {}",
                    error.error
                ));
            }
            // The server stops waiting; a new run asks for a new code.
            Event::PairingQrCodesExhausted(_) => {
                return Err(anyhow::anyhow!("the pairing code was not entered in time"));
            }
            Event::PairError(error) => {
                return Err(anyhow::anyhow!("pairing failed: {}", error.error));
            }
            Event::PairSuccess(paired) => {
                if paired.id.user.as_str() != self.phone_number {
                    client.logout().await;
                    self.forget_device().await;
                    return Err(fatal(
                        "the phone that entered the code is not the number of this connection",
                    ));
                }
                tracing::info!(agent_id = self.agent_id, "whatsapp account paired");
            }
            Event::Connected(_) => {
                self.pairing_codes.store(0, Ordering::SeqCst);
                self.set_pairing(None);
            }
            Event::LoggedOut(logout) => {
                self.forget_device().await;
                return Err(fatal(format!(
                    "WhatsApp unlinked this device ({:?}); switch the connection off and on to \
                     pair it again",
                    logout.reason
                )));
            }
            Event::TemporaryBan(ban) => {
                return Err(fatal(format!(
                    "WhatsApp temporarily banned this number for {} minutes: {}",
                    ban.expire.num_minutes(),
                    ban.code
                )));
            }
            Event::ClientOutdated(_) => {
                return Err(fatal(
                    "WhatsApp refused this client version; vizier needs an update",
                ));
            }
            Event::StreamReplaced(_) => {
                return Err(anyhow::anyhow!(
                    "another process is using this linked device; only one may at a time"
                ));
            }
            Event::Messages(batch) => {
                for message in batch.iter() {
                    if let Err(e) = self.on_message(client, message).await {
                        tracing::error!("error handling a whatsapp message: {e:#}");
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn pair_options(&self) -> PairCodeOptions {
        PairCodeOptions {
            phone_number: self.phone_number.clone(),
            ..Default::default()
        }
    }

    /// Fatal once every code allowed has been shown and left unused.
    fn may_show_another_code(&self) -> Result<()> {
        if self.pairing_codes.load(Ordering::SeqCst) >= MAX_PAIRING_CODES {
            return Err(fatal(
                "nobody entered the pairing code; switch the connection off and on to try again",
            ));
        }
        Ok(())
    }

    fn code_expired(&self) -> bool {
        self.deps
            .channel_pairing
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .get(&self.integration_id)
            .and_then(|pairing| pairing.expires_at)
            .is_some_and(|at| at <= crate::time::now())
    }

    /// `true` the first time this message is seen.
    fn first_sight(&self, key: String) -> bool {
        let mut seen = self.seen.lock();
        if seen.contains(&key) {
            return false;
        }
        if seen.len() >= SEEN_LIMIT {
            seen.pop_front();
        }
        seen.push_back(key);
        true
    }

    async fn on_message(&self, client: &Arc<Client>, inbound: &InboundMessage) -> Result<()> {
        let info = &inbound.info;
        let source = &info.source;
        let message = inbound.message.get_base_message();
        let chat = &source.chat;

        let mut phone = [Some(&source.sender), source.sender_alt.as_ref()]
            .into_iter()
            .flatten()
            .find(|jid| jid.is_pn())
            .map(|jid| jid.user.to_string());
        if phone.is_none()
            && let Ok(Some(entry)) = client.get_lid_pn_entry(&source.sender).await
        {
            phone = Some(entry.phone_number.to_string());
        }

        let own: Vec<String> = [client.pn(), client.lid()]
            .into_iter()
            .flatten()
            .map(|jid| jid.user.to_string())
            .collect();
        let context = context_of(message);
        let is_own = |address: &str| own.iter().any(|user| user == user_of(address));
        let addresses_me = context.is_some_and(|context| {
            context.mentioned_jid.iter().any(|jid| is_own(jid))
                || context.participant.as_deref().is_some_and(is_own)
        });

        let verdict = inbound::judge(
            &self.rules,
            &Facts {
                from_me: source.is_from_me,
                group: chat.is_group(),
                broadcast: !(chat.is_group() || chat.is_pn() || chat.is_lid())
                    || chat.user.as_str() == "status",
                edit: info.edit != EditAttribute::Empty,
                age: chrono::Utc::now().signed_duration_since(info.timestamp),
                phone: phone.as_deref(),
                addresses_me,
            },
        );
        if verdict == Verdict::Ignore || !self.first_sight(format!("{chat}/{}", info.id)) {
            return Ok(());
        }

        let text = message
            .text_content()
            .or_else(|| message.get_caption())
            .unwrap_or_default()
            .to_string();
        // The file is fetched on the chat's own task, not here: a download would hold every
        // message after it, in every chat, back.
        let media = (verdict == Verdict::Answer && media_of(message, &info.id).is_some())
            .then(|| message.clone());
        // A reaction, a poll vote, a deletion: nothing was said.
        if text.is_empty() && media.is_none() {
            return Ok(());
        }

        // The conversation: a group by its address, a person by their number.
        let chat_id = match (&phone, chat.is_group()) {
            (Some(phone), false) => phone.clone(),
            _ => chat.to_non_ad_string(),
        };
        let person = PlatformPerson {
            platform: ChannelPlatform::WhatsApp,
            id: phone
                .clone()
                .unwrap_or_else(|| source.sender.to_non_ad_string()),
            username: phone.map(|phone| format!("+{phone}")),
            display_name: (!info.push_name.is_empty()).then(|| info.push_name.clone()),
        };
        let text = if chat.is_group() {
            inbound::strip_mentions(&text, &own)
        } else {
            text
        };
        let incoming = Incoming {
            chat_id,
            private: !chat.is_group(),
            message_id: info.id.to_string(),
            replied_to: context.and_then(|context| context.stanza_id.clone()),
            text,
            attachments: vec![],
            notes: vec![],
            answer: verdict == Verdict::Answer,
        };
        let chat_id = incoming.chat_id.clone();
        self.chats.push(
            &chat_id,
            Job {
                client: client.clone(),
                person,
                incoming,
                media,
            },
        );
        Ok(())
    }
}

impl Handler {
    /// Fetch the file the message carries, then hand it to the agent or run its command.
    async fn handle(&self, job: Job) {
        let Job {
            client,
            person,
            mut incoming,
            media,
        } = job;
        if let Some(message) = media {
            (incoming.attachments, incoming.notes) = self
                .attachments(&client, &message, &incoming.message_id)
                .await;
        }
        // Only a file was sent, and it could not be fetched.
        if incoming.text.is_empty() && incoming.attachments.is_empty() && incoming.notes.is_empty() {
            return;
        }
        let outbox: Arc<dyn Outbox> = Arc::new(ClientOutbox(client));
        if let Err(e) = self.dispatch(outbox, person, incoming).await {
            tracing::error!("error handling a whatsapp message: {e:#}");
        }
    }

    /// The message's picture or file, stored as a session upload. A failed fetch is logged and
    /// the text still reaches the agent. One too large is not fetched; the notes returned beside
    /// the file say so.
    async fn attachments(
        &self,
        client: &Arc<Client>,
        message: &wa::Message,
        id: &str,
    ) -> (Vec<VizierAttachment>, Vec<String>) {
        let Some((media, length, filename)) = media_of(message, id) else {
            return (vec![], vec![]);
        };
        let limit = self.deps.config.uploads.max_bytes().map_or(MAX_MEDIA_BYTES, |n| n.min(MAX_MEDIA_BYTES));
        if let Some(note) = over_limit_note(&filename, length, Some(limit)) {
            return (vec![], vec![note]);
        }
        let stored = match client.download(media).await {
            Ok(bytes) => {
                self.deps
                    .file_manager
                    .upload(&filename, bytes)
                    .await
                    .map_err(|e| anyhow::anyhow!("{e}"))
            }
            Err(e) => Err(e),
        };
        let attachments = match stored {
            Ok(record) => vec![VizierAttachment {
                filename,
                content: VizierAttachmentContent::Local(record.url),
            }],
            Err(e) => {
                tracing::warn!("could not fetch the whatsapp file {filename}: {e:#}");
                vec![]
            }
        };
        let unheard = match message.audio_message.as_option().is_some() {
            true => unheard_note(&self.deps, &self.agent_id).await,
            false => None,
        };
        (attachments, unheard.into_iter().collect())
    }

    /// A built-in command, or a turn for the agent.
    async fn dispatch(
        &self,
        outbox: Arc<dyn Outbox>,
        person: PlatformPerson,
        incoming: Incoming,
    ) -> Result<()> {
        let channel = VizierChannelId::WhatsApp(incoming.chat_id.clone());
        let state = chat_state(&self.deps, &self.agent_id, &channel).await;
        let session = VizierSession(
            self.agent_id.clone(),
            channel.clone(),
            state.active_topic.clone(),
        );
        let sender = platform_links::sender::resolve(&*self.deps.storage, person.clone()).await;

        if incoming.answer
            && let Some((name, args)) = inbound::command(&incoming.text)
            && self
                .command(&outbox, &person, &sender, &session, state.clone(), &incoming, name, args)
                .await?
        {
            return Ok(());
        }

        let said = with_notes(incoming.text.clone(), &incoming.notes);
        let content = if incoming.answer {
            VizierRequestContent::Chat(said)
        } else {
            VizierRequestContent::SilentRead(said)
        };
        let mut request = VizierRequest {
            timestamp: crate::time::now(),
            content,
            platform_message_id: Some(PlatformMessageId::WhatsApp(incoming.message_id.clone())),
            metadata: serde_json::json!({
                "is_reply_message": incoming.replied_to.is_some(),
                "replied_message_id": incoming.replied_to,
                "message_id": incoming.message_id,
                "whatsapp_chat_id": incoming.chat_id,
                "is_dm": incoming.private,
            }),
            attachments: incoming.attachments,
            ..Default::default()
        };
        stamp(&mut request, &sender);

        let renderer = TurnRenderer {
            outbox,
            file_manager: self.deps.file_manager.clone(),
            chat: incoming.chat_id,
            show_thinking: state.show_thinking,
        };
        let transport = self.deps.transport.clone();
        let (response_tx, response_rx) = transport.reply_channel().await?;
        transport
            .send_request(session, request, Some(response_tx))
            .await?;
        tokio::spawn(renderer.render(response_rx));
        Ok(())
    }

    /// `true` when `name` was a built-in command and has been dealt with. Anything else,
    /// `/skill` and `/skills` included, is read by the agent as typed text.
    #[allow(clippy::too_many_arguments)]
    async fn command(
        &self,
        outbox: &Arc<dyn Outbox>,
        person: &PlatformPerson,
        sender: &PlatformSender,
        session: &VizierSession,
        mut state: ChatState,
        incoming: &Incoming,
        name: &str,
        args: &str,
    ) -> Result<bool> {
        let chat = incoming.chat_id.as_str();
        let key = format!("{}__{}", self.agent_id, session.1.to_slug());
        let reply = match name {
            "ping" => "Pong!".to_string(),
            "connect" => {
                let reply =
                    platform_links::connect::issue(&self.deps, person, incoming.private, None)
                        .await;
                platform_links::text::reply(ChannelPlatform::WhatsApp, &reply)
            }
            "thinking" => {
                state.show_thinking = !state.show_thinking;
                self.deps
                    .storage
                    .save_state(key, serde_json::to_value(&state)?)
                    .await?;
                let status = if state.show_thinking { "ON" } else { "OFF" };
                format!("thinking output: {status}")
            }
            "new" => {
                let topic = nanoid::nanoid!(10);
                state.active_topic = Some(topic.clone());
                self.deps
                    .storage
                    .save_state(key, serde_json::to_value(&state)?)
                    .await?;
                format!("switch to new session: {topic}")
            }
            "session" if args.is_empty() => {
                let sessions = self
                    .deps
                    .storage
                    .get_session_list(self.agent_id.clone(), Some(session.1.clone()))
                    .await?;
                if sessions.is_empty() {
                    "no sessions yet".to_string()
                } else {
                    sessions
                        .iter()
                        .map(|s| {
                            let topic = s.topic.clone().unwrap_or("DEFAULT".into());
                            format!("topic_id: {topic}\ntitle: {}", s.title)
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n")
                }
            }
            "session" => {
                let topic: Option<TopicId> = (args != "DEFAULT").then(|| args.to_string());
                let known = self
                    .deps
                    .storage
                    .get_session_detail_by_topic(
                        self.agent_id.clone(),
                        session.1.clone(),
                        topic.clone(),
                    )
                    .await?
                    .is_some();
                if known {
                    state.active_topic = topic;
                    self.deps
                        .storage
                        .save_state(key, serde_json::to_value(&state)?)
                        .await?;
                    format!("switch to session: {args}")
                } else {
                    "topic not found".to_string()
                }
            }
            "abort" => {
                self.deps
                    .transport
                    .send_request(session.clone(), command_request("abort", Some(sender)), None)
                    .await?;
                return Ok(true);
            }
            "checkpoint" | "lobotomy" => {
                let (tx, rx) = self.deps.transport.reply_channel().await?;
                self.deps
                    .transport
                    .send_request(session.clone(), command_request(name, Some(sender)), Some(tx))
                    .await?;
                let outbox = outbox.clone();
                let chat = chat.to_string();
                tokio::spawn(async move {
                    while let Ok(response) = rx.recv_async().await {
                        let done = match response.content {
                            VizierResponseContent::Checkpoint { handover: Some(_) } => {
                                "✅ checkpoint saved".to_string()
                            }
                            VizierResponseContent::Checkpoint { handover: None } => {
                                "✅ lobotomy performed".to_string()
                            }
                            VizierResponseContent::Error { kind, message } => {
                                crate::channels::error_notice(&kind, &message)
                            }
                            _ => continue,
                        };
                        send_text(&*outbox, &chat, &done).await;
                        break;
                    }
                });
                return Ok(true);
            }
            "clear_files" => {
                const BUSY: &str =
                    "a turn is running or queued in this conversation; wait for it to finish";
                let files = &self.deps.session_files;
                if args.eq_ignore_ascii_case("confirm") {
                    if !self.clear_confirmations.take(session) {
                        "No clear is waiting; send /clear_files first.".to_string()
                    } else if files.has_active_turn(session).await {
                        BUSY.to_string()
                    } else {
                        match files.clear(session).await {
                            Ok(result) => format!(
                                "Cleared {} session files. Artifacts are untouched.",
                                result.removed
                            ),
                            Err(e) => e.to_string(),
                        }
                    }
                } else if files.has_active_turn(session).await {
                    BUSY.to_string()
                } else {
                    let count = files.count(session).await.unwrap_or(0);
                    if count == 0 {
                        "There are no session files to clear in this conversation.".to_string()
                    } else {
                        self.clear_confirmations.request(session);
                        format!(
                            "This will remove {count} session files from this conversation. Artifacts are unaffected. Older messages or memories that reference them will no longer open. Send /clear_files confirm within 60 seconds to continue."
                        )
                    }
                }
            }
            "btw" => format!("/{name} is not available on WhatsApp."),
            _ => return Ok(false),
        };
        send_text(&**outbox, chat, &reply).await;
        Ok(true)
    }
}

/// One accepted message, in the platform-independent facts `dispatch` needs.
struct Incoming {
    chat_id: String,
    private: bool,
    message_id: String,
    replied_to: Option<String>,
    text: String,
    attachments: Vec<VizierAttachment>,
    /// What the agent is told of a file that was not fetched.
    notes: Vec<String>,
    /// Somebody is talking to the agent, rather than near it.
    answer: bool,
}

/// The picture, file, voice note or video a message carries, with its size and the name it is
/// stored under.
fn media_of<'m>(message: &'m wa::Message, id: &str) -> Option<(&'m dyn Downloadable, u64, String)> {
    if let Some(image) = message.image_message.as_option() {
        Some((image, image.file_length.unwrap_or(0), format!("photo_{id}.jpg")))
    } else if let Some(file) = message.document_message.as_option() {
        let name = file
            .file_name
            .clone()
            .unwrap_or_else(|| format!("document_{id}"));
        Some((file, file.file_length.unwrap_or(0), name))
    } else if let Some(audio) = message.audio_message.as_option() {
        Some((audio, audio.file_length.unwrap_or(0), format!("audio_{id}.ogg")))
    } else if let Some(video) = message.video_message.as_option() {
        Some((video, video.file_length.unwrap_or(0), format!("video_{id}.mp4")))
    } else {
        None
    }
}

/// The user part of an address: `628@s.whatsapp.net` and `628:3@s.whatsapp.net` are `628`.
fn user_of(address: &str) -> &str {
    address.split(['@', ':']).next().unwrap_or(address)
}

/// Who a message mentions and what it replies to.
fn context_of(message: &wa::Message) -> Option<&wa::ContextInfo> {
    if let Some(m) = message.extended_text_message.as_option() {
        return m.context_info.as_option();
    }
    if let Some(m) = message.image_message.as_option() {
        return m.context_info.as_option();
    }
    if let Some(m) = message.video_message.as_option() {
        return m.context_info.as_option();
    }
    if let Some(m) = message.document_message.as_option() {
        return m.context_info.as_option();
    }
    message
        .audio_message
        .as_option()
        .and_then(|m| m.context_info.as_option())
}

#[async_trait]
impl VizierChannel for WhatsAppChannelReader {
    async fn run(&self) -> Result<()> {
        self.stopping.store(false, Ordering::SeqCst);
        let store = self.open_store().await?;
        // A code is asked for only while unpaired: asking a linked device would unlink it.
        let paired = store.load().await?.is_some_and(|device| device.pn.is_some());
        if !paired {
            self.may_show_another_code()?;
            self.set_pairing(Some(Pairing::default()));
        }

        let (events_tx, mut events) = mpsc::channel::<Arc<Event>>(EVENT_CAPACITY);
        let mut builder = Bot::builder()
            .with_backend_arc(store)
            .with_transport_factory(TokioWebSocketTransportFactory::new())
            .with_http_client(http::ReqwestHttp(self.deps.http.clone()))
            .with_runtime(TokioRuntime)
            // The account's past is not the agent's business.
            .skip_history_sync()
            .with_event_delivery(EventDelivery::Ordered {
                capacity: EVENT_CAPACITY,
            })
            .on_event(move |event, _client| {
                let events = events_tx.clone();
                async move {
                    let _ = events.send(event).await;
                }
            });
        if !paired {
            builder = builder.with_pair_code(self.pair_options());
        }
        let bot = builder
            .build()
            .await
            .map_err(|e| anyhow::anyhow!("could not set up the whatsapp client: {e}"))?;
        let mut handle = bot.spawn();
        let client = handle.client();
        *self.client.lock() = Some(client.clone());
        let _connection = Connection {
            reader: self,
            client: client.clone(),
        };

        let _woken = woken::watch(
            &self.deps.transport,
            self.agent_id.clone(),
            |channel| matches!(channel, VizierChannelId::WhatsApp(_)),
            {
                let deps = self.deps.clone();
                let outbox: Arc<dyn Outbox> = Arc::new(ClientOutbox(client.clone()));
                move |session: VizierSession, frames| {
                    let deps = deps.clone();
                    let outbox = outbox.clone();
                    async move {
                        let VizierChannelId::WhatsApp(chat) = session.1.clone() else {
                            return;
                        };
                        let state = chat_state(&deps, &session.0, &session.1).await;
                        TurnRenderer {
                            outbox,
                            file_manager: deps.file_manager.clone(),
                            chat,
                            show_thinking: state.show_thinking,
                        }
                        .render(frames)
                        .await;
                    }
                }
            },
        );

        let mut expiry = tokio::time::interval(EXPIRY_CHECK);
        loop {
            tokio::select! {
                biased;
                event = events.recv() => match event {
                    Some(event) => self.on_event(&client, &event).await?,
                    None => return Err(anyhow::anyhow!("the whatsapp event stream closed")),
                },
                _ = expiry.tick() => {
                    if self.code_expired() {
                        return Err(anyhow::anyhow!("the pairing code expired"));
                    }
                }
                _ = &mut handle => {
                    // A logout ends the client; its event says why, so read what is queued.
                    while let Ok(event) = events.try_recv() {
                        self.on_event(&client, &event).await?;
                    }
                    if self.stopping.load(Ordering::SeqCst) {
                        return Ok(());
                    }
                    return Err(anyhow::anyhow!("the whatsapp connection closed"));
                }
            }
        }
    }

    async fn shutdown(&self) -> Result<()> {
        self.stopping.store(true, Ordering::SeqCst);
        let client = self.client.lock().clone();
        if let Some(client) = client {
            client.disconnect().await;
        }
        Ok(())
    }
}
