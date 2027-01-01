//! Commands in a project's folder, each kept with its output and how it ended. What an `@`
//! points at and what a requirement rests on is always one of these.

use std::{
    collections::HashMap,
    path::Path,
    process::Stdio,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use anyhow::Result;
use regex::Regex;
use tokio::{io::AsyncReadExt, process::Command, sync::watch, task::JoinHandle};

use super::{
    epoch_millis,
    git::Git,
    host::{Event, ProjectsHost},
    new_id,
    path::Place,
    specs::evidence,
    store::{By, Run, Store},
    sys::{Redactor, no_window},
};

/// Kept of each stream; the end says more than the beginning.
const MAX_STREAM_BYTES: usize = 64 * 1024;
const TELL_EVERY: Duration = Duration::from_millis(250);
/// What a command left running in the background may still be writing.
const LAST_WORDS: Duration = Duration::from_millis(300);

/// Both streams in the order they came.
#[derive(Default)]
struct Output {
    bytes: Vec<u8>,
    truncated: bool,
    /// All that was ever written, to tell whether there is more.
    seen: usize,
}

impl Output {
    fn push(&mut self, bytes: &[u8]) {
        self.seen += bytes.len();
        self.bytes.extend_from_slice(bytes);
        let most = 2 * MAX_STREAM_BYTES;
        if self.bytes.len() > most {
            let over = self.bytes.len() - most;
            // At a line's start, so no half of a secret is left that the redactor would not know.
            let from = self.bytes[over..].iter().position(|b| *b == b'\n').map_or(over, |at| over + at + 1);
            self.bytes.drain(..from);
            self.truncated = true;
        }
    }
}

// The pattern is a constant, so a wrong one fails the first test.
#[allow(clippy::unwrap_used)]
static COLOURS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b(?:\[[0-9;?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\))").unwrap());

fn readable(bytes: &[u8], redactor: &Redactor) -> String {
    let text = String::from_utf8_lossy(bytes);
    redactor.text(&COLOURS.replace_all(&text, "")).trim_end().to_string()
}

/// The values of the project's own `.env` files that are named like secrets.
fn redactor(place: &Place) -> Redactor {
    let mut values = vec![];
    for folder in [&place.root, &place.cwd] {
        let Ok(entries) = std::fs::read_dir(folder) else { continue };
        for entry in entries.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".env")) {
            let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
            for (name, value) in text.lines().filter_map(|l| l.split_once('=')) {
                let name = name.to_uppercase();
                if ["KEY", "SECRET", "TOKEN", "PASS", "CREDENTIAL", "DATABASE_URL", "DSN"].iter().any(|w| name.contains(w)) {
                    values.push(value.trim().trim_matches(['"', '\'']).to_string());
                }
            }
        }
    }
    Redactor::new(values)
}

/// The search path of the person's own terminal. An app started from the desktop has only the
/// system's, without their tools.
async fn terminal_path() -> Option<String> {
    static PATH: tokio::sync::OnceCell<Option<String>> = tokio::sync::OnceCell::const_new();
    PATH.get_or_init(|| async {
        if cfg!(windows) {
            return None;
        }
        let shell = std::env::var("SHELL").ok()?;
        let mut command = Command::new(shell);
        // Marked, because a start-up file may print things of its own.
        command.args(["-ilc", "printf '<vizier>%s</vizier>' \"$PATH\""]).stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
        let output = tokio::time::timeout(Duration::from_secs(5), command.output()).await.ok()?.ok()?;
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let path = text.split_once("<vizier>")?.1.split_once("</vizier>")?.0;
        (!path.is_empty()).then(|| path.to_string())
    })
    .await
    .clone()
}

async fn command(line: &str, cwd: &Path) -> Command {
    let mut command = if cfg!(windows) { Command::new("cmd") } else { Command::new("/bin/sh") };
    command.args([if cfg!(windows) { "/C" } else { "-c" }, line]).current_dir(cwd);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    // What the app itself was started with is not the project's to read.
    for (name, _) in std::env::vars_os().filter(|(name, _)| name.to_string_lossy().starts_with("VIZIER_")) {
        command.env_remove(name);
    }
    if let Some(path) = terminal_path().await {
        command.env("PATH", path);
    }
    // Nobody can answer a prompt or leave a pager.
    command.env("PAGER", "cat").env("GIT_PAGER", "cat").env("GIT_TERMINAL_PROMPT", "0").env("NO_COLOR", "1").env("TERM", "dumb");
    #[cfg(unix)]
    command.process_group(0);
    no_window(command.as_std_mut());
    command
}

/// Ends the command and whatever it started.
async fn end(child: &mut tokio::process::Child) {
    if let Some(id) = child.id() {
        let mut all = if cfg!(windows) { Command::new("taskkill") } else { Command::new("/bin/kill") };
        if cfg!(windows) {
            all.args(["/T", "/F", "/PID", &id.to_string()]);
        } else {
            all.args(["-KILL", "--", &format!("-{id}")]);
        }
        no_window(all.as_std_mut());
        let _ = all.stdout(Stdio::null()).stderr(Stdio::null()).status().await;
    }
    let _ = child.kill().await;
}

fn follow(mut stream: impl tokio::io::AsyncRead + Unpin + Send + 'static, output: Arc<Mutex<Output>>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut buffer = [0u8; 8192];
        while let Ok(read @ 1..) = stream.read(&mut buffer).await {
            output.lock().unwrap_or_else(|e| e.into_inner()).push(&buffer[..read]);
        }
    })
}

