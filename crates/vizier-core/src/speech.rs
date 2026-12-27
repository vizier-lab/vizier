//! Where an agent's listening and speaking run: nowhere, on this server, or on the person's own
//! computer. Everything that hears or speaks asks here, so no two of them disagree.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::agents::agent::model::usage::UsageScope;
use crate::config::LocalSpeech;
use crate::schema::usage::{MediaUnits, UsageKind};
use crate::dependencies::VizierDependencies;
use crate::schema::{AgentConfig, VizierAttachment, VizierSession};
use crate::storage::{VizierStorage, agent::AgentStorage};
use crate::usage::record::{Measured, MediaMeter, Reported, provider_name, wav_duration_ms};

/// Marks a usage record of speech that ran on a person's computer.
pub const ON_DEVICE: &str = "on_device";

/// What an agent is told of a voice message nobody on this server can listen to.
pub const UNHEARD_NOTE: &str = "[This is a voice message, and voice messages can't be listened to here. \
Say so, and ask the person to type it instead.]";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SpeechPlace {
    /// The agent doesn't do this.
    #[default]
    Off,
    /// The worker that runs the agent, itself or through a hosted provider.
    Server,
    /// The desktop app of whoever is talking to the agent.
    Device,
}

impl SpeechPlace {
    fn of(enabled: bool, own_model: bool, local: LocalSpeech) -> Self {
        match (enabled, own_model, local) {
            (false, _, _) => Self::Off,
            (true, true, LocalSpeech::Device) => Self::Device,
            (true, _, _) => Self::Server,
        }
    }
}

/// Where this agent's speech is recognised.
pub fn hears(config: &AgentConfig, local: LocalSpeech) -> SpeechPlace {
    let stt = &config.tools.stt;
    SpeechPlace::of(stt.enabled, stt.settings.provider.is_own_model(), local)
}

/// Where this agent's voice is made.
pub fn speaks(config: &AgentConfig, local: LocalSpeech) -> SpeechPlace {
    let tts = &config.tools.tts;
    SpeechPlace::of(tts.enabled, tts.settings.provider.is_own_model(), local)
}

/// What a client needs to know to talk to an agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentSpeechPlaces {
    pub hears: Hears,
    pub speaks: Speaks,
}

/// Where the agent's speech is recognised. The rest is present only for `device`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Hears {
    pub runs: SpeechPlace,
    /// The model the device recognises with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The language spoken; absent, the model works it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// Where the agent's voice is made. The rest is present only for `device`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Speaks {
    pub runs: SpeechPlace,
    /// The model the device speaks with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f32>,
}

pub fn places(config: &AgentConfig, local: LocalSpeech) -> AgentSpeechPlaces {
    let (stt, tts) = (&config.tools.stt.settings, &config.tools.tts.settings);
    AgentSpeechPlaces {
        hears: match hears(config, local) {
            SpeechPlace::Device => Hears {
                runs: SpeechPlace::Device,
                model: Some(stt.model.clone().unwrap_or_else(|| stt.provider.default_model().into())),
                language: stt.language.clone(),
            },
            runs => Hears { runs, ..Default::default() },
        },
        speaks: match speaks(config, local) {
            SpeechPlace::Device => Speaks {
                runs: SpeechPlace::Device,
                model: Some(tts.model.clone().unwrap_or_else(|| tts.provider.default_model().into())),
                voice: Some(tts.voice.clone().unwrap_or_else(|| tts.provider.default_voice().into())),
                speed: Some(tts.speed.unwrap_or(1.0)),
            },
            runs => Speaks { runs, ..Default::default() },
        },
    }
}

/// Note that a person's computer recognised `audio_ms` of speech for this conversation's agent.
pub fn record_heard(storage: Arc<VizierStorage>, session: VizierSession, audio_ms: u64) {
    record(storage, session, UsageKind::Transcription, MediaUnits { audio_ms, ..Default::default() });
}

