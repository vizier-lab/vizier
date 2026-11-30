//! Sending to WhatsApp, and rendering one turn's frames as messages. Behind a trait so the
//! rendering is tested without an account.

use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use wacore::download::MediaType;
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::waproto::buffa::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{Client, Jid};

use super::format;
use crate::channels::side_chat::AbortOnDrop;
use crate::file_manager::FileManager;
use crate::schema::{VizierAttachment, VizierResponse, VizierResponseContent};
use crate::utils::{get_mime_type, remove_think_tags};

/// How often "typing…" is repeated while the agent works; WhatsApp drops it on its own.
const TYPING_REPEAT: Duration = Duration::from_secs(8);

#[async_trait]
pub trait Outbox: Send + Sync {
    async fn text(&self, chat: &str, text: &str) -> anyhow::Result<()>;
    async fn file(&self, chat: &str, filename: &str, bytes: Vec<u8>) -> anyhow::Result<()>;
    async fn typing(&self, chat: &str, on: bool);
}

/// Where a conversation id points: a bare phone number, or a full address (a group, or a
/// person whose number WhatsApp keeps to itself).
fn jid(chat: &str) -> anyhow::Result<Jid> {
    if chat.contains('@') {
        Jid::from_str(chat).map_err(|e| anyhow::anyhow!("not a WhatsApp address: {e}"))
    } else {
        Ok(Jid::pn(chat))
    }
}

pub struct ClientOutbox(pub Arc<Client>);

#[async_trait]
impl Outbox for ClientOutbox {
    async fn text(&self, chat: &str, text: &str) -> anyhow::Result<()> {
        let message = wa::Message {
            conversation: Some(text.to_string()),
            ..Default::default()
        };
        self.0.send_message(jid(chat)?, message).await?;
        Ok(())
    }

    /// An image arrives as a picture; everything else as a document, under its own name.
    async fn file(&self, chat: &str, filename: &str, bytes: Vec<u8>) -> anyhow::Result<()> {
        let to = jid(chat)?;
        let mime = get_mime_type(&filename.to_string()).to_string();
        let image = matches!(mime.as_str(), "image/jpeg" | "image/png");
        let kind = if image {
            MediaType::Image
        } else {
            MediaType::Document
        };
        let up = self.0.upload(bytes, kind, UploadOptions::default()).await?;
        let mut message = wa::Message::default();
        if image {
            message.image_message = MessageField::some(wa::message::ImageMessage {
                url: Some(up.url),
                direct_path: Some(up.direct_path),
                media_key: Some(up.media_key.to_vec().into()),
                media_key_timestamp: Some(up.media_key_timestamp),
                file_sha256: Some(up.file_sha256.to_vec().into()),
                file_enc_sha256: Some(up.file_enc_sha256.to_vec().into()),
                file_length: Some(up.file_length),
                mimetype: Some(mime),
                ..Default::default()
            });
        } else {
            message.document_message = MessageField::some(wa::message::DocumentMessage {
                url: Some(up.url),
                direct_path: Some(up.direct_path),
                media_key: Some(up.media_key.to_vec().into()),
                media_key_timestamp: Some(up.media_key_timestamp),
                file_sha256: Some(up.file_sha256.to_vec().into()),
                file_enc_sha256: Some(up.file_enc_sha256.to_vec().into()),
                file_length: Some(up.file_length),
                mimetype: Some(mime),
                file_name: Some(filename.to_string()),
                title: Some(filename.to_string()),
                ..Default::default()
            });
        }
        self.0.send_message(to, message).await?;
        Ok(())
    }

    async fn typing(&self, chat: &str, on: bool) {
        let Ok(to) = jid(chat) else { return };
        let state = self.0.chatstate();
        let sent = if on {
            state.send_composing(&to).await
        } else {
            state.send_paused(&to).await
        };
        if let Err(e) = sent {
            tracing::debug!("whatsapp typing state not sent: {e}");
        }
    }
}

/// Send `text` as WhatsApp shows it, split into readable messages. A piece that cannot be sent
/// is logged and the rest still go.
pub async fn send_text(outbox: &dyn Outbox, chat: &str, text: &str) {
    for piece in format::chunks(&format::to_whatsapp(text), format::MESSAGE_LIMIT) {
        if let Err(e) = outbox.text(chat, &piece).await {
            tracing::error!("failed to send a whatsapp message: {e:#}");
        }
    }
}

/// Posts one turn's frames to a chat: a person's turn, or one a background report woke
/// (`channels::woken`).
pub struct TurnRenderer {
    pub outbox: Arc<dyn Outbox>,
    pub file_manager: FileManager,
    pub chat: String,
    pub show_thinking: bool,
}

impl TurnRenderer {
    pub async fn render(self, frames: crate::transport::ResponseStream) {
        let mut typing = None;
        while let Ok(response) = frames.recv_async().await {
            self.frame(response, &mut typing).await;
        }
        if typing.take().is_some() {
            self.outbox.typing(&self.chat, false).await;
        }
    }

