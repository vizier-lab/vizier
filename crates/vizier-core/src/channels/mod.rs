use std::sync::Arc;

use anyhow::Result;

use crate::{
    channels::connections::ChannelConnections, dependencies::VizierDependencies, runtime::Gate,
};

pub mod commands;
pub mod connections;
#[cfg(feature = "channel-discord")]
pub mod discord;
pub mod reactions;
pub mod readers;
pub mod shared_board;
pub mod side_chat;
#[cfg(feature = "channel-telegram")]
pub mod telegram;
#[cfg(feature = "channel-whatsapp")]
pub mod whatsapp;
pub mod woken;

/// A short text for a chat platform when the agent's model is not allowed for the person.
pub const MODEL_NOT_ALLOWED_TEXT: &str =
    "This agent's model isn't allowed for your role. Ask its owner to change it.";

/// An error as a chat platform shows it; a model refusal gets the short text above.
pub fn error_notice(kind: &crate::schema::ErrorKind, message: &str) -> String {
    if matches!(kind, crate::schema::ErrorKind::ModelNotAllowed) {
        MODEL_NOT_ALLOWED_TEXT.to_string()
    } else {
        format!("**{}**: {}", kind.label(), message)
    }
}

/// A reader error that retrying won't fix, such as a revoked token: the reader is marked
/// failed rather than restarted, until its connection's token is replaced.
#[derive(Debug)]
pub struct FatalChannelError(pub String);

impl std::fmt::Display for FatalChannelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FatalChannelError {}

#[async_trait::async_trait]
pub trait VizierChannel {
    async fn run(&self) -> Result<()>;
    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }
}

/// Every channel connection's reader (Discord, Telegram, WhatsApp), reconciled against storage at start
/// and on every channel change. The HTTP server is not one of them: its host starts it.
pub struct ChannelReaders {
    connections: Arc<ChannelConnections>,
}

impl ChannelReaders {
    /// `gate` decides whether this node owns any reader right now: `vizier run --role all`
    /// passes [`AlwaysYes`], a Fleet node its per-integration leases (#167).
    ///
    /// [`AlwaysYes`]: crate::runtime::AlwaysYes
    pub fn new(deps: VizierDependencies, gate: Arc<dyn Gate>) -> Self {
        Self {
            connections: Arc::new(ChannelConnections::new(deps, gate)),
        }
    }

    /// Starts the readers and keeps them in step with storage. Never returns while healthy:
    /// a subsystem that returns is a stop (#51).
    pub async fn run(&self) -> Result<()> {
        self.connections.clone().watch().await;
        Err(anyhow::anyhow!("the channel watcher stopped"))
    }

    /// Stops every reader. Aborting [`ChannelReaders::run`] doesn't: each reader runs in a task
    /// of its own.
    pub async fn shutdown(&self) {
        self.connections.shutdown_all().await;
    }
}

/// What the agent is told of a file nobody fetched because it is over the upload limit; `None`
/// for one within it. `size` is what the platform says the file weighs.
#[cfg(any(feature = "channel-discord", feature = "channel-telegram", feature = "channel-whatsapp"))]
pub(crate) fn over_limit_note(filename: &str, size: u64, limit: Option<u64>) -> Option<String> {
    let limit = limit.filter(|limit| size > *limit)?;
    let mb = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
    Some(format!(
        "[The file {filename} ({:.1} MB) was not received: it is over this server's {:.0} MB limit]",
        mb(size),
        mb(limit)
    ))
}

/// What the agent is told of a voice message it has no way to listen to, because speech is
/// recognised on people's own computers and a chat platform isn't one. `None` when it can listen,
/// or was never meant to.
#[cfg(any(feature = "channel-discord", feature = "channel-whatsapp"))]
pub(crate) async fn unheard_note(deps: &VizierDependencies, agent_id: &str) -> Option<String> {
    use crate::storage::agent::AgentStorage;
    let config = deps.storage.get_agent(agent_id).await.ok().flatten()?;
    let hears = crate::speech::hears(&config, deps.config.local_speech);
    (hears == crate::speech::SpeechPlace::Device).then(|| crate::speech::UNHEARD_NOTE.to_string())
}

