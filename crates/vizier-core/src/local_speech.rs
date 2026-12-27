//! Vizier's own speech models on a person's computer, for a client that listens and speaks there
//! instead of on the server: getting them, keeping them, and using them.
//!
//! The caller brings the list of models, each with its files, their sizes and their checksums. A
//! name that comes from a server is only ever looked up in that list, so it can't lead to another
//! address or another folder.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::{broadcast, watch};
use tokio::time::Instant;

use crate::download::{self, Expected, Fetch, FetchError, hex};
use crate::local_models::{LocalModel, LocalModels};
use crate::{stt::whisper, tts::kokoro};

/// A model nobody has used for this long leaves the memory.
const IDLE: Duration = Duration::from_secs(5 * 60);

/// How long one [`LocalSpeech::keep`] marks a model as used by a call.
const KEPT: Duration = Duration::from_secs(45);

/// Tries for one file. A person is watching, and can press "Try again".
const ATTEMPTS: u32 = 3;

/// A connection that sends nothing for this long is gone.
const SILENCE: Duration = Duration::from_secs(30);

/// Progress is told at most this often.
const TELL_EVERY: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechKind {
    Stt,
    Tts,
}

/// One published file: where it goes in the model's folder, and what it must be.
#[derive(Debug)]
pub struct SpeechFile {
    pub path: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

#[derive(Debug)]
pub struct SpeechModel {
    pub kind: SpeechKind,
    pub name: &'static str,
    /// The address the files' paths are added to.
    pub source: &'static str,
    /// What the model can't work without.
    pub files: &'static [SpeechFile],
    /// Voices, each fetched when somebody wants it.
    pub voices: &'static [SpeechFile],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechState {
    Missing,
    Downloading,
    Ready,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum SpeechError {
    /// Bytes that are still to come, and bytes the disk has left.
    NoSpace { needed: u64, free: u64 },
    UnsupportedModel,
    /// It isn't on this computer. Listening and speaking never download.
    NotReady,
    InUse,
    Cancelled,
    Offline,
    Failed { message: String },
}

impl std::fmt::Display for SpeechError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSpace { needed, free } => write!(f, "{needed} bytes are needed and {free} are free"),
            Self::UnsupportedModel => f.write_str("this app doesn't have that speech model"),
            Self::NotReady => f.write_str("the speech model isn't on this computer"),
            Self::InUse => f.write_str("the speech model is in use"),
            Self::Cancelled => f.write_str("the download was cancelled"),
            Self::Offline => f.write_str("the download server can't be reached"),
            Self::Failed { message } => f.write_str(message),
        }
    }
}

impl std::error::Error for SpeechError {}

impl From<crate::VizierError> for SpeechError {
    fn from(e: crate::VizierError) -> Self {
        Self::Failed { message: e.0 }
    }
}

type Outcome<T> = std::result::Result<T, SpeechError>;

/// One model on this computer, as far as it is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpeechStatus {
    pub kind: SpeechKind,
    pub name: &'static str,
    pub state: SpeechState,
    /// The size of what was asked about: the model, with one voice if it speaks.
    pub bytes: u64,
    /// How much of that is here.
    pub done: u64,
    /// A call uses it now, so it can't be deleted.
    pub in_use: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<SpeechError>,
}