/// The same for a voice message, whose length is measured here, not taken from the client.
pub fn record_recording(deps: &VizierDependencies, session: VizierSession, recording: VizierAttachment) {
    let (files, storage) = (deps.file_manager.clone(), deps.storage.clone());
    tokio::spawn(async move {
        let audio_ms = match files.resolve(&recording).await {
            Ok((_, bytes)) => wav_duration_ms(&bytes).unwrap_or(0),
            Err(e) => {
                tracing::debug!("the length of a voice message is unknown: {e}");
                0
            }
        };
        record_heard(storage, session, audio_ms);
    });
}

/// Note that a person's computer spoke `characters` of a reply, `audio_ms` long.
pub fn record_spoken(storage: Arc<VizierStorage>, session: VizierSession, characters: u64, audio_ms: u64) {
    record(storage, session, UsageKind::Speech, MediaUnits { characters, audio_ms, ..Default::default() });
}

/// Off the caller's path, like every usage record. How long the computer took isn't known here.
fn record(storage: Arc<VizierStorage>, session: VizierSession, kind: UsageKind, units: MediaUnits) {
    tokio::spawn(async move {
        let config = match storage.get_agent(&session.0).await {
            Ok(Some(config)) => config,
            Ok(None) => return,
            Err(e) => {
                tracing::warn!(agent_id = %session.0, "on-device speech not recorded: {e}");
                return;
            }
        };
        let told = places(&config, LocalSpeech::Device);
        let (provider, model) = match kind {
            UsageKind::Speech => (provider_name(&config.tools.tts.settings.provider), told.speaks.model),
            _ => (provider_name(&config.tools.stt.settings.provider), told.hears.model),
        };
        MediaMeter::new(session.0.clone(), provider, model.unwrap_or_default(), true, storage).record(
            &UsageScope::media(Some(session)),
            kind,
            Reported::default(),
            Measured { units, variant: Some(ON_DEVICE.into()), ..Default::default() },
            std::time::Duration::ZERO,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent::{SttProvider, TtsProvider};

    fn agent(stt: Option<SttProvider>, tts: Option<TtsProvider>) -> AgentConfig {
        let mut config = crate::tests_support::agent_config("ada");
        config.tools.stt.enabled = stt.is_some();
        config.tools.stt.settings.provider = stt.unwrap_or_default();
        config.tools.tts.enabled = tts.is_some();
        config.tools.tts.settings.provider = tts.unwrap_or_default();
        config
    }

    #[test]
    fn only_vizier_s_own_models_move_to_the_device() {
        use LocalSpeech::{Device, Server};
        let own = || agent(Some(SttProvider::Whisper), Some(TtsProvider::Kokoro));
        let hosted = || agent(Some(SttProvider::Groq), Some(TtsProvider::Openai));
        let offline = || agent(Some(SttProvider::Dummyplug), Some(TtsProvider::Dummyplug));
        for (config, local, place) in [
            (agent(None, None), Server, SpeechPlace::Off),
            (agent(None, None), Device, SpeechPlace::Off),
            (hosted(), Server, SpeechPlace::Server),
            (hosted(), Device, SpeechPlace::Server),
            (offline(), Device, SpeechPlace::Server),
            (own(), Server, SpeechPlace::Server),
            (own(), Device, SpeechPlace::Device),
        ] {
            assert_eq!(hears(&config, local), place, "hearing, {local:?}");
            assert_eq!(speaks(&config, local), place, "speaking, {local:?}");
        }
    }

    #[test]
    fn a_client_is_told_the_model_only_when_it_runs_it() {
        let config = agent(Some(SttProvider::Dummyplug), Some(TtsProvider::Kokoro));
        assert_eq!(
            serde_json::to_value(places(&config, LocalSpeech::Device)).unwrap(),
            serde_json::json!({
                "hears": { "runs": "server" },
                "speaks": { "runs": "device", "model": "Kokoro-82M", "voice": "af", "speed": 1.0 }
            })
        );
        assert_eq!(
            serde_json::to_value(places(&config, LocalSpeech::Server)).unwrap(),
            serde_json::json!({ "hears": { "runs": "server" }, "speaks": { "runs": "server" } })
        );
    }
}
