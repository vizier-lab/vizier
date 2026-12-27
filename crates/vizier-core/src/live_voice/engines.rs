//! The one seam a session reaches speech through.
//!
//! One trait, so a session is written once and the tests fake one implementation. The shipped one
//! asks the worker that runs the agent: whoever holds a call's connection loads no speech model and
//! needs no speech provider's key.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::agents_client::{AgentUnavailable, AgentUnavailableReason, AgentsClient, NO_VOICE, refusal};
use crate::dependencies::VizierDependencies;
use crate::schema::{AgentConfig, VizierAttachment, VizierSession};
use crate::speech::{self, SpeechPlace};
use crate::{Result, VizierError};

/// What a session needs from speech: hear a clip, say a sentence.
#[async_trait::async_trait]
pub trait LiveVoiceEngines: Send + Sync {
    /// A stored recording as text. An empty string is "nothing intelligible", not an error.
    async fn transcribe(&self, recording: &VizierAttachment) -> Result<String>;
    /// The sentence as PCM16 mono at 16 kHz.
    async fn speak(&self, text: &str) -> Result<Vec<u8>>;
    /// Whether there is a voice at all. Without one a call answers in text.
    fn can_speak(&self) -> bool {
        true
    }
}

/// The engines one session holds, or the reason it has none.
pub type SharedEngines = Arc<dyn LiveVoiceEngines>;

/// The agent's own recogniser and voice, on the worker that runs it.
pub struct AgentSpeech {
    agents: Arc<dyn AgentsClient>,
    session: VizierSession,
    /// What the saved settings said. The worker knows better: it may have been saved elsewhere.
    has_voice: AtomicBool,
}

impl AgentSpeech {
    pub fn new(agents: Arc<dyn AgentsClient>, session: VizierSession, has_voice: bool) -> Self {
        Self { agents, session, has_voice: AtomicBool::new(has_voice) }
    }

    pub fn of_call(deps: &VizierDependencies, session: &VizierSession, config: &AgentConfig) -> SharedEngines {
        let has_voice = speech::speaks(config, deps.config.local_speech) == SpeechPlace::Server;
        Arc::new(Self::new(deps.agents.clone(), session.clone(), has_voice))
    }
}

/// A failure in words for the person on the call. Refusals keep their marker, which is read.
fn in_words(error: VizierError) -> VizierError {
    match AgentUnavailable::parse(&error.0) {
        Some(AgentUnavailable { reason: AgentUnavailableReason::NoOwner, .. }) => {
            VizierError("the agent isn't running right now; try again in a moment".into())
        }
        Some(_) => VizierError("the agent's worker didn't answer; try again in a moment".into()),
        None => error,
    }
}

#[async_trait::async_trait]
impl LiveVoiceEngines for AgentSpeech {
    async fn transcribe(&self, recording: &VizierAttachment) -> Result<String> {
        self.agents.transcribe(&self.session.0, &self.session, recording).await.map_err(in_words)
    }

    async fn speak(&self, text: &str) -> Result<Vec<u8>> {
        let said = self.agents.speak(&self.session.0, &self.session, text).await;
        if let Err(e) = &said
            && refusal(&e.0).as_deref() == Some(NO_VOICE)
        {
            self.has_voice.store(false, Ordering::SeqCst);
        }
        said.map_err(in_words)
    }

    fn can_speak(&self) -> bool {
        self.has_voice.load(Ordering::SeqCst)
    }
}