type Key = (SpeechKind, &'static str);

/// What the process knows of a model beyond its files.
#[derive(Default)]
struct Live {
    download: Option<Running>,
    failed: Option<SpeechError>,
    /// Somebody is listening or speaking with it this moment.
    working: usize,
    kept_until: Option<Instant>,
    used: Option<Instant>,
    loaded: Option<Loaded>,
}

struct Running {
    stop: watch::Sender<bool>,
    ended: watch::Receiver<Option<Outcome<()>>>,
    bytes: u64,
    done: u64,
}

/// Holding it keeps the model in memory.
#[derive(Clone)]
enum Loaded {
    Whisper(Arc<LocalModel<whisper_rs::WhisperContext>>),
    Kokoro(Arc<LocalModel<Box<dyn any_tts::TtsModel>>>),
}

struct Inner {
    root: PathBuf,
    /// Another folder laid out like this one, whose files are taken instead of downloaded.
    reuse: Option<PathBuf>,
    catalogue: &'static [SpeechModel],
    live: parking_lot::Mutex<HashMap<Key, Live>>,
    models: LocalModels,
    changes: broadcast::Sender<SpeechStatus>,
    free_space: fn(&Path) -> Option<u64>,
}

/// The speech models of this computer. Cloning shares them.
#[derive(Clone)]
pub struct LocalSpeech(Arc<Inner>);

impl LocalSpeech {
    /// Models live in `root`. `reuse` is the `.runtime` folder of a workspace on this computer.
    pub fn new(root: PathBuf, reuse: Option<PathBuf>, catalogue: &'static [SpeechModel]) -> Self {
        Self::with_disk(root, reuse, catalogue, free_space)
    }

    fn with_disk(
        root: PathBuf,
        reuse: Option<PathBuf>,
        catalogue: &'static [SpeechModel],
        free_space: fn(&Path) -> Option<u64>,
    ) -> Self {
        let speech = Self(Arc::new(Inner {
            root,
            reuse,
            catalogue,
            live: Default::default(),
            models: LocalModels::default(),
            changes: broadcast::channel(256).0,
            free_space,
        }));
        speech.sweep();
        speech
    }

    /// Remove what a download left behind when the app was closed in the middle of it.
    fn sweep(&self) {
        for model in self.0.catalogue {
            let dir = self.dir(model);
            for path in model.files.iter().chain(model.voices).map(|f| dir.join(f.path)) {
                let _ = std::fs::remove_file(path.with_extension("part"));
            }
        }
    }

    /// Every change of any model's status.
    pub fn changes(&self) -> broadcast::Receiver<SpeechStatus> {
        self.0.changes.subscribe()
    }

    /// Every supported model. One that is here is as large as what it takes on the disk.
    pub fn list(&self) -> Vec<SpeechStatus> {
        let models = self.0.catalogue.iter();
        models.map(|model| self.status_of(model, &self.wanted(model, None, true))).collect()
    }

    pub fn status(&self, kind: SpeechKind, name: &str, voice: Option<&str>) -> Outcome<SpeechStatus> {
        let model = self.find(kind, name)?;
        Ok(self.status_of(model, &self.wanted(model, voice, false)))
    }

    /// The supported model a server's name stands for, among them the names agents were saved with
    /// before.
    fn find(&self, kind: SpeechKind, name: &str) -> Outcome<&'static SpeechModel> {
        let name = name.trim();
        let published = kind == SpeechKind::Tts && name == "hexgrad/Kokoro-82M";
        if name.contains(['/', '\\']) && !published {
            return Err(SpeechError::UnsupportedModel);
        }
        let name = match kind {
            SpeechKind::Stt => whisper::ggml_artifact(name),
            SpeechKind::Tts => kokoro::resolve_repo(name).1,
        };
        let mut models = self.0.catalogue.iter();
        models.find(|m| m.kind == kind && m.name == name).ok_or(SpeechError::UnsupportedModel)
    }

    fn dir(&self, model: &SpeechModel) -> PathBuf {
        self.0.root.join(folder(model))
    }

    /// The files that make `model` usable with `voice`; with `all`, also every other voice here.
    fn wanted(&self, model: &'static SpeechModel, voice: Option<&str>, all: bool) -> Vec<&'static SpeechFile> {
        // The big file last: a download that is cut off has the least to repeat.
        let mut files: Vec<_> = model.files.iter().collect();
        if model.voices.is_empty() {
            return files;
        }
        let path = format!("voices/{}.pt", kokoro::resolve_voice(voice.unwrap_or_default()));
        let dir = self.dir(model);
        let voices = model.voices.iter().filter(|v| v.path == path || (all && here(&dir, v)));
        files.extend(voices);
        files.sort_by_key(|file| file.bytes);
        files
    }

    fn status_of(&self, model: &'static SpeechModel, files: &[&SpeechFile]) -> SpeechStatus {
        let dir = self.dir(model);
        let bytes = files.iter().map(|f| f.bytes).sum();
        let done = files.iter().filter(|f| here(&dir, f)).map(|f| f.bytes).sum();
        let mut status = SpeechStatus {
            kind: model.kind,
            name: model.name,
            state: if done == bytes { SpeechState::Ready } else { SpeechState::Missing },
            bytes,
            done,
            in_use: false,
            error: None,
        };
        let live = self.0.live.lock();
        let Some(live) = live.get(&key(model)) else { return status };
        status.in_use = live.in_use();
        if let Some(running) = &live.download {
            status.state = SpeechState::Downloading;
            (status.bytes, status.done) = (running.bytes, running.done);
        } else if status.state != SpeechState::Ready
            && let Some(error) = &live.failed
        {
            status.state = SpeechState::Failed;
            status.error = Some(error.clone());
        }
        status
    }

    fn tell(&self, model: &'static SpeechModel) {
        let _ = self.0.changes.send(self.status_of(model, &self.wanted(model, None, false)));
    }

    /// Get a model, with a voice if it speaks, and return once it is here. Callers at the same
    /// time wait for one download, which goes on when they leave.
    pub async fn download(&self, kind: SpeechKind, name: &str, voice: Option<&str>) -> Outcome<SpeechStatus> {
        let model = self.find(kind, name)?;
        loop {
            let files = self.wanted(model, voice, false);
            let mut ended = {
                let mut live = self.0.live.lock();
                let live = live.entry(key(model)).or_default();
                match &live.download {
                    Some(running) => running.ended.clone(),
                    None => {
                        let dir = self.dir(model);
                        if files.iter().all(|f| here(&dir, f)) {
                            live.failed = None;
                            break;
                        }
                        self.start(model, files, live)
                    }
                }
            };
            let ended = ended.wait_for(Option::is_some).await.map(|outcome| outcome.clone());
            match ended {
                // Somebody else's download may have been for another voice: look again.
                Ok(Some(Ok(()))) => {}
                Ok(Some(Err(e))) => return Err(e),
                Ok(None) | Err(_) => return Err(SpeechError::Failed { message: "the download stopped".into() }),
            }
        }
        self.status(kind, name, voice)
    }

    fn start(
        &self,
        model: &'static SpeechModel,
        files: Vec<&'static SpeechFile>,
        live: &mut Live,
    ) -> watch::Receiver<Option<Outcome<()>>> {
        let (stop, stopped) = watch::channel(false);
        let (end, ended) = watch::channel(None);
        live.failed = None;
        live.download = Some(Running {
            stop,
            ended: ended.clone(),
            bytes: files.iter().map(|f| f.bytes).sum(),
            done: 0,
        });
        let this = self.clone();
        tokio::spawn(async move {
            this.tell(model);
            let outcome = this.fetch_all(model, &files, stopped).await;
            {
                let mut live = this.0.live.lock();
                let live = live.entry(key(model)).or_default();
                live.download = None;
                live.failed = outcome.clone().err().filter(|e| *e != SpeechError::Cancelled);
            }
            if let Err(e) = &outcome {
                tracing::warn!("speech model '{}' was not downloaded: {e}", model.name);
            }
            this.tell(model);
            let _ = end.send(Some(outcome));
        });
        ended
    }

    async fn fetch_all(
        &self,
        model: &'static SpeechModel,
        files: &[&'static SpeechFile],
        stopped: watch::Receiver<bool>,
    ) -> Outcome<()> {
        let failed = |message: String| SpeechError::Failed { message };
        let dir = self.dir(model);
        for file in files {
            let folder = dir.join(file.path).parent().map(Path::to_path_buf).unwrap_or_default();
            std::fs::create_dir_all(folder).map_err(|e| failed(format!("create the model's folder: {e}")))?;
        }

        let (mut done, mut missing) = (0, vec![]);
        for file in files {
            match here(&dir, file) || self.take(model, file).await {
                true => done += file.bytes,
                false => missing.push(*file),
            }
        }
        let needed = missing.iter().map(|f| f.bytes).sum();
        if let Some(free) = (self.0.free_space)(&dir)
            && free < needed
        {
            return Err(SpeechError::NoSpace { needed, free });
        }

        let client = reqwest::Client::builder()
            .user_agent("vizier")
            .read_timeout(SILENCE)
            .build()
            .map_err(|e| failed(format!("build download client: {e}")))?;
        for file in missing {
            let what = Fetch {
                url: &format!("{}{}", model.source, file.path),
                dest: &dir.join(file.path),
                label: file.path,
                optional: false,
                attempts: ATTEMPTS,
                expected: Some(Expected { bytes: file.bytes, sha256: file.sha256 }),
                cancel: Some(stopped.clone()),
            };
            let mut told = Instant::now();
            download::fetch(&client, &what, &mut |bytes, _| {
                if let Some(running) = &mut self.0.live.lock().entry(key(model)).or_default().download {
                    running.done = done + bytes;
                }
                if told.elapsed() >= TELL_EVERY {
                    told = Instant::now();
                    self.tell(model);
                }
            })
            .await
            .map_err(|e| match e {
                FetchError::Cancelled => SpeechError::Cancelled,
                FetchError::Network(why) => {
                    tracing::warn!("{why}");
                    SpeechError::Offline
                }
                FetchError::Failed(message) => SpeechError::Failed { message },
            })?;
            done += file.bytes;
        }
        Ok(())
    }

    /// Take a file from the workspace of an engine that runs on this computer: a hard link costs
    /// no space, and a copy still saves the download. `false` when it has to be downloaded.
    async fn take(&self, model: &'static SpeechModel, file: &'static SpeechFile) -> bool {
        let Some(reuse) = &self.0.reuse else { return false };
        let (from, to) = (reuse.join(folder(model)), self.dir(model));
        let taken = tokio::task::spawn_blocking(move || {
            if !here(&from, file) || !is_published(&from.join(file.path), file) {
                return false;
            }
            let (from, to) = (from.join(file.path), to.join(file.path));
            let part = to.with_extension("part");
            let _ = std::fs::remove_file(&part);
            let placed = std::fs::hard_link(&from, &part).or_else(|_| std::fs::copy(&from, &part).map(|_| ()));
            let placed = placed.and_then(|()| std::fs::rename(&part, &to));
            if let Err(e) = &placed {
                let _ = std::fs::remove_file(&part);
                tracing::debug!("{} was not reused: {e}", from.display());
            }
            placed.is_ok()
        });
        taken.await.unwrap_or(false)
    }

    /// Stop a running download. Nothing happens when there is none.
    pub fn cancel(&self, kind: SpeechKind, name: &str) -> Outcome<()> {
        let model = self.find(kind, name)?;
        if let Some(Live { download: Some(running), .. }) = self.0.live.lock().get(&key(model)) {
            let _ = running.stop.send(true);
        }
        Ok(())
    }

    /// Remove a model, with all its voices.
    pub async fn delete(&self, kind: SpeechKind, name: &str) -> Outcome<()> {
        let model = self.find(kind, name)?;
        {
            let mut live = self.0.live.lock();
            let live = live.entry(key(model)).or_default();
            if live.in_use() || live.download.is_some() {
                return Err(SpeechError::InUse);
            }
            live.loaded = None;
            live.failed = None;
        }
        let removed = tokio::fs::remove_dir_all(self.dir(model)).await;
        self.tell(model);
        match removed {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(SpeechError::Failed { message: format!("delete the model: {e}") })
            }
            _ => Ok(()),
        }
    }

    /// A call uses this model: load it ahead of the first sentence, and don't let it be deleted or
    /// leave the memory. A call says so again every half a minute, and says `false` at its end; one
    /// that vanished is forgotten.
    pub async fn keep(&self, kind: SpeechKind, name: &str, on: bool) -> Outcome<()> {
        let model = self.find(kind, name)?;
        let working = on.then(|| self.work(model, None)).transpose()?;
        self.0.live.lock().entry(key(model)).or_default().kept_until = on.then(|| Instant::now() + KEPT);
        self.tell(model);
        if working.is_some() {
            self.load(model).await?;
        }
        Ok(())
    }

    /// The words in a recording, in any format a recorder makes.
    pub async fn transcribe(&self, name: &str, audio: &[u8], filename: &str, language: Option<&str>) -> Outcome<String> {
        let model = self.find(SpeechKind::Stt, name)?;
        let _working = self.work(model, None)?;
        let pcm = whisper::decode(audio, filename).await?;
        match self.load(model).await? {
            Loaded::Whisper(slot) => {
                let ctx = slot.loaded().ok_or(SpeechError::NotReady)?;
                Ok(whisper::recognise(ctx, pcm, language).await?)
            }
            Loaded::Kokoro(_) => Err(SpeechError::UnsupportedModel),
        }
    }

    /// `text` as PCM16 mono 16 kHz, what a call carries.
    pub async fn say(&self, name: &str, text: &str, voice: &str, speed: f32) -> Outcome<Vec<u8>> {
        let model = self.find(SpeechKind::Tts, name)?;
        let _working = self.work(model, Some(voice))?;
        match self.load(model).await? {
            Loaded::Kokoro(slot) => {
                let tts = slot.loaded().ok_or(SpeechError::NotReady)?;
                let wav = kokoro::speak(tts, text, &kokoro::resolve_voice(voice), speed).await?;
                Ok(crate::live_voice::pcm::to_pcm16_16k(&wav))
            }
            Loaded::Whisper(_) => Err(SpeechError::UnsupportedModel),
        }
    }

    /// Mark the model busy while the returned value lives. Refused when it isn't all here.
    fn work(&self, model: &'static SpeechModel, voice: Option<&str>) -> Outcome<Working> {
        let dir = self.dir(model);
        if !self.wanted(model, voice, false).iter().all(|f| here(&dir, f)) {
            return Err(SpeechError::NotReady);
        }
        self.0.live.lock().entry(key(model)).or_default().working += 1;
        Ok(Working { speech: self.clone(), model })
    }

    /// The model in memory, loaded once however many ask.
    async fn load(&self, model: &'static SpeechModel) -> Outcome<Loaded> {
        let dir = self.dir(model);
        let file = model.files.first().map(|f| dir.join(f.path)).unwrap_or_default();
        let loaded = {
            let mut live = self.0.live.lock();
            let live = live.entry(key(model)).or_default();
            live.loaded
                .get_or_insert_with(|| match model.kind {
                    SpeechKind::Stt => Loaded::Whisper(Arc::new(self.0.models.whisper(file.clone()))),
                    SpeechKind::Tts => Loaded::Kokoro(Arc::new(self.0.models.kokoro(dir.clone()))),
                })
                .clone()
        };
        match &loaded {
            Loaded::Whisper(slot) => drop(slot.get_or_load(move || whisper::load(&file)).await?),
            Loaded::Kokoro(slot) => drop(slot.get_or_load(move || kokoro::load(&dir)).await?),
        }
        Ok(loaded)
    }

    /// Free the model if nobody has used it for [`IDLE`].
    fn rest(&self, model: &'static SpeechModel) {
        let this = Arc::downgrade(&self.0);
        tokio::spawn(async move {
            tokio::time::sleep(IDLE).await;
            let Some(this) = this.upgrade() else { return };
            if let Some(live) = this.live.lock().get_mut(&key(model))
                && !live.in_use()
                && live.used.is_none_or(|used| used.elapsed() >= IDLE)
            {
                live.loaded = None;
            }
        });
    }
}

impl Live {
    fn in_use(&self) -> bool {
        self.working > 0 || self.kept_until.is_some_and(|until| until > Instant::now())
    }
}

struct Working {
    speech: LocalSpeech,
    model: &'static SpeechModel,
}

impl Drop for Working {
    fn drop(&mut self) {
        if let Some(live) = self.speech.0.live.lock().get_mut(&key(self.model)) {
            live.working = live.working.saturating_sub(1);
            live.used = Some(Instant::now());
        }
        self.speech.rest(self.model);
    }
}

fn key(model: &'static SpeechModel) -> Key {
    (model.kind, model.name)
}

/// The same place under this folder and under a workspace's `.runtime`.
fn folder(model: &SpeechModel) -> PathBuf {
    let engine: PathBuf = match model.kind {
        SpeechKind::Stt => ["stt", "whisper"].iter().collect(),
        SpeechKind::Tts => ["tts", "kokoro"].iter().collect(),
    };
    engine.join(model.name)
}

/// A file only gets its name once it is whole and checked, so its size is enough to know it by.
fn here(dir: &Path, file: &SpeechFile) -> bool {
    std::fs::metadata(dir.join(file.path)).is_ok_and(|found| found.is_file() && found.len() == file.bytes)
}

fn is_published(path: &Path, file: &SpeechFile) -> bool {
    let hashed = std::fs::File::open(path).and_then(|mut from| {
        let mut hash = Sha256::new();
        let mut buffer = vec![0u8; 1024 * 1024];
        loop {
            match std::io::Read::read(&mut from, &mut buffer)? {
                0 => return Ok(hash.finalize()),
                read => hash.update(&buffer[..read]),
            }
        }
    });
    hashed.is_ok_and(|hash| hex(&hash) == file.sha256)
}

/// The bytes this person may still write on the disk of `dir`, or `None` when it can't be told.
#[cfg(unix)]
#[allow(clippy::unnecessary_cast, clippy::useless_conversion, reason = "the fields' types differ between systems")]
fn free_space(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut found = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    // SAFETY: `path` ends in a NUL and `found` is as large as what is written to it, which is read
    // only when the call says it succeeded.
    let found = unsafe {
        if libc::statvfs(path.as_ptr(), found.as_mut_ptr()) != 0 {
            return None;
        }
        found.assume_init()
    };
    Some((found.f_bavail as u64).saturating_mul(found.f_frsize as u64))
}

#[cfg(windows)]
fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    // SAFETY: `path` ends in a NUL, `free` outlives the call, and the other two may be null.
    let found = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (found != 0).then_some(free)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::tests::{WEIGHTS, serve};
    use std::sync::atomic::Ordering;

    const FILE: SpeechFile = SpeechFile { path: "ggml-tiny.bin", bytes: WEIGHTS.bytes, sha256: WEIGHTS.sha256 };

    /// A computer with a catalogue of two models at `source`, both seven bytes of nothing.
    fn computer(source: &str, reuse: Option<PathBuf>, free: fn(&Path) -> Option<u64>) -> (LocalSpeech, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let source: &'static str = Box::leak(format!("{source}/").into_boxed_str());
        let model = |kind, name, voices| SpeechModel { kind, name, source, files: &[FILE], voices };
        const VOICES: &[SpeechFile] = &[
            SpeechFile { path: "voices/af_heart.pt", ..FILE },
            SpeechFile { path: "voices/af_bella.pt", ..FILE },
        ];
        let catalogue =
            Box::leak(Box::new([model(SpeechKind::Stt, "ggml-tiny", &[]), model(SpeechKind::Tts, "Kokoro-82M", VOICES)]));
        (LocalSpeech::with_disk(dir.path().join("speech"), reuse, catalogue, free), dir)
    }

    fn plenty(_: &Path) -> Option<u64> {
        Some(u64::MAX)
    }

    fn state(speech: &LocalSpeech) -> SpeechState {
        speech.status(SpeechKind::Stt, "ggml-tiny", None).unwrap().state
    }

    #[tokio::test]
    async fn a_download_is_shared_and_then_ready() {
        let (url, hits) = serve(200, b"weights", false).await;
        let (speech, _dir) = computer(&url, None, plenty);
        assert_eq!(state(&speech), SpeechState::Missing);
        let mut changes = speech.changes();
        let get = || speech.download(SpeechKind::Stt, "ggml-tiny", None);
        let (a, b) = tokio::join!(get(), get());
        assert_eq!((a.unwrap().state, b.unwrap().state), (SpeechState::Ready, SpeechState::Ready));
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert_eq!(changes.recv().await.unwrap().state, SpeechState::Downloading);

        // Another voice is another download, of that voice alone.
        speech.download(SpeechKind::Tts, "Kokoro-82M", Some("af")).await.unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 3);
        let bella = speech.status(SpeechKind::Tts, "Kokoro-82M", Some("af_bella")).unwrap();
        assert_eq!((bella.state, bella.bytes, bella.done), (SpeechState::Missing, 14, 7));
        speech.download(SpeechKind::Tts, "Kokoro-82M", Some("af_bella")).await.unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 4);
        assert_eq!(speech.list()[1].bytes, 21, "the list counts what is on the disk");
    }

    #[tokio::test]
    async fn a_download_can_be_cancelled_and_can_fail() {
        let (url, _) = serve(200, b"weights", true).await;
        let (speech, dir) = computer(&url, None, plenty);
        let getting = tokio::spawn({
            let speech = speech.clone();
            async move { speech.download(SpeechKind::Stt, "ggml-tiny", None).await }
        });
        while state(&speech) != SpeechState::Downloading {
            tokio::task::yield_now().await;
        }
        assert_eq!(speech.delete(SpeechKind::Stt, "ggml-tiny").await, Err(SpeechError::InUse));
        speech.cancel(SpeechKind::Stt, "ggml-tiny").unwrap();
        assert_eq!(getting.await.unwrap(), Err(SpeechError::Cancelled));
        assert_eq!(state(&speech), SpeechState::Missing);
        let folder = dir.path().join("speech/stt/whisper/ggml-tiny");
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);

        let (speech, _dir) = computer("http://127.0.0.1:1", None, plenty);
        assert_eq!(speech.download(SpeechKind::Stt, "ggml-tiny", None).await, Err(SpeechError::Offline));
        let status = speech.status(SpeechKind::Stt, "ggml-tiny", None).unwrap();
        assert_eq!((status.state, status.error), (SpeechState::Failed, Some(SpeechError::Offline)));
    }

    #[tokio::test]
    async fn a_full_disk_is_told_before_anything_is_fetched() {
        let (url, hits) = serve(200, b"weights", false).await;
        let (speech, _dir) = computer(&url, None, |_| Some(3));
        let refused = speech.download(SpeechKind::Stt, "ggml-tiny", None).await;
        assert_eq!(refused, Err(SpeechError::NoSpace { needed: 7, free: 3 }));
        assert_eq!(hits.load(Ordering::SeqCst), 0);
        assert!(free_space(&std::env::temp_dir()).unwrap() > 0);
    }

    #[tokio::test]
    async fn a_model_of_a_workspace_here_is_taken_not_downloaded() {
        let workspace = tempfile::tempdir().unwrap();
        let theirs = workspace.path().join("stt/whisper/ggml-tiny");
        std::fs::create_dir_all(&theirs).unwrap();
        std::fs::write(theirs.join("ggml-tiny.bin"), b"weights").unwrap();
        let (url, hits) = serve(200, b"weights", false).await;
        // Taking it needs no room.
        let (speech, _dir) = computer(&url, Some(workspace.path().into()), |_| Some(0));
        speech.download(SpeechKind::Stt, "ggml-tiny", None).await.unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 0);
        speech.delete(SpeechKind::Stt, "ggml-tiny").await.unwrap();
        assert_eq!(std::fs::read(theirs.join("ggml-tiny.bin")).unwrap(), b"weights", "theirs stays");

        // The right size with other contents is somebody else's file.
        std::fs::write(theirs.join("ggml-tiny.bin"), b"WEIGHTS").unwrap();
        let (speech, _dir) = computer(&url, Some(workspace.path().into()), plenty);
        speech.download(SpeechKind::Stt, "ggml-tiny", None).await.unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_model_in_use_is_not_deleted_and_a_missing_one_is_not_fetched() {
        let (url, hits) = serve(200, b"weights", false).await;
        let (speech, _dir) = computer(&url, None, plenty);
        assert_eq!(speech.transcribe("ggml-tiny", b"x", "a.wav", None).await, Err(SpeechError::NotReady));
        assert_eq!(speech.say("Kokoro-82M", "hi", "af", 1.0).await, Err(SpeechError::NotReady));
        assert_eq!(speech.keep(SpeechKind::Stt, "ggml-tiny", true).await, Err(SpeechError::NotReady));
        assert_eq!(hits.load(Ordering::SeqCst), 0);

        speech.download(SpeechKind::Stt, "ggml-tiny", None).await.unwrap();
        assert!(speech.keep(SpeechKind::Stt, "ggml-tiny", true).await.is_err(), "seven bytes don't load");
        assert!(speech.list()[0].in_use);
        assert_eq!(speech.delete(SpeechKind::Stt, "ggml-tiny").await, Err(SpeechError::InUse));
        speech.keep(SpeechKind::Stt, "ggml-tiny", false).await.unwrap();
        speech.delete(SpeechKind::Stt, "ggml-tiny").await.unwrap();
        assert_eq!(state(&speech), SpeechState::Missing);
    }

    #[test]
    fn a_name_is_looked_up_and_never_followed() {
        let (speech, _dir) = computer("http://127.0.0.1:1", None, plenty);
        for name in ["ggml-tiny", "tiny", "ggml-tiny.bin", " tiny "] {
            assert_eq!(speech.find(SpeechKind::Stt, name).unwrap().name, "ggml-tiny", "{name}");
        }
        for name in ["", "kokoro-en-v0_19", "Kokoro-82M", "hexgrad/Kokoro-82M"] {
            assert_eq!(speech.find(SpeechKind::Tts, name).unwrap().name, "Kokoro-82M", "{name}");
        }
        for name in ["owner/tiny", "../ggml-tiny", "https://example.com/ggml-tiny.bin", "..\\ggml-tiny", "ggml-huge", ""] {
            assert!(matches!(speech.find(SpeechKind::Stt, name), Err(SpeechError::UnsupportedModel)), "{name}");
        }
        for name in ["someone/Kokoro-82M", "../Kokoro-82M", "Kokoro-Tiny"] {
            assert!(matches!(speech.find(SpeechKind::Tts, name), Err(SpeechError::UnsupportedModel)), "{name}");
        }
    }
}
