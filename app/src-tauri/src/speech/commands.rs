//! The page's commands. Its main window and the companion's use them; a window an agent browses in
//! gets none of the app's commands.

use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Emitter, Manager, State};
use vizier_core::local_speech::{LocalSpeech, SpeechError, SpeechKind, SpeechStatus};

type Reply<T> = Result<T, SpeechError>;

pub fn setup(app: &AppHandle, speech: LocalSpeech) {
    let mut changes = speech.changes();
    app.manage(speech);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match changes.recv().await {
                Ok(status) => drop(app.emit("desktop://speech", status)),
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            }
        }
    });
}

#[tauri::command]
pub fn speech_models(speech: State<'_, LocalSpeech>) -> Vec<SpeechStatus> {
    speech.list()
}

#[tauri::command]
pub fn speech_status(
    kind: SpeechKind,
    name: String,
    voice: Option<String>,
    speech: State<'_, LocalSpeech>,
) -> Reply<SpeechStatus> {
    speech.status(kind, &name, voice.as_deref())
}

#[tauri::command]
pub async fn speech_download(
    kind: SpeechKind,
    name: String,
    voice: Option<String>,
    speech: State<'_, LocalSpeech>,
) -> Reply<SpeechStatus> {
    speech.download(kind, &name, voice.as_deref()).await
}

#[tauri::command]
pub fn speech_cancel(kind: SpeechKind, name: String, speech: State<'_, LocalSpeech>) -> Reply<()> {
    speech.cancel(kind, &name)
}

#[tauri::command]
pub async fn speech_delete(kind: SpeechKind, name: String, speech: State<'_, LocalSpeech>) -> Reply<()> {
    speech.delete(kind, &name).await
}

#[tauri::command]
pub async fn speech_keep(kind: SpeechKind, name: String, on: bool, speech: State<'_, LocalSpeech>) -> Reply<()> {
    speech.keep(kind, &name, on).await
}

/// The recording is the request's own bytes; what else there is to know comes in its headers.
#[tauri::command]
pub async fn speech_transcribe(request: Request<'_>, speech: State<'_, LocalSpeech>) -> Reply<String> {
    let header = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok());
    let (Some(name), InvokeBody::Raw(audio)) = (header("x-speech-model"), request.body()) else {
        return Err(SpeechError::Failed { message: "a recording is raw bytes with an x-speech-model".into() });
    };
    let filename = header("x-speech-file").unwrap_or("recording.wav");
    speech.transcribe(name, audio, filename, header("x-speech-language")).await
}

/// PCM16 mono 16 kHz.
#[tauri::command]
pub async fn speech_say(
    name: String,
    text: String,
    voice: String,
    speed: f32,
    speech: State<'_, LocalSpeech>,
) -> Reply<Response> {
    speech.say(&name, &text, &voice, speed).await.map(Response::new)
}
