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
    'specs/002-survive-dropped-clients/spec.md': `# A dropped client never stalls an agent's turn

Status: Agreed

When one browser disconnects, everyone else waiting on the same agent is stuck. They should not notice.

## US1 - Keep working when someone else drops (P1)

People share a conversation. One bad connection is nobody else's problem.

- **FR-001**: A turn MUST finish even when someone stops reading it.
  1. GIVEN two people in a conversation, WHEN one loses their connection, THEN the reply still finishes for the other
- **FR-002**: Everyone still connected MUST see every step, in order.
  1. GIVEN two browsers on one conversation, WHEN the agent works, THEN both show the same steps

## US2 - Come back without missing anything (P2)

- **FR-003**: Someone who reconnects MUST catch up by themselves.
  1. GIVEN someone was away for a moment, WHEN they reconnect, THEN the steps they missed appear
  2. GIVEN someone was away for an hour, WHEN they reconnect, THEN they are told what they missed
- **FR-004**: A lost connection MUST be recorded once.
  1. GIVEN someone drops, WHEN the owner looks at the log, THEN there is one line about it

## Edge cases

- Everyone drops at once.
- Someone drops and returns within a second.

## Out of scope

- Discord and Telegram readers
`,
    'specs/002-survive-dropped-clients/plan.md': `# Plan: Survive dropped clients

Let go of whoever is too slow instead of waiting, and number every event so they can catch up.

## Design

**Today** a turn hands each event to every client in order, and waits. One phone in a tunnel stops the answer for everyone.

**After this** a turn hands events to a stream that never waits. Clients read at their own pace, and ask for what they missed.

\`\`\`mermaid
flowchart LR
  Turn -- numbered --> Stream["Stream (AD1)"]
  Stream -- live --> Client
  Stream -- keeps --> Buffer["Last 500 events (AD2)"]
  Client -- I have up to 41 --> Buffer
\`\`\`

## Key decisions

### AD1 - Drop a slow client and let it catch up

- Serves: FR-001, FR-003
- Options:
  - **Drop it, then replay** (chosen)
    - Good: One slow client can’t hold up a turn.
    - Bad: Events need numbers, and we keep a buffer.
  - Wait for everyone
    - Good: Nothing is ever missed.
    - Bad: This is the stall we’re fixing.
  - Give it a larger buffer
    - Good: A small change.
    - Bad: Only delays the same stall.
- Why: FR-001 can’t hold while a turn waits for any client.
- Costs us: Up to 500 events in memory for each conversation.
- To undo: Hard. Every client will rely on the numbers.
- Wrong if: Replaying 500 events takes more than a second.

### AD2 - Keep missed events in memory, not in the database

- Serves: FR-003
- Options:
  - **In memory** (chosen)
    - Good: Fast, and adds no writes during a turn.
    - Bad: A restart loses them.
  - In the database
    - Good: Survives a restart.
    - Bad: A write for every event, thousands in each turn.
- Why: People come back after seconds, not after restarts. The finished conversation is saved either way.
- Costs us: After a restart, a client reloads the whole conversation.
- To undo: Easy. Only one file knows where events are kept.
- Wrong if: Memory grows by more than 50 MB with 100 conversations open.

## Smaller choices

- **AD3** Numbers start again with every conversation: a number shared by all would need a lock.
- **AD4** The socket’s own ping tells when a client is gone: no second timer to look after.

## What it must stand up to

| Concern | Answer | Rests on |
|---|---|---|
| Speed | A turn never waits for a client. | AD1 |
| Size | 500 events are kept for each conversation, then the oldest go. | AD2 |
| Failure | After a restart the client reloads, and is told so. | AD2 |
| Security | Replay checks who may see the conversation, as opening it does. | |

## What changes

| File | Change | Serves |
|---|---|---|
| \`crates/vizier-core/src/agents/stream.rs\` | \`try_send\`, and evict whoever is full. | FR-001, FR-002, FR-004 |
| \`crates/vizier-http/src/ws.rs\` | Replays what was missed. | FR-003 |

## Checks

| Proves | Check |
|---|---|
| FR-001.1 | \`cargo test -p vizier-core evicts_stalled_subscriber\` |
| FR-002.1 | Person: two browsers on one conversation show the same steps |
| FR-003.1 | \`cargo test -p vizier-http replays_missed\` |
| FR-003.2 | Person: come back after an hour and read the notice |
| FR-004.1 | \`cargo test -p vizier-core logs_dropped_once\` |
| AD1 | \`cargo test -p vizier-http replay_speed\` |
| AD2 | \`cargo test -p vizier-core replay_memory\` |

## Risks

- The replay buffer grows without end.
  - Answer: it keeps the last 500 events, and says when some are gone.

## Project rules

- [x] No \`cargo fmt\` on the workspace (AGENTS.md)
`,
    'specs/002-survive-dropped-clients/research.md': `# Research: Survive dropped clients

## D1 - Where does a turn wait today?

- Found: In \`emit\`, for each subscriber in turn. A full channel stops it for all of them.
- Source: \`crates/vizier-core/src/agents/stream.rs\`
`,
    'specs/002-survive-dropped-clients/contracts/events.md': `# Stream events

What every client of a conversation receives.

## Shape

| Field | Values |
|---|---|
| \`seq\` | Goes up by one with every event |

## Promises

1. No two events of a turn share a \`seq\`.
`,
    'specs/002-survive-dropped-clients/tasks.md': `# Tasks: Survive dropped clients

## US1 - Keep working when someone else drops

Done when FR-001 and FR-002 are proven.

- [x] T001 [FR-001] Evict lagged subscribers in \`stream.rs\`
- [x] T002 [FR-002] Send every event to the rest, in order

## US2 - Come back without missing anything

Done when FR-003 and FR-004 are proven.

- [ ] T003 [FR-003] Replay missed events in \`ws.rs\`
- [ ] T004 [P] [FR-004] Log each dropped client exactly once

## Finish

- [ ] T005 Run every check in the plan
`,
    'specs/001-dark-mode/spec.md': `# Dark mode

Status: Draft

People who work at night find the app too bright. They can switch to a dark theme, and it stays.

## US1 - Keep my theme (P1)

Someone picks a theme once and never thinks about it again.

Mockup: [Theme picker](mockups/us1-theme-picker.html)

- **FR-001**: The app MUST open in the theme the person last chose.
  1. GIVEN a person chose dark, WHEN they open the app again, THEN it opens dark
  2. GIVEN a person never chose a theme, WHEN they open the app, THEN it matches their computer

## US2 - Read comfortably (P2)

Mockup: [Reading page](https://example.com/reading-page)

- **FR-002**: Text MUST be comfortable to read in both themes.

## Success criteria

- **SC-001**: Switching feels instant: under a tenth of a second.

## Open questions

- **Q1** [FR-001]: Should the theme follow a person to their other devices?

## Out of scope

- Custom colors
`,
    'specs/001-dark-mode/mockups/us1-theme-picker.html': `<!doctype html>
<html lang="en">
<title>Theme picker</title>
<style>
  body { margin: 0; padding: 48px; background: Canvas; color: CanvasText; color-scheme: dark; font: 20px system-ui }
  .options { display: flex; gap: 20px }
  button { flex: 1; padding: 48px 20px; border: 2px solid gray; border-radius: 14px; background: none; color: inherit; font: inherit }
  button[aria-pressed="true"] { border-color: currentColor }
</style>
<h1>Appearance</h1>
<div class="options">
  <button>Light</button>
  <button aria-pressed="true">Dark</button>
  <button>System</button>
</div>
<script>
  document.querySelector('.options').onclick = (e) => {
    if (e.target.tagName !== 'BUTTON') return
    for (const b of document.querySelectorAll('button')) b.setAttribute('aria-pressed', b === e.target)
  }
</script>
</html>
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
