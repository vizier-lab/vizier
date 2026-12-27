//! Listening and speaking on this computer, for agents whose server leaves that to the app. The
//! work is `vizier_core::local_speech`; here are the models it may use and the page's way to it.
//!
//! For *This computer* the page asks for none of this: the engine in the app does its own speech.

pub mod commands;
pub mod models;

use std::path::{Path, PathBuf};

use vizier_core::local_speech::LocalSpeech;

/// Models are kept beside the workspace, not in it: they belong to the computer, whichever server
/// its person is signed in to. What *This computer*'s engine has already is reused.
pub fn library(data_dir: &Path, workspace: &Path) -> LocalSpeech {
    let reuse: PathBuf = workspace.join(".runtime");
    LocalSpeech::new(data_dir.join("speech"), Some(reuse), models::MODELS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_core::local_speech::{SpeechKind, SpeechState};

    #[test]
    fn every_model_is_pinned_and_fits_its_folder() {
        let mut names = std::collections::HashSet::new();
        for model in models::MODELS {
            assert!(names.insert((model.kind, model.name)), "{} is listed twice", model.name);
            let revision = model.source.trim_end_matches('/').rsplit('/').next().unwrap();
            assert!(revision.len() == 40 && model.source.starts_with("https://huggingface.co/"), "{}", model.source);
            for file in model.files.iter().chain(model.voices) {
                assert_eq!(file.sha256.len(), 64, "{}", file.path);
                assert!(file.bytes > 0 && !file.path.contains("..") && !file.path.starts_with('/'), "{}", file.path);
            }
        }
    }

    #[test]
    fn the_models_agents_start_with_are_supported() {
        let dir = tempfile::tempdir().unwrap();
        let speech = library(dir.path(), &dir.path().join("workspace"));
        let small = speech.status(SpeechKind::Stt, "ggml-small", None).unwrap();
        assert_eq!((small.state, small.bytes), (SpeechState::Missing, 487_601_967));
        let voice = speech.status(SpeechKind::Tts, "Kokoro-82M", Some("af")).unwrap();
        assert_eq!(voice.bytes, 327_212_226 + 2_351 + 523_425);
        assert!(speech.status(SpeechKind::Stt, "someone/ggml-small", None).is_err());
    }

    /// The published files are where the list says, are what it says, and work. It downloads
    /// about 400 MB: `cargo test --lib -- --ignored --nocapture the_published_models`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "downloads real models"]
    async fn the_published_models_download_speak_and_listen() {
        let dir = tempfile::tempdir().unwrap();
        let speech = library(dir.path(), &dir.path().join("workspace"));
        for (kind, name, voice) in [(SpeechKind::Tts, "Kokoro-82M", Some("af")), (SpeechKind::Stt, "ggml-tiny", None)] {
            let started = std::time::Instant::now();
            let status = speech.download(kind, name, voice).await.unwrap();
            assert_eq!(status.state, SpeechState::Ready, "{name}");
            eprintln!("{name}: {} bytes in {:?}", status.bytes, started.elapsed());
        }
        for round in ["first", "loaded"] {
            let started = std::time::Instant::now();
            let pcm = speech.say("Kokoro-82M", "The quick brown fox jumps over the lazy dog.", "af", 1.0).await.unwrap();
            let sound = pcm.len() as f32 / 32_000.0;
            eprintln!("{round}: {sound:.1} s of sound in {:?}", started.elapsed());
            let started = std::time::Instant::now();
            let text = speech.transcribe("ggml-tiny", &wav(&pcm), "said.wav", Some("en")).await.unwrap();
            eprintln!("{round}: {text:?} in {:?}", started.elapsed());
            assert!(text.to_lowercase().contains("brown fox"), "{text}");
        }
    }

    fn wav(pcm: &[u8]) -> Vec<u8> {
        let mut wav = vizier_core::live_voice::utterance::wav_header(pcm.len() / 2).to_vec();
        wav.extend_from_slice(pcm);
        wav
    }
}