/// What runs now, by the run's id.
#[derive(Default)]
pub struct Running(Mutex<HashMap<String, (Run, watch::Sender<bool>)>>);

impl Running {
    fn held(&self) -> std::sync::MutexGuard<'_, HashMap<String, (Run, watch::Sender<bool>)>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn stop(&self, id: &str) {
        if let Some((_, stop)) = self.held().get(id) {
            let _ = stop.send(true);
        }
    }

    /// Stored runs, with what the ones still going have printed so far.
    pub fn fill(&self, runs: &mut [Run]) {
        let held = self.held();
        for run in runs {
            if let Some((now, _)) = held.get(&run.id) {
                *run = now.clone();
            }
        }
    }
}

pub struct Order {
    pub project_id: String,
    pub topic: String,
    pub by: By,
    pub command: String,
    /// None: until it ends or is stopped.
    pub limit: Option<Duration>,
}

/// Starts a command. The run as it began, and the run as it ended. Blocks while the files its
/// result will speak for are read.
pub fn start(host: &Arc<ProjectsHost>, store: &Arc<Store>, place: &Place, order: Order) -> Result<(Run, JoinHandle<Run>)> {
    let Order { project_id, topic, by, command: line, limit } = order;
    let run = Run {
        id: new_id("r"),
        by,
        checks: evidence::checked_by(place, &line),
        head: Git::new(&place.cwd).run(&["rev-parse", "HEAD"]).ok().map(|h| h.trim().to_string()),
        command: line,
        state: "running".into(),
        exit_code: None,
        output: String::new(),
        truncated: false,
        duration_ms: None,
        topic,
        cwd: place.cwd.to_string_lossy().into(),
        started_at: epoch_millis(),
    };
    store.add_run(&project_id, &run)?;
    let (stop, stopped) = watch::channel(false);
    host.running.held().insert(run.id.clone(), (run.clone(), stop));
    host.tell(Event::run(&project_id, &run));
    let work = follow_run(host.clone(), store.clone(), place.clone(), project_id, run.clone(), stopped, limit);
    Ok((run, tokio::spawn(work)))
}

async fn follow_run(host: Arc<ProjectsHost>, store: Arc<Store>, place: Place, project_id: String, mut run: Run, mut stopped: watch::Receiver<bool>, limit: Option<Duration>) -> Run {
    let started = Instant::now();
    let redactor = redactor(&place);
    let output: Arc<Mutex<Output>> = Arc::default();
    match command(&run.command, &place.cwd).await.spawn() {
        Err(e) => {
            run.output = format!("The command could not be started: {e}");
            run.state = "done".into();
            run.exit_code = Some(127);
        }
        Ok(mut child) => {
            let streams: Vec<_> = child.stdout.take().map(|s| follow(s, output.clone())).into_iter().chain(child.stderr.take().map(|s| follow(s, output.clone()))).collect();
            let deadline = limit.map(|limit| tokio::time::Instant::now() + limit);
            let mut tick = tokio::time::interval(TELL_EVERY);
            let mut said = 0;
            let status = loop {
                tokio::select! {
                    status = child.wait() => break status.ok(),
                    _ = async { let _ = stopped.wait_for(|stop| *stop).await; } => {
                        end(&mut child).await;
                        break None;
                    }
                    _ = async { match deadline { Some(at) => tokio::time::sleep_until(at).await, None => std::future::pending().await } } => {
                        end(&mut child).await;
                        output.lock().unwrap_or_else(|e| e.into_inner()).push(format!("\nStopped after {} seconds.\n", limit.unwrap_or_default().as_secs()).as_bytes());
                        break None;
                    }
                    _ = tick.tick() => {
                        let now = {
                            let output = output.lock().unwrap_or_else(|e| e.into_inner());
                            (output.seen != said).then(|| (output.bytes.clone(), output.truncated, output.seen))
                        };
                        if let Some((bytes, truncated, seen)) = now {
                            said = seen;
                            run.output = readable(&bytes, &redactor);
                            run.truncated = truncated;
                            if let Some((held, _)) = host.running.held().get_mut(&run.id) {
                                *held = run.clone();
                            }
                            host.tell(Event::run(&project_id, &run));
                        }
                    }
                }
            };
            let _ = tokio::time::timeout(LAST_WORDS, async {
                for stream in streams {
                    let _ = stream.await;
                }
            })
            .await;
            run.state = if status.is_some() { "done" } else { "interrupted" }.into();
            // Ended by a signal: not a code, and not a success either.
            run.exit_code = status.map(|s| s.code().unwrap_or(-1));
            let output = output.lock().unwrap_or_else(|e| e.into_inner());
            run.output = readable(&output.bytes, &redactor);
            run.truncated = output.truncated;
        }
    }
    run.duration_ms = Some(started.elapsed().as_millis() as i64);
    let (kept, ended) = (store.clone(), run.clone());
    let saved = tokio::task::spawn_blocking(move || kept.finish_run(&ended)).await;
    if !matches!(saved, Ok(Ok(()))) {
        tracing::warn!("a project's run could not be saved");
    }
    host.running.held().remove(&run.id);
    host.tell(Event::run(&project_id, &run));
    // It may have changed any file.
    host.tell(Event::changed(&project_id, vec![]));
    run
}
