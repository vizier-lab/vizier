//! The one seam a session reaches its speech providers through.
//!
//! One trait, so a session is written once and the tests fake one implementation instead of two
//! providers. The cascade implementation is the only one that ships: recognise the clip, then
//! synthesise each segment. A speech-to-speech adapter would be a second implementation behind the
//! same trait, and is deliberately out of scope.

use std::sync::Arc;

use crate::Result;
use crate::schema::AgentConfig;
use crate::stt::VizierStt;
use crate::tts::VizierTts;

/// What a session needs from speech: hear a clip, say a sentence.
#[async_trait::async_trait]
pub trait LiveVoiceEngines: Send + Sync {
    /// The clip as text. An empty string is "nothing intelligible", not an error.
    async fn transcribe(&self, wav: &[u8], filename: &str, language: Option<&str>)
    -> Result<String>;
    /// The sentence as audio, in whatever container the provider returns.
    async fn speak(&self, text: &str) -> Result<Vec<u8>>;
    /// Whether there is a voice at all. Without one a call answers in text.
    fn can_speak(&self) -> bool {
        true
    }
}

/// The shipped implementation: the existing recogniser and voice, in sequence.
pub struct CascadeEngines {
    stt: VizierStt,
    voice: Option<Voice>,
}

struct Voice {
    tts: VizierTts,
    name: String,
    speed: f32,
}

impl CascadeEngines {
    /// Build from the agent's own Speech-to-Text and Text-to-Speech settings. An agent with
    /// Text-to-Speech off has no voice; one whose voice is on but cannot start is an error.
    pub async fn of_agent(
        config: &AgentConfig,
        deps: &crate::dependencies::VizierDependencies,
        agent_id: &str,
    ) -> Result<Self> {
        let workspace = &deps.config.workspace;
        let stt = VizierStt::new(&config.tools.stt.settings, deps, workspace, agent_id).await?;
        let voice = if config.tools.tts.enabled {
            let settings = &config.tools.tts.settings;
            Some(Voice {
                tts: VizierTts::new(settings, deps, workspace, agent_id).await?,
                name: settings
                    .voice
                    .clone()
                    .unwrap_or_else(|| settings.provider.default_voice().to_string()),
                speed: settings.speed.unwrap_or(1.0),
            })
        } else {
            None
        };
        Ok(Self { stt, voice })
    }
}

#[async_trait::async_trait]
impl LiveVoiceEngines for CascadeEngines {
    async fn transcribe(
        &self,
        wav: &[u8],
        filename: &str,
        language: Option<&str>,
    ) -> Result<String> {
        // The caller scopes the call to its conversation.
        let scope = crate::agents::agent::model::usage::media_scope();
        let text = self.stt.transcribe(wav, filename, language, &scope).await?;
        Ok(text.trim().to_string())
    }

    async fn speak(&self, text: &str) -> Result<Vec<u8>> {
        let Some(voice) = &self.voice else {
            return Err(crate::VizierError("the agent has no voice".into()));
        };
        let scope = crate::agents::agent::model::usage::media_scope();
        voice.tts.generate_speech(text, &voice.name, voice.speed, &scope).await
    }

    fn can_speak(&self) -> bool {
        self.voice.is_some()
    }
}

/// The engines one session holds, or the reason it has none.
pub type SharedEngines = Arc<dyn LiveVoiceEngines>;

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake that records what it was asked, which is what the session tests need.
    pub struct FakeEngines {
        pub transcript: String,
        pub fail_speech: bool,
    }

    #[async_trait::async_trait]
    impl LiveVoiceEngines for FakeEngines {
        async fn transcribe(
            &self,
            _wav: &[u8],
            _filename: &str,
            _language: Option<&str>,
        ) -> Result<String> {
            Ok(self.transcript.clone())
        }

        async fn speak(&self, text: &str) -> Result<Vec<u8>> {
            if self.fail_speech {
                return Err(crate::VizierError("the voice provider refused".into()));
            }
            // One silent 20 ms of PCM16 per segment, so a test can count segments by length.
            Ok(vec![0u8; text.len().min(320) * 2])
        }
    }
}
