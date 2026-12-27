//! A plugin's program on this machine, spoken to over its standard input and output.

use std::{collections::BTreeMap, path::Path, process::Stdio, sync::Arc, time::Duration};

use futures::Stream;
use rmcp::{
    RoleClient,
    service::{RxJsonRpcMessage, TxJsonRpcMessage},
    transport::async_rw::JsonRpcMessageCodec,
};
use serde_json::{Map, Value};
use tokio::{
    io::BufReader,
    process::{Child, ChildStdout},
    sync::watch,
};
use tokio_util::codec::FramedWrite;

use super::{Inbound, LinkError, PluginLink, PluginTool, ToolAnswer, mcp::Client};
use crate::{
    plugins::{build::command, output::{Output, next_line}},
    process::tree,
};

/// One message may be this long. A longer one ends the connection.
const MAX_MESSAGE: usize = 32 << 20;
/// How long a program that was asked to stop may take.
const GOODBYE: Duration = Duration::from_secs(3);

pub struct LocalLink {
    client: Client,
    /// Why the program ended, once it did.
    ended: watch::Receiver<Option<String>>,
    /// Dropping it ends the program.
    stop: watch::Sender<bool>,
}

impl LocalLink {
    /// Start `words` in `dir` and wait until it speaks MCP. `env` is added to its environment.
    pub async fn start(
        words: &[String],
        dir: &Path,
        env: &BTreeMap<String, String>,
        output: Output,
        inbound: Arc<dyn Inbound>,
    ) -> Result<Self, String> {
        let mut child = command(words, dir)
            .envs(env)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("`{}` can't be started: {e}", words[0]))?;
        tree::bind_child_to_job(&child);
        let guard = tree::KillTreeOnDrop::arm(&child);
        let (Some(stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
            return Err("its output can't be read".into());
        };
        tokio::spawn(output.clone().follow(BufReader::new(stderr)));
        let (stop, stopping) = watch::channel(false);
        let (ending, mut ended) = watch::channel(None);
        tokio::spawn(watch_over(child, guard, stopping, ending));

        let writes = FramedWrite::new(stdin, JsonRpcMessageCodec::<TxJsonRpcMessage<RoleClient>>::default());
        let connecting = Client::connect((writes, Box::pin(messages(stdout, output))), inbound);
        let client = tokio::select! {
            client = connecting => client,
            why = over(&mut ended) => Err(why),
        };
        match client {
            Ok(client) => Ok(Self { client, ended, stop }),
            // Its own end says more than the connection that ended with it.
            Err(e) => match tokio::time::timeout(Duration::from_millis(200), over(&mut ended)).await {
                Ok(why) => Err(why),
                Err(_) => Err(e),
            },
        }
    }
}

/// Wait for the program to end by itself or to be told to, and leave nothing of it running.
async fn watch_over(
    mut child: Child,
    _guard: tree::KillTreeOnDrop,
    mut stopping: watch::Receiver<bool>,
    ending: watch::Sender<Option<String>>,
) {
    let why = tokio::select! {
        status = child.wait() => match status {
            Ok(status) => match status.code() {
                Some(code) => format!("it ended with code {code}"),
                None => "it was stopped from outside".into(),
            },
            Err(e) => e.to_string(),
        },
        // Also when the link is dropped.
        asked = stopping.changed() => {
            if asked.is_ok() {
                let _ = tokio::time::timeout(GOODBYE, child.wait()).await;
            }
            tree::kill(&mut child).await;
            "it was stopped".into()
        }
    };
    ending.send_replace(Some(why));
}

async fn over(ended: &mut watch::Receiver<Option<String>>) -> String {
    match ended.wait_for(Option::is_some).await {
        Ok(why) => why.clone().unwrap_or_default(),
        Err(_) => "it was stopped".into(),
    }
}

/// The messages a program writes. A line that isn't one is kept as output: many programs print a
/// word or two where they shouldn't.
fn messages(stdout: ChildStdout, output: Output) -> impl Stream<Item = RxJsonRpcMessage<RoleClient>> {
    futures::stream::unfold(BufReader::with_capacity(64 << 10, stdout), move |mut from| {
        let output = output.clone();
        async move {
            loop {
                let (line, cut) = next_line(&mut from, MAX_MESSAGE).await.ok()??;
                if cut {
                    output.line(&format!("a message longer than {} MB; the connection is closed", MAX_MESSAGE >> 20));
                    return None;
                }
                if line.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                match serde_json::from_slice(&line) {
                    Ok(message) => return Some((message, from)),
                    Err(_) => output.line(String::from_utf8_lossy(&line[..line.len().min(8 << 10)]).trim_end()),
                }
            }
        }
    })
}

#[async_trait::async_trait]
impl PluginLink for LocalLink {
    async fn tools(&self, timeout: Duration) -> Result<Vec<PluginTool>, LinkError> {
        self.client.tools(timeout).await
    }

    async fn call_tool(&self, name: &str, input: Map<String, Value>, meta: Value, timeout: Duration) -> Result<ToolAnswer, LinkError> {
        self.client.call_tool(name, input, meta, timeout).await
    }

    async fn ask(&self, method: &str, params: Value, meta: Value, timeout: Duration) -> Result<Value, LinkError> {
        self.client.ask(method, params, meta, timeout).await
    }

    async fn tools_changed(&self) {
        self.client.tools_changed().await;
    }

    async fn closed(&self) -> String {
        let mut ended = self.ended.clone();
        tokio::select! {
            why = over(&mut ended) => why,
            _ = async { while !self.client.is_closed() { tokio::time::sleep(Duration::from_secs(1)).await } } => {
                "it closed the connection".into()
            }
        }
    }

    async fn stop(&self) {
        self.client.end();
        self.stop.send_replace(true);
        over(&mut self.ended.clone()).await;
    }
}
