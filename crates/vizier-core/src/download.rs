//! Fetching one large file from the network: into a `.part` beside it, tried again when the
//! connection drops, and given its own name only when it is whole.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::sync::watch;

/// How many bytes a download moves between two progress reports.
const PROGRESS_STEP: u64 = 1024 * 1024;

/// What the publisher says the file is.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Expected {
    pub bytes: u64,
    pub sha256: &'static str,
}

pub(crate) struct Fetch<'a> {
    pub url: &'a str,
    pub dest: &'a Path,
    /// What the file is called in messages.
    pub label: &'a str,
    /// A missing file is `Ok(false)`, not a failure.
    pub optional: bool,
    pub attempts: u32,
    pub expected: Option<Expected>,
    /// Turns true when nobody wants the file any more.
    pub cancel: Option<watch::Receiver<bool>>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum FetchError {
    Cancelled,
    /// The server could not be reached, or the connection dropped.
    Network(String),
    Failed(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("download cancelled"),
            Self::Network(why) | Self::Failed(why) => f.write_str(why),
        }
    }
}

/// Why one attempt ended, and whether another could go better.
enum Attempt {
    Done(bool),
    Again(FetchError),
    Stop(FetchError),
}

/// Fetch the file, calling `progress` with the bytes so far and in all (0 when unknown).
pub(crate) async fn fetch(
    client: &reqwest::Client,
    what: &Fetch<'_>,
    progress: &mut (dyn FnMut(u64, u64) + Send),
) -> Result<bool, FetchError> {
    let part = what.dest.with_extension("part");
    let mut cancel = what.cancel.clone();
    let mut work = std::pin::pin!(attempts(client, what, &part, progress));
    let result = tokio::select! {
        result = &mut work => result,
        () = cancelled(&mut cancel) => Err(FetchError::Cancelled),
    };
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

async fn cancelled(cancel: &mut Option<watch::Receiver<bool>>) {
    if let Some(cancel) = cancel
        && cancel.wait_for(|stop| *stop).await.is_ok()
    {
        return;
    }
    std::future::pending().await
}

async fn attempts(
    client: &reqwest::Client,
    what: &Fetch<'_>,
    part: &Path,
    progress: &mut (dyn FnMut(u64, u64) + Send),
) -> Result<bool, FetchError> {
    let mut last = FetchError::Failed("download failed".into());
    for attempt in 1..=what.attempts {
        match once(client, what, part, progress).await {
            Attempt::Done(found) => return Ok(found),
            Attempt::Stop(e) => return Err(e),
            Attempt::Again(e) => {
                tracing::warn!("Download attempt {attempt}/{} failed: {e}", what.attempts);
                last = e;
            }
        }
        if attempt < what.attempts {
            tokio::time::sleep(Duration::from_secs(2 * u64::from(attempt))).await;
        }
    }
    Err(last)
}

async fn once(
    client: &reqwest::Client,
    what: &Fetch<'_>,
    part: &Path,
    progress: &mut (dyn FnMut(u64, u64) + Send),
) -> Attempt {
    use futures::StreamExt;

    let label = what.label;
    let response = match client.get(what.url).send().await {
        Ok(response) => response,
        Err(e) => return Attempt::Again(FetchError::Network(format!("download {label}: {e}"))),
    };
    if response.status() == reqwest::StatusCode::NOT_FOUND && what.optional {
        return Attempt::Done(false);
    }
    if !response.status().is_success() {
        return Attempt::Again(FetchError::Failed(format!("download {label}: HTTP {}", response.status())));
    }

    let total = response.content_length().unwrap_or_else(|| what.expected.map_or(0, |e| e.bytes));
    let mut file = match std::fs::File::create(part) {
        Ok(file) => file,
        Err(e) => return Attempt::Stop(FetchError::Failed(format!("create {label}: {e}"))),
    };
    let (mut completed, mut reported) = (0u64, 0u64);
    let mut hash = what.expected.map(|_| Sha256::new());
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(chunk) => chunk,
            Err(e) => return Attempt::Again(FetchError::Network(format!("download chunk: {e}"))),
        };
        if let Err(e) = file.write_all(&chunk) {
            return Attempt::Stop(FetchError::Failed(format!("write {label}: {e}")));
        }
        if let Some(hash) = &mut hash {
            hash.update(&chunk);
        }
        completed += chunk.len() as u64;
        if completed - reported >= PROGRESS_STEP || completed == total {
            reported = completed;
            progress(completed, total);
        }
    }
    drop(file);
    if total > 0 && completed != total {
        return Attempt::Again(FetchError::Network(format!("download ended early: {completed} of {total} bytes")));
    }
    if let (Some(expected), Some(hash)) = (what.expected, hash)
        && (completed != expected.bytes || hex(&hash.finalize()) != expected.sha256)
    {
        return Attempt::Again(FetchError::Failed(format!("{label} is not the file that was published")));
    }
    match std::fs::rename(part, what.dest) {
        Ok(()) => Attempt::Done(true),
        Err(e) => Attempt::Stop(FetchError::Failed(format!("finish {label}: {e}"))),
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Serves `body` at every path, counting the requests. A slow one trickles for a minute.
    pub(crate) async fn serve(status: u16, body: &'static [u8], slow: bool) -> (String, Arc<AtomicUsize>) {
        use axum::body::Body;
        let hits = Arc::new(AtomicUsize::new(0));
        let counted = hits.clone();
        let app = axum::Router::new().fallback(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            async move {
                let chunks = body.chunks(1.max(body.len() / 60)).map(Ok::<_, std::io::Error>);
                let stream = futures::StreamExt::then(futures::stream::iter(chunks), move |chunk| async move {
                    if slow {
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                    chunk
                });
                axum::http::Response::builder()
                    .status(status)
                    .header("content-length", body.len())
                    .body(Body::from_stream(stream))
                    .unwrap()
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        (url, hits)
    }

    /// SHA-256 of `weights`.
    pub(crate) const WEIGHTS: Expected =
        Expected { bytes: 7, sha256: "9a129038d9a00aed0cf6a7ea059ca50a813449061ab87848cf1a13eafdf33b2c" };

    fn get<'a>(url: &'a str, dest: &'a Path, attempts: u32) -> Fetch<'a> {
        Fetch { url, dest, label: "a.bin", optional: false, attempts, expected: None, cancel: None }
    }

    async fn run(what: Fetch<'_>) -> Result<bool, FetchError> {
        fetch(&reqwest::Client::new(), &what, &mut |_, _| {}).await
    }

    #[tokio::test]
    async fn a_file_that_is_not_the_published_one_is_never_kept() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.bin");
        let (url, _) = serve(200, b"weights", false).await;
        for wrong in [Expected { sha256: "00", ..WEIGHTS }, Expected { bytes: 8, ..WEIGHTS }] {
            let failed = run(Fetch { expected: Some(wrong), ..get(&url, &dest, 1) }).await;
            assert!(matches!(failed, Err(FetchError::Failed(_))), "{failed:?}");
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "nothing is left behind");
        }
        assert_eq!(run(Fetch { expected: Some(WEIGHTS), ..get(&url, &dest, 1) }).await, Ok(true));
        assert_eq!(std::fs::read(&dest).unwrap(), b"weights");
    }

    #[tokio::test]
    async fn cancelling_stops_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.bin");
        let (url, _) = serve(200, b"weights", true).await;
        let (stop, cancel) = watch::channel(false);
        let started = std::time::Instant::now();
        let fetching = run(Fetch { cancel: Some(cancel), ..get(&url, &dest, 100) });
        let (result, ()) = tokio::join!(fetching, async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            stop.send(true).unwrap();
        });
        assert_eq!(result, Err(FetchError::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn the_caller_says_how_often_to_try() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.bin");
        let (url, hits) = serve(503, b"busy", false).await;
        assert!(matches!(run(get(&url, &dest, 3)).await, Err(FetchError::Failed(_))));
        assert_eq!(hits.load(Ordering::SeqCst), 3);

        let nobody = run(get("http://127.0.0.1:1", &dest, 1)).await;
        assert!(matches!(nobody, Err(FetchError::Network(_))), "{nobody:?}");
    }

    #[tokio::test]
    async fn a_missing_file_is_an_answer_only_when_optional() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.bin");
        let (url, _) = serve(404, b"", false).await;
        assert_eq!(run(Fetch { optional: true, ..get(&url, &dest, 1) }).await, Ok(false));
        assert!(run(get(&url, &dest, 1)).await.is_err());
    }
}
