# Implementation Plan: Remote mode

**Branch**: `095-remote-mode` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

## Summary

The desktop app registers itself as the **host** of a conversation, with the client tools it marks as fit for remote use. The server keeps that registration in the bus's shared state. When the same person sends a message from another device, the turn resolves two sets of client tools, the sender's and the host's, and each call goes to the socket that offered it. The engine knows only "a host lending client tools", nothing about browsers or the desktop app.

## Technical Context

**Language/Version**: Rust (workspace edition), TypeScript + React (`design/`, `webui/`)

**Primary Dependencies**: no new crate. `gethostname` becomes a direct dependency of the app (already in its lockfile); `windows`, `ashpd` and `objc2-foundation` gain features

**Storage**: none in the database. One record per hosted conversation in the bus's `SharedState`

**Testing**: `cargo test`, `just web-check`, `just app-test`; end to end with dummyplug ([quickstart.md](quickstart.md))

**Target Platform**: server (Linux, macOS), desktop app (Windows, macOS, Linux), any browser as the other device

**Project Type**: existing multi-crate app

**Performance Goals**: no step begins later than 1 s after turning off; offline shown within 60 s (45 s by design)

**Constraints**: never lent to an API key, channel, task or another agent; no step repeated by itself; works across gateway nodes

**Scale/Scope**: a handful of hosted conversations per person; one small frame every 15 s for each

**Open risk**: whether browser steps keep working with the screen locked is unverified (research R12). It is measured first, on all three systems.

## Constitution Check

| Gate | Status |
|---|---|
| I. Lean | Pass. Reuses client tools, the node relay, shared state and the decline path. No new crate, table, route or setting |
| II. Trait-based extension | Pass. A tool opts in with a mark at its registration; nothing branches on a tool's name |
| III. Self-contained | Pass. Works on the in-process bus |
| IV. Portability | Pass. Keeping awake is one module with one function per system, as in `companion/platform/` |
| V. Errors and logging | Pass. `crate::Result`, `tracing`; tool contents are not logged |
| Design before UI | **Open**: the main states are in [remote-mode.html](remote-mode.html). Four are not drawn: replacing a host, web access needed, quitting, switching account. They are drawn and approved before UI work starts |
| API change carries its proto | Pass, planned: frames are OpenAPI components, so the API lock (1.4) and the proto are regenerated |
| Dummyplug end to end | Pass, planned: quickstart 2 to 6 |
| Agent seam | Pass. The gateway writes shared state and requests; it reads no running agent |
| Compatibility entry in #82 | None needed: no migration or shim |
| Submodule branches | `landing` and `dummyplug` are not changed. `just checkout 095-remote-mode` creates the matching branches |

Checked again after the design: no change, nothing to justify.

## Design

**Turning on**: panel → `client_host {on}` → `topic.rs` checks caller and declaration, claims the record, publishes the state → other devices draw the line.

**A message from the phone**: `topic.rs` stamps `borrower` → at turn start the engine reads the record, compares the user, checks `connected_until` and resolves both links → a lent call goes to the host's socket, on its own node → the window handles it and answers as today.

**Turning off**: the app refuses and cancels → the record goes → the gateway revokes what is left.

Details: [research.md](research.md), [data-model.md](data-model.md), [frames](contracts/client-host-frames.md), [app and WebUI](contracts/app-and-webui.md).

## Project Structure

### Documentation (this feature)

```text
specs/095-remote-mode/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── remote-mode.html          # mockup
├── contracts/client-host-frames.md
├── contracts/app-and-webui.md
└── tasks.md                  # /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── agents/client/host.rs         # new: the record, claim, beat, release, lookup, notes
├── agents/client/{mod,connection,relay}.rs   # a link per entry, lent calls, revoking
├── agents/agent/mod.rs           # resolve sender and host at turn start
├── schema/request.rs, transport/wire.rs      # borrower
├── transport/{mod,frames}.rs     # the client_host event and frame
└── live_voice/session.rs         # borrower on spoken turns
crates/vizier-http/
├── src/topic.rs                  # client_host in and out, borrower
├── src/lib.rs, api.lock.json     # API 1.4
└── tests/topic.rs
crates/vizier-grpc/               # regenerated proto and lock
app/src-tauri/
├── src/awake.rs, src/remote.rs   # new
├── src/browser/{manager,commands}.rs         # browser_cancel
├── src/shell.rs, src/settings.rs # commands, quit and switch questions, host_id
└── tests/remote_mode.rs          # new; tests/remote.rs is client mode's
design/src/components/
├── Composer/                     # the button
└── RemotePanel/, HostLine/       # new, with stories
webui/app/
├── lib/clientTools.ts, lib/clientTools/{browser,computer}.ts   # marks, signal
├── stores/{remote,turns,connection}.ts
├── api/frames.ts, api/transport/{common,tauri}.ts
└── screens/chat/{useRemoteToggle.ts,ChatView.tsx,client/BrowserTurnCard.tsx}
docs/
├── src/app/remote-mode.md (new), src/api-integration/client-tools.md
├── architecture/{tools,desktop}.md
└── feature-map.md
```

**Structure Decision**: server logic sits beside client tools, since a host is one more place their answers come from. The app's part is two small modules; hosting itself is in the window (research R9).

## Order of work

1. Measure the locked screen (R12) and draw the four missing states. Both can change the design, so nothing is built before them.
2. Engine: two links per turn, host record, borrower, revoking.
3. Gateway: frames, API lock, proto.
4. App and WebUI: marks, hosting, the button and panel (stories 1 and 2).
5. Host line and offline behaviour (story 3).
6. The card on other devices (story 4).
7. Documentation, and the quickstart on all three systems.

## Complexity Tracking

No violations.
