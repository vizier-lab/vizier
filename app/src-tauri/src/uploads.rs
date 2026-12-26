//! Files the window sends in parts: a webview hands over one buffer per call, so a whole file in
//! one call would sit in memory and report no progress. The parts go on as one multipart request
//! to the active account's [`Backend`].

use std::{
    collections::HashMap,
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use axum::body::Bytes;
use serde::Deserialize;
use tokio::{sync::watch, task::JoinHandle};

use crate::{
    backend::{Backend, ByteStream},
    ipc::{ApiReply, IpcError},
};

/// An upload that gets no part for this long is dropped: its page is gone.
const IDLE: Duration = Duration::from_secs(60);
/// How long a cancelled request may take to end by itself, so the engine cleans up after it.
const GRACE: Duration = Duration::from_secs(5);

/// What the page says about a file before sending it.
#[derive(Debug, Clone, Deserialize)]
pub struct Begin {
    /// Relative to `/api/v1`, as for a request.
    pub path: String,
    /// The form's text fields, sent before the file.
    #[serde(default)]
    pub fields: Vec<(String, String)>,
    /// The form field the file goes in.
    pub field: String,
    pub filename: String,
    #[serde(default)]
    pub mime: String,
    pub size: u64,
}

enum Part {
    Bytes(Bytes),
    End,
}

struct Upload {
    parts: flume::Sender<Part>,
    stop: watch::Sender<bool>,
    answer: Mutex<Option<JoinHandle<Result<ApiReply, IpcError>>>>,
    /// Nobody sent a part in time, so nobody will ask for the answer either.
    abandoned: Arc<AtomicBool>,
    size: u64,
    sent: AtomicU64,
}

/// The uploads a window has open, by id.
pub struct Uploads {
    next: AtomicU64,
    open: Mutex<HashMap<u64, Arc<Upload>>>,
    idle: Duration,
}

impl Default for Uploads {
    fn default() -> Self {
        Self::with_idle(IDLE)
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn gone() -> IpcError {
    IpcError { code: "upload_gone".into(), message: "the upload is no longer open".into() }
}

impl Uploads {
    pub fn with_idle(idle: Duration) -> Self {
        Self { next: AtomicU64::new(0), open: Mutex::default(), idle }
    }

    /// Starts the request on `backend`, which it stays on even if the person switches accounts.
    pub fn begin(&self, backend: Arc<dyn Backend>, begin: Begin) -> Result<u64, IpcError> {
        if !begin.path.starts_with('/') {
            return Err(IpcError::other("the path must start with '/'"));
        }
        let boundary = format!("vizier-{}", uuid::Uuid::new_v4().simple());
        let head = head(&begin, &boundary);
        let tail = format!("\r\n--{boundary}--\r\n");
        let length = (head.len() + tail.len()) as u64 + begin.size;

        // No room in it: a part is handed over when the engine takes it, so progress is real.
        let (parts, taken) = flume::bounded(0);
        let (stop, stopped) = watch::channel(false);
        let abandoned = Arc::new(AtomicBool::new(false));
        let body = body(head, tail, taken, stopped.clone(), self.idle, abandoned.clone());
        let answer = tokio::spawn(async move {
            let content_type = format!("multipart/form-data; boundary={boundary}");
            tokio::select! {
                reply = backend.upload(&begin.path, &content_type, length, body) => reply,
                () = cancelled(stopped) => Err(gone()),
            }
        });

        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let upload = Upload { parts, stop, answer: Mutex::new(Some(answer)), abandoned, size: begin.size, sent: AtomicU64::new(0) };
        let mut open = lock(&self.open);
        open.retain(|_, upload| !upload.abandoned.load(Ordering::Relaxed));
        open.insert(id, Arc::new(upload));
        Ok(id)
    }

    fn get(&self, id: u64) -> Result<Arc<Upload>, IpcError> {
        lock(&self.open).get(&id).cloned().ok_or_else(gone)
    }

    /// Hands over the next part, returning once the request took it. Fails when the request is
    /// over already; `finish` then says how it was answered.
    pub async fn part(&self, id: u64, bytes: Vec<u8>) -> Result<(), IpcError> {
        let upload = self.get(id)?;
        if bytes.is_empty() {
            return Ok(());
        }
        let len = bytes.len() as u64;
        upload.parts.send_async(Part::Bytes(bytes.into())).await.map_err(|_| gone())?;
        upload.sent.fetch_add(len, Ordering::Relaxed);
        Ok(())
    }

    /// Ends the file and waits for the answer.
    pub async fn finish(&self, id: u64) -> Result<ApiReply, IpcError> {
        let upload = self.get(id)?;
        let answer = lock(&upload.answer).take().ok_or_else(gone)?;
        // A file cut short is never closed as if it were whole. When the request was answered
        // early nobody takes this, and the answer says why.
        if upload.sent.load(Ordering::Relaxed) == upload.size {
            let _ = upload.parts.send_async(Part::End).await;
        } else if !answer.is_finished() && !upload.parts.is_disconnected() {
            let _ = upload.stop.send(true);
        }
        let reply = answer.await.map_err(|e| IpcError::other(e.to_string()))?;
        lock(&self.open).remove(&id);
        reply
    }

    pub fn cancel(&self, id: u64) {
        if let Some(upload) = lock(&self.open).remove(&id) {
            let _ = upload.stop.send(true);
        }
    }

    /// Every upload, e.g. when the window is destroyed, the engine restarts or the account changes.
    pub fn close_all(&self) {
        for (_, upload) in lock(&self.open).drain() {
            let _ = upload.stop.send(true);
        }
    }

    pub fn len(&self) -> usize {
        lock(&self.open).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Resolves when an upload was stopped and its request had [`GRACE`] to notice.
async fn cancelled(mut stopped: watch::Receiver<bool>) {
    if stopped.wait_for(|stop| *stop).await.is_err() {
        // Its owner is gone without stopping it: the body ends the request.
        return std::future::pending().await;
    }
    tokio::time::sleep(GRACE).await;
}

/// The request's body: the form up to the file, the parts as they come, then the form's end. It
/// ends in an error unless the page finished the file, so nothing half-sent is stored.
fn body(
    head: String,
    tail: String,
    parts: flume::Receiver<Part>,
    stopped: watch::Receiver<bool>,
    idle: Duration,
    abandoned: Arc<AtomicBool>,
) -> ByteStream {
    let start = futures_util::stream::iter([Ok(Bytes::from(head))]);
    let rest = futures_util::stream::unfold(Some((parts, stopped, tail)), move |state| {
        let abandoned = abandoned.clone();
        async move {
            let (parts, mut stopped, tail) = state?;
            let next = tokio::select! {
                biased;
                _ = stopped.wait_for(|stop| *stop) => Err("the upload was cancelled"),
                part = tokio::time::timeout(idle, parts.recv_async()) => match part {
                    Ok(Ok(part)) => Ok(part),
                    Ok(Err(_)) => Err("the upload was cancelled"),
                    Err(_) => {
                        abandoned.store(true, Ordering::Relaxed);
                        Err("the upload stopped arriving")
                    }
                },
            };
            match next {
                Ok(Part::Bytes(bytes)) => Some((Ok(bytes), Some((parts, stopped, tail)))),
                Ok(Part::End) => Some((Ok(Bytes::from(tail)), None)),
                Err(why) => Some((Err(io::Error::other(why)), None)),
            }
        }
    });
    Box::pin(futures_util::StreamExt::chain(start, rest))
}

/// A name inside a form's quotes, escaped as browsers do.
fn quoted(name: &str) -> String {
    name.replace('"', "%22").replace('\r', "%0D").replace('\n', "%0A")
}

fn head(begin: &Begin, boundary: &str) -> String {
    let mut head = String::new();
    for (name, value) in &begin.fields {
        head += &format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{value}\r\n", quoted(name));
    }
    let mime = if begin.mime.is_empty() || begin.mime.contains(['\r', '\n']) { "application/octet-stream" } else { &begin.mime };
    head += &format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {mime}\r\n\r\n",
        quoted(&begin.field),
        quoted(&begin.filename),
    );
    head
}
