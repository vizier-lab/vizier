use std::{path::Path, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use interprocess::local_socket::{
    ListenerOptions, Name,
    tokio::{Stream, prelude::*},
};
use vizier_core::{
    config::VizierConfig,
    dependencies::VizierDependencies,
    schema::{CommandRequest, CommandResponse},
    server_role::ServerRoleSet,
};
use anyhow::{Context, Result};

/// How long one command over the socket may take, start to finish.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);

/// A cleanup run stops at five minutes; its answer may take a little longer to come back.
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(7 * 60);

/// The largest command or answer either side accepts.
const MAX_MESSAGE: usize = 1024 * 1024;

pub struct VizierCommandServer {
    deps: VizierDependencies,
    /// The roles this process runs, answered without a round trip: the server itself knows.
    roles: String,
    /// A cluster node's view of the cluster; `None` on a single node.
    cluster: Option<std::sync::Arc<vizier_fleet::ClusterWatch>>,
}

/// Where the command socket of the process serving `workspace` listens: a Unix socket at
/// `<workspace>/.runtime/.vizier.sock`, or on Windows a named pipe named after the workspace,
/// since a pipe cannot live in a folder.
#[cfg(unix)]
fn socket_name(workspace: &Path) -> Result<(Name<'static>, String)> {
    use interprocess::local_socket::{GenericFilePath, ToFsName};
    let path = workspace.join(".runtime").join(".vizier.sock");
    let shown = path.display().to_string();
    Ok((path.to_fs_name::<GenericFilePath>()?.into_owned(), shown))
}

#[cfg(windows)]
fn socket_name(workspace: &Path) -> Result<(Name<'static>, String)> {
    use interprocess::local_socket::{GenericNamespaced, ToNsName};
    // The server and `vizier shutdown` may name the workspace differently (relative, other
    // case); the canonical path is what they agree on.
    let canonical = std::fs::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf());
    let key = canonical.to_string_lossy().to_lowercase();
    let pipe = format!("vizier-{:016x}", fnv1a(key.as_bytes()));
    let shown = format!(r"\\.\pipe\{pipe}");
    Ok((pipe.to_ns_name::<GenericNamespaced>()?.into_owned(), shown))
}

/// A hash that stays the same across Rust releases, so a newer `vizier` still finds the pipe
/// of an older server.
#[cfg(windows)]
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Read one JSON message: the peer may hand it over in several pieces, and does not close its
/// side when it is done, so the message ends where the JSON does.
async fn read_message<T: serde::de::DeserializeOwned>(stream: &mut Stream) -> Result<Option<T>> {
    let mut buf = Vec::new();
    let mut chunk = vec![0; 64 * 1024];
    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            if buf.is_empty() {
                return Ok(None);
            }
            // Closed mid-message: report what the bytes say is wrong.
            return Ok(Some(serde_json::from_slice(&buf)?));
        }
        buf.extend_from_slice(&chunk[..n]);
        match serde_json::from_slice(&buf) {
            Ok(message) => return Ok(Some(message)),
            Err(e) if e.is_eof() && buf.len() < MAX_MESSAGE => continue,
            Err(e) => return Err(e.into()),
        }
    }
}

impl VizierCommandServer {
    pub fn new(
        deps: VizierDependencies,
        roles: String,
        cluster: Option<std::sync::Arc<vizier_fleet::ClusterWatch>>,
    ) -> Result<Self> {
        Ok(Self { deps, roles, cluster })
    }