    async fn frame(&self, response: VizierResponse, typing: &mut Option<AbortOnDrop>) {
        let VizierResponse {
            content,
            attachments,
            resumed,
            ..
        } = response;
        let ends = matches!(
            content,
            VizierResponseContent::Message { .. }
                | VizierResponseContent::AudioReply(..)
                | VizierResponseContent::Abort
                | VizierResponseContent::Error { .. }
        );
        if ends && typing.take().is_some() {
            self.outbox.typing(&self.chat, false).await;
        }
        match content {
            VizierResponseContent::ThinkingStart => {
                let outbox = self.outbox.clone();
                let chat = self.chat.clone();
                *typing = Some(AbortOnDrop(tokio::spawn(async move {
                    loop {
                        outbox.typing(&chat, true).await;
                        tokio::time::sleep(TYPING_REPEAT).await;
                    }
                })));
            }
            VizierResponseContent::ToolChoice { name, args } if self.show_thinking => {
                self.say(&crate::utils::format_thinking(&name, &args)).await;
            }
            VizierResponseContent::Thinking(thought) if self.show_thinking => {
                self.say(&format!("> {thought}")).await;
            }
            VizierResponseContent::Message { content, .. } => {
                let content =
                    crate::channels::continued_note(resumed, remove_think_tags(&content));
                self.say(&content).await;
                for attachment in &attachments {
                    self.attach(attachment).await;
                }
            }
            VizierResponseContent::AudioReply(audio, text, _) => {
                if let Some(text) = text {
                    self.say(&remove_think_tags(&text)).await;
                }
                self.attach(&audio).await;
            }
            VizierResponseContent::Abort => self.say("thinking aborted").await,
            VizierResponseContent::Error { kind, message } => {
                self.say(&format!("**{}**: {}", kind.label(), message)).await;
            }
            _ => {}
        }
    }

    async fn say(&self, text: &str) {
        send_text(&*self.outbox, &self.chat, text).await;
    }

    async fn attach(&self, attachment: &VizierAttachment) {
        let sent = match self.file_manager.resolve(attachment).await {
            Ok((filename, bytes)) => self.outbox.file(&self.chat, &filename, bytes).await,
            Err(e) => Err(e),
        };
        if let Err(e) = sent {
            tracing::error!("failed to send attachment {:?}: {e:#}", attachment.filename);
            self.say(&crate::channels::attachment_failure_notice(
                &attachment.filename,
            ))
            .await;
        }
    }
}

#[cfg(test)]
mod tests {
    use parking_lot::Mutex;

    use super::*;
    use crate::schema::ErrorKind;
    use crate::storage::blob::LocalBlobStore;

    #[derive(Default)]
    struct Fake(Mutex<Vec<String>>);

    #[async_trait]
    impl Outbox for Fake {
        async fn text(&self, chat: &str, text: &str) -> anyhow::Result<()> {
            self.0.lock().push(format!("{chat}: {text}"));
            Ok(())
        }

        async fn file(&self, chat: &str, filename: &str, bytes: Vec<u8>) -> anyhow::Result<()> {
            self.0
                .lock()
                .push(format!("{chat}: file {filename} ({})", bytes.len()));
            Ok(())
        }

        async fn typing(&self, _chat: &str, _on: bool) {}
    }

    fn response(content: VizierResponseContent) -> VizierResponse {
        VizierResponse {
            timestamp: crate::time::now(),
            content,
            attachments: vec![],
            history_uid: None,
            resumed: false,
        }
    }

    async fn rendered(show_thinking: bool, frames: Vec<VizierResponse>) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        let renderer = TurnRenderer {
            outbox: fake.clone(),
            file_manager: FileManager::new(
                dir.path(),
                Arc::new(LocalBlobStore::new(dir.path())),
            ),
            chat: "628".into(),
            show_thinking,
        };
        let mut typing = None;
        for frame in frames {
            renderer.frame(frame, &mut typing).await;
        }
        let sent = fake.0.lock().clone();
        sent
    }

    #[tokio::test]
    async fn a_reply_is_sent_formatted_with_its_files() {
        let mut reply = response(VizierResponseContent::Message {
            content: "<think>\nhm\n</think>\n**done**".into(),
            stats: None,
        });
        reply.attachments = vec![VizierAttachment {
            filename: "a.txt".into(),
            content: crate::schema::VizierAttachmentContent::Bytes(b"abc".to_vec()),
        }];
        assert_eq!(
            rendered(false, vec![reply]).await,
            ["628: *done*", "628: file a.txt (3)"]
        );
    }

    #[tokio::test]
    async fn thinking_is_sent_only_when_switched_on() {
        let frames = || {
            vec![
                response(VizierResponseContent::Thinking("plan".into())),
                response(VizierResponseContent::Abort),
            ]
        };
        assert_eq!(rendered(false, frames()).await, ["628: thinking aborted"]);
        assert_eq!(
            rendered(true, frames()).await,
            ["628: > plan", "628: thinking aborted"]
        );
    }

    #[tokio::test]
    async fn an_error_reaches_the_person() {
        let sent = rendered(
            false,
            vec![response(VizierResponseContent::Error {
                kind: ErrorKind::Completion,
                message: "no model".into(),
            })],
        )
        .await;
        assert_eq!(sent.len(), 1);
        assert!(sent[0].contains("no model"), "{sent:?}");
    }

    #[test]
    fn a_conversation_id_is_a_number_or_an_address() {
        assert_eq!(jid("628111").unwrap().to_string(), "628111@s.whatsapp.net");
        assert_eq!(jid("12-34@g.us").unwrap().to_string(), "12-34@g.us");
    }
}