/// Say `notes` after what the person wrote.
#[cfg(any(feature = "channel-discord", feature = "channel-telegram", feature = "channel-whatsapp"))]
pub(crate) fn with_notes(text: String, notes: &[String]) -> String {
    let said = (!text.is_empty()).then_some(text);
    said.into_iter().chain(notes.iter().cloned()).collect::<Vec<_>>().join("\n\n")
}

/// The note put ahead of a reply to a turn that vizier's restart interrupted.
pub fn continued_note(resumed: bool, content: String) -> String {
    if resumed {
        format!("_continued after a restart_\n\n{content}")
    } else {
        content
    }
}

/// The one short notice a channel sends after a reply's text when an attachment cannot be
/// resolved or delivered: never silent, never a lost reply.
pub fn attachment_failure_notice(filename: &str) -> String {
    format!("[Attachment '{filename}' could not be sent]")
}

#[cfg(test)]
mod continued_tests {
    use super::continued_note;

    #[test]
    fn only_a_resumed_reply_is_marked() {
        assert_eq!(continued_note(false, "hi".into()), "hi");
        assert!(continued_note(true, "hi".into()).starts_with("_continued after a restart_"));
    }
}

#[cfg(all(test, any(feature = "channel-discord", feature = "channel-telegram", feature = "channel-whatsapp")))]
mod over_limit_tests {
    use super::{over_limit_note, with_notes};

    #[test]
    fn a_file_over_the_limit_is_named_with_both_sizes() {
        let mb = 1024 * 1024;
        assert_eq!(over_limit_note("a.mov", 25 * mb, Some(25 * mb)), None);
        assert_eq!(over_limit_note("a.mov", u64::MAX, None), None);
        let note = over_limit_note("a.mov", 40 * mb, Some(25 * mb)).unwrap();
        assert!(note.contains("a.mov (40.0 MB)") && note.contains("25 MB limit"), "{note}");
        assert_eq!(with_notes(String::new(), std::slice::from_ref(&note)), note);
        assert_eq!(with_notes("look".into(), &[]), "look");
        assert_eq!(with_notes("look".into(), std::slice::from_ref(&note)), format!("look\n\n{note}"));
    }
}

#[cfg(all(test, any(feature = "channel-discord", feature = "channel-whatsapp")))]
mod unheard_tests {
    use super::*;
    use crate::config::{LocalSpeech, VizierConfig};
    use crate::schema::agent::SttProvider;
    use crate::storage::agent::AgentStorage;

    /// Only an agent whose recogniser moved to people's computers says it can't listen.
    #[tokio::test]
    async fn a_voice_message_is_noted_only_when_nobody_here_can_listen() {
        for (local_speech, enabled, provider, noted) in [
            (LocalSpeech::Device, true, SttProvider::Whisper, true),
            (LocalSpeech::Device, true, SttProvider::Groq, false),
            (LocalSpeech::Device, false, SttProvider::Whisper, false),
            (LocalSpeech::Server, true, SttProvider::Whisper, false),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let config = VizierConfig { local_speech, ..VizierConfig::with_workspace(dir.path().to_path_buf()) };
            let deps = VizierDependencies::new(config).await.unwrap();
            let mut agent = crate::tests_support::agent_config("ada");
            agent.tools.stt.enabled = enabled;
            agent.tools.stt.settings.provider = provider.clone();
            deps.storage.create_agent("ada", &agent).await.unwrap();
            let note = unheard_note(&deps, "ada").await;
            assert_eq!(note.is_some(), noted, "{local_speech:?} {enabled} {provider:?}");
        }
    }
}
