// The files of the sample project behind `projectsMock.ts`.

/** The branch of the folder itself, then the one with work under way, in a worktree. */
export const BRANCHES = ['master', 'survive-dropped-clients']

const STREAM = `use tokio::sync::mpsc::{self, Sender};

/// Everyone reading one agent's turn.
pub struct StreamSink {
    subscribers: Mutex<Vec<Subscriber>>,
}

impl StreamSink {
    /// Sends to everyone still reading.
    pub async fn emit(&self, event: StreamEvent) {
        let subs = self.subscribers.lock();
        for tx in subs.iter() {
            let _ = tx.send(event.clone()).await;
        }
    }

    pub fn len(&self) -> usize {
        self.subscribers.lock().len()
    }
}
`

/** What is committed on every branch. */
export const COMMITTED: Record<string, string> = {
    'AGENTS.md': `# AGENTS.md

Guidance for agents working here.

- Run \`cargo clippy\` before you say a change is done.
- Never run \`cargo fmt\` on the workspace.
- Commit messages follow Conventional Commits.
`,
    'README.md': `# vizier

A Rust AI agent framework.

\`\`\`sh
just install
just run
\`\`\`
`,
    'Cargo.toml': `[workspace]
members = ["crates/*"]
resolver = "2"

[workspace.package]
version = "0.14.0"
edition = "2024"
`,
    '.vizier/settings.json': `{
  "permissions": {
    "preset": "balanced",
    "allow": ["shell:just *"]
  },
  "commands": {
    "test": ["cargo test"]
  }
}
`,
    'crates/vizier-core/src/lib.rs': `pub mod agents;
pub mod webhooks;
`,
    'crates/vizier-core/src/agents/stream.rs': STREAM,
    'crates/vizier-core/src/agents/mod.rs': `pub mod stream;
`,
    'crates/vizier-core/src/webhooks.rs': `use std::time::Duration;

/// How long to wait before attempt \`n\`.
pub fn backoff(n: u32) -> Duration {
    Duration::from_secs(1 << n.min(6))
}
`,
    'crates/vizier-http/src/ws.rs': `/// Hands a topic's events to one socket.
pub async fn serve(socket: WebSocket, sink: Arc<StreamSink>) {
    let mut events = sink.subscribe();
    while let Some(event) = events.recv().await {
        if socket.send(event.into()).await.is_err() {
            break;
        }
    }
}
`,
    'webui/app/root.tsx': `export default function Root() {
    return <Outlet />
}
`,
}

/** What has changed on the branch with work under way. */
export const WORKING: Record<string, string> = {
    '.vizier/settings.json': `{
  "permissions": {
    "preset": "balanced",
    "allow": ["shell:just *", "shell:cargo *"]
  },
  "commands": {
    "test": ["cargo test"]
  }
}
`,
    'crates/vizier-core/src/agents/stream.rs': STREAM.replace(
        `    pub async fn emit(&self, event: StreamEvent) {
        let subs = self.subscribers.lock();
        for tx in subs.iter() {
            let _ = tx.send(event.clone()).await;
        }
    }`,
        `    ///
    /// One that is full is dropped: waiting for it would hold up the turn for the others.
    pub fn emit(&self, event: StreamEvent) {
        let mut subs = self.subscribers.lock();
        subs.retain(|tx| match tx.try_send(event.clone()) {
            Ok(()) => true,
            Err(e) => {
                tracing::info!(subscriber = tx.id, "dropped a stalled client: {e}");
                false
            }
        });
    }`
    ),
    'crates/vizier-core/src/agents/stream_tests.rs': `use super::stream::*;

#[tokio::test]
async fn evicts_stalled_subscriber() {
    let sink = StreamSink::new(1);
    let _stalled = sink.subscribe();
    sink.emit(StreamEvent::step(1));
    sink.emit(StreamEvent::step(2));
    assert_eq!(sink.len(), 0);
}
`,
    'crates/vizier-core/src/agents/mod.rs': `pub mod stream;
#[cfg(test)]
mod stream_tests;
`,
    'specs/survive-dropped-clients/spec.md': `# A dropped client never stalls an agent's turn

Status: Agreed

When a browser disconnects mid-turn, its full channel blocks the tool loop for everyone else.

## What must be true

- **R1**: A turn finishes even when a client stops reading.
  - Check: \`cargo test -p vizier-core evicts_stalled_subscriber\`
  - Files: \`crates/vizier-core/src/agents/stream.rs\`, \`crates/vizier-core/src/agents/stream_tests.rs\`
- **R2**: Other clients receive every event, in order.
  - Check: Two browsers on one conversation show the same steps.
  - Files: \`crates/vizier-core/src/agents/stream.rs\`
- **R3**: A client that reconnects misses nothing.
  - Check: Drop a client mid-turn, reconnect it, and see every step.
  - Files: \`crates/vizier-http/src/ws.rs\`
- **R4**: Each dropped client is recorded once in the log.
  - Check: \`cargo test -p vizier-core logs_dropped_once\`
  - Files: \`crates/vizier-core/src/agents/stream.rs\`

## Not part of this

- Changing the size of the event buffer
- Discord and Telegram readers

## Decided

Drop the slow client instead of waiting for it. *You, in this chat, 11:43*
`,
    'specs/survive-dropped-clients/plan.md': `# Plan

1. Replace the blocking \`send\` with \`try_send\`, and evict whoever is full.
2. Give every event a sequence number.
3. On reconnect, replay what the client has not seen.

| Step | Files | Requirement |
|---|---|---|
| 1 | \`stream.rs\` | R1, R4 |
| 2 | \`stream.rs\` | R2 |
| 3 | \`ws.rs\` | R3 |
`,
    'specs/survive-dropped-clients/tasks.md': `# Tasks

- [x] T001 [R1] Replace blocking send with try_send and evict lagged subscribers
- [x] T002 [R2] Fan every event out to the remaining subscribers, in order
- [ ] T003 [R3] Replay missed events when a client reconnects
- [ ] T004 [R4] Log each dropped client exactly once
`,
}

/** What a page at a local address shows here. */
export const PAGE = {
    title: 'Linus · Survive dropped clients',
    text: `# Conversation

**Linus** is running \`cargo test\`.

> Lost connection. Reconnecting in 3 s.

- Step 1: read \`stream.rs\`
- Step 2: replaced \`send\` with \`try_send\`

[Try again](#) or [open the log](#).
`,
}