    pub async fn run(&self) -> Result<()> {
        let (name, shown) = socket_name(Path::new(&self.deps.config.workspace))?;

        let listener = match ListenerOptions::new()
            .name(name)
            // A socket file left by a process that did not exit cleanly.
            .try_overwrite(true)
            .create_tokio()
        {
            Ok(listener) => listener,
            // Everything but `vizier shutdown` and `vizier agent ps` works without the
            // socket, so this is not a reason to stop the process (#51).
            Err(e) => {
                tracing::error!(
                    "can't open the command socket at {shown}: {e}. `vizier shutdown` and \
                     `vizier agent ps` won't reach this process"
                );
                std::future::pending::<()>().await;
                return Ok(());
            }
        };

        loop {
            let stream = match listener.accept().await {
                Ok(stream) => stream,
                Err(e) => {
                    tracing::warn!("command socket: accept failed: {e}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            };
            let mut stream = stream;
            let request = match tokio::time::timeout(COMMAND_TIMEOUT, read_message::<CommandRequest>(&mut stream)).await {
                Ok(request) => request,
                Err(_) => {
                    tracing::warn!("command socket: a command timed out");
                    continue;
                }
            };
            // A cleanup takes minutes and has its own reply on the bus, so it runs beside the
            // other commands rather than holding them up.
            if let Ok(Some(CommandRequest::Cleanup { dry_run })) = request {
                let deps = self.deps.clone();
                tokio::spawn(async move {
                    let answered = tokio::time::timeout(CLEANUP_TIMEOUT, async {
                        let response = vizier_core::cleanup::answer_command(&deps, dry_run).await;
                        respond(&mut stream, &response).await
                    })
                    .await;
                    match answered {
                        Ok(Ok(())) => {}
                        Ok(Err(e)) => tracing::warn!("command socket: {e:#}"),
                        Err(_) => tracing::warn!("command socket: a cleanup timed out"),
                    }
                });
                continue;
            }
            // Building a plugin is watched with many small requests, which hold nothing up.
            if let Ok(Some(CommandRequest::Plugin(command))) = request {
                let services = vizier_core::service::Services::new(self.deps.clone());
                tokio::spawn(async move {
                    let answered = tokio::time::timeout(COMMAND_TIMEOUT, async {
                        let answer = vizier_core::service::plugins::command(&services, command).await;
                        respond(&mut stream, &CommandResponse::Ok(serde_json::to_string(&answer)?)).await
                    })
                    .await;
                    match answered {
                        Ok(Ok(())) => {}
                        Ok(Err(e)) => tracing::warn!("command socket: {e:#}"),
                        Err(_) => tracing::warn!("command socket: a plugin command timed out"),
                    }
                });
                continue;
            }
            // Export and import take as long as the agent is big, and need nothing from the bus.
            if let Ok(Some(CommandRequest::AgentExport(_) | CommandRequest::AgentImport(_))) = &request {
                let services = vizier_core::service::Services::new(self.deps.clone());
                let Ok(Some(request)) = request else { continue };
                tokio::spawn(async move {
                    let response = match request {
                        CommandRequest::AgentExport(command) => {
                            vizier_core::service::agent_file::answer_export_command(&services, command).await
                        }
                        CommandRequest::AgentImport(command) => {
                            vizier_core::service::agent_file::answer_import_command(&services, command).await
                        }
                        _ => return,
                    };
                    if let Err(e) = respond(&mut stream, &response).await {
                        tracing::warn!("command socket: {e:#}");
                    }
                });
                continue;
            }
            // One connection at a time: responses come back on one shared channel, so two
            // commands in flight could be handed each other's answers.
            match tokio::time::timeout(COMMAND_TIMEOUT, self.serve(stream, request)).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => tracing::warn!("command socket: {e:#}"),
                Err(_) => tracing::warn!("command socket: a command timed out"),
            }
        }
    }

    /// Answer one command, and close.
    async fn serve(&self, mut stream: Stream, request: Result<Option<CommandRequest>>) -> Result<()> {
        let response = match request {
            Ok(None) => return Ok(()),
            // The process's own roles, which nothing in the engine has to be asked about.
            Ok(Some(CommandRequest::Roles)) => CommandResponse::Ok(self.roles.clone()),
            Ok(Some(CommandRequest::Cluster)) => match &self.cluster {
                Some(cluster) => CommandResponse::Ok(serde_json::to_string(&cluster.view().await)?),
                None => CommandResponse::Error("not a cluster node".into()),
            },
            Ok(Some(request)) => self.deps.transport.send_command(request).await?,
            Err(e) => CommandResponse::Error(format!("not a command: {e}")),
        };
        respond(&mut stream, &response).await
    }
}

async fn respond(stream: &mut Stream, response: &CommandResponse) -> Result<()> {
    stream.write_all(&serde_json::to_vec(response)?).await?;
    stream.flush().await?;
    Ok(())
}

/// No process is listening on the workspace's command socket.
#[derive(Debug)]
pub struct NotRunning(String);

impl std::fmt::Display for NotRunning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "no vizier daemon running at {}", self.0)
    }
}

impl std::error::Error for NotRunning {}

pub struct VizierCommandClient {
    config: VizierConfig,
}

impl VizierCommandClient {
    pub fn new(config: VizierConfig) -> Result<Self> {
        Ok(Self { config })
    }

    pub async fn send_command(&self, command: CommandRequest) -> Result<CommandResponse> {
        let (name, shown) = socket_name(Path::new(&self.config.workspace))?;
        let mut stream = Stream::connect(name).await.map_err(|_| NotRunning(shown))?;

        stream.write_all(&serde_json::to_vec(&command)?).await?;
        stream.flush().await?;

        read_message(&mut stream)
            .await?
            .context("the vizier daemon closed the connection without answering")
    }
}
