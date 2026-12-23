# Implementation Plan: Apps on the person's machine

**Branch**: `090-client-side-apps` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

## Summary

Move apps out of `vizier-core` and `vizier-http` into the desktop app (`app/src-tauri`). The app keeps each account's apps as folders on disk, answers the window's `/apps` requests itself whatever backend is active, serves app frames from the `vizier-app` scheme, and lets the driver work on an app through client tools declared on that app's chat. The engine loses the `subapp` feature and gains only generic things. The driver can test an app in a hidden window over a copy of its data. The built-in page elements take the approved look. Decisions: [research.md](research.md).

## Technical Context

**Language/Version**: Rust (edition as the workspaces set), TypeScript/React 19

**Primary Dependencies**: Tauri 3 alpha with CEF, `vizier-core` and `vizier-http` (path), `rusqlite` and `schemars` (already in the tree; new direct dependencies of the app crate)

**Storage**: files per app plus one SQLite database per app for its data, under the app's data folder

**Testing**: `cargo test` in both workspaces, `just app-test`, `just web-check`, `node --test scripts/*.test.mjs`; end to end with a `dummyplug` agent ([quickstart.md](quickstart.md))

**Target Platform**: the desktop app (Windows, macOS, Linux)

**Project Type**: desktop app over an engine library

**Performance Goals**: none new; using a page stays a local call

**Constraints**: no app logic left in the engine; at least 128 client tools per request; client context stays at 8 notes of 512 bytes

**Scale/Scope**: about 9,900 lines of app code in core and HTTP today, of which functions, schedules and requirements are deleted and the rest moves or is rewritten

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean by default | Pass: net removal. Files on disk replace the app index tables; no new third-party dependency |
| II. Trait-based extensibility | Pass: each app tool is one implementation of one trait in the app crate; frames keep `FrameSource` |
| III. Self-contained | Pass: nothing external |
| IV. Portability | Pass: paths through Tauri's data folder; test runs use the browser engine the app already ships |
| V. Errors and logging | Pass: `crate::Result`/`IpcError`, `tracing` |
| Design before UI code | **Open until mockups are approved**: the changed app screens and side-by-side cards (see below) |
| End to end with dummyplug | Pass: scripted in quickstart.md |
| Zero clippy warnings, both workspaces | Required at each phase |

Re-checked after design: unchanged.

## Project Structure

```text
app/src-tauri/src/apps/        new: the whole app feature
  mod.rs  store.rs             account folders, records, versions, blobs, staging
  database.rs assets.rs        moved from core
  manifest.rs                  moved, without functions, schedules, requirements
  routes.rs                    the /apps routes the window calls
  frame.rs                     FrameSource and the frame's policy
  tools/                       the driver's tools: declarations and execution
  testrun/                     the hidden test window and its page bridge
app/src-tauri/src/{ipc,shell}.rs, browser/guard.rs
webui/app/{screens/apps,lib/apps,stores/apps.ts,kit}
crates/vizier-core, crates/vizier-http   removals and three generic changes
design/src/components          element variants
```

## Phases

Each ends in a working state with tests passing.

0. **Spike and mockups.** Prove a test window can load an app frame, talk to the kit through the injected bridge and be clicked. Mock up the changed screens (driver picker without readiness, app menu and views without schedules, functions and requirements, account removal wording, the test run's card, the mark on a page-sent message) and side-by-side cards.
1. **Local apps host.** Store, database, versions, routes and frames in the app crate; the window uses them for every account. The engine's apps still exist but the desktop no longer turns them on.
2. **The driver.** Client tools, category rules, client context, guide tool, page tools, conversations, page-sent messages, add to rail, files from the conversation. Raise the tool limit.
3. **Remove from the engine.** Code, feature flag, routes, API lock, CI entries, tests, docs, `docs/feature-map.md`, #82 entries.
4. **Test runs.**
5. **Element redesign.** Independent of 1 to 4.

## Risks

- **Test window bridge** is unproven; hence the spike. If it fails, User Story 5 is cut back to loading, pictures and errors, and the spec is amended before going on.
- **The API lock**: removing routes is only safe while no release has shipped the versioned API. This must merge before the next release, or be reworked to keep stubs.
- **A person who leaves the app's screen mid-turn** closes the conversation's socket, so later app tool calls fail. This matches the browser and is accepted.

## Complexity Tracking

None.
