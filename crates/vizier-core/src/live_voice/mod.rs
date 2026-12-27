//! Live voice: a spoken conversation with an agent.
//!
//! Always compiled: there is no build without it, so the only switch is the per-agent
//! `live_voice.enabled` setting, off by default. The worker that runs the agent hears and speaks,
//! through [`engines`]; whoever holds the connection only carries the call.
//!
//!
//! - [`frame`]: the wire types. Control and audio are **separate types**, so a `SessionFrame` — the
//!   broadcast — cannot carry audio by construction.
//! - [`utterance`]: one utterance's PCM, and the WAV a recogniser is handed.
//! - [`waiting`]: the sentences being recognised, sent in the order they were said.
//! - [`segmenter`]: reply text into speakable segments.
//! - [`session`]: one call, and the registry of them.

pub mod engines;
pub mod frame;
pub mod pcm;
pub mod segmenter;
pub mod session;
pub mod utterance;
pub mod waiting;

pub use frame::{
    CHUNK_BASE64, CHUNK_BYTES, CHUNK_SAMPLES, ClientAction, DeviceSpeech, EndReason, FORMAT, InterruptReason,
    LiveVoiceControl, LiveVoiceSay, LiveVoiceSpeech, MAX_AUDIO_FRAME_BASE64, SAMPLE_RATE, SessionState, SpeechKind,
};
pub use engines::{AgentSpeech, LiveVoiceEngines, SharedEngines};
pub use segmenter::{Segment, segment};
pub use session::{KeyOrigin, LiveVoiceSession, LiveVoiceSessions, UtteranceOutcome};
pub use utterance::{MIN_UTTERANCE_MS, Utterance, wav_header};
pub use waiting::{Sentence, Words};

/// Where a worker leaves speech too long for one bus message, until the caller has read it.
pub const SPEECH_BLOBS: &str = "speech";

/// How many audio frames may sit in one socket's outbound queue before the rest of that episode is
/// dropped (contract §Delivery path). 16 frames is ~1.6 s of speech: past that the person is
/// hearing the past, and the audio is worth less than the text that shares the socket.
pub const LIVE_VOICE_SOCKET_BACKLOG: usize = 16;

/// How often the runtime looks for calls whose client is gone.
pub const ABANDONED_SWEEP: std::time::Duration = std::time::Duration::from_secs(1);

/// How long a call waits for a client whose connection closed. The client gives up after the same
/// time.
pub const RECONNECT_WINDOW: std::time::Duration = std::time::Duration::from_secs(30);

/// The top-level key every server frame carries, so a client that does not know it ignores it.
pub const FRAME_KEY: &str = "live_voice";
