# Implementation Plan: Home as a Starting Page, and Simpler Agent Setup

**Branch**: `080-home-and-agent-setup` | **Date**: 2026-12-12 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/080-home-and-agent-setup/spec.md`

Design: [research.md](research.md), [data-model.md](data-model.md), [contracts/http-api.md](contracts/http-api.md), [contracts/webui-routes.md](contracts/webui-routes.md), [quickstart.md](quickstart.md). Mockup: [mockups/home-and-agents.html](mockups/home-and-agents.html).

## Summary

Home becomes a starting page fed by two new reads (what is waiting, recent conversations), the first run happens on it, agents are created through Guided or Custom, and Custom and Config share one page. Most of it is WebUI and design work over existing endpoints. The server gains two `GET` routes, one optional query parameter on `/overview/activity`, one bounded storage query and a `Stale` inbox event when questions open or close. It stores nothing new.

## Technical Context

**Language/Version**: Rust (workspace toolchain); TypeScript, React 19, React Router v7

**Primary Dependencies**: existing only (axum, Zustand, Tailwind v4, `@vizier/design`)

**Storage**: SQLite and PostgreSQL through the one `SqlStorage`; a new read, no schema change

**Testing**: `cargo test`, `just web-check`; end-to-end through a `dummyplug` agent, to be scripted in quickstart.md

**Target Platform**: server and desktop editions; desktop and phone layouts

**Project Type**: web application with an embedded engine

**Performance Goals**: greeting and message box usable within 1 s; lists may follow (SC-004)

**Constraints**: access decided in core; only `webui/app/api/transport/` talks to the network; light and dark; keyboard alone

**Scale/Scope**: about 16 screens and states in the mockup, 43 requirements, 7 user stories

## Constitution Check

| Gate | Result |
|---|---|
| Lean by default | Pass: no new dependency, table, flag or inbox frame |
| Trait-based, no branching on kind | Pass: addons are drawn from declared fields; nothing branches on an addon id except Guided's fixed list, which the spec asks for |
| Self-contained default | Pass |
| Errors and logging | Pass: `ServiceError` and `tracing` |
| Design before UI code | Pass: [mockup](mockups/home-and-agents.html) reviewed |
| End-to-end through dummyplug | Pass: [quickstart.md](quickstart.md) scripts each story, Waiting items driven through `ask_question` |
| Authorization in core | Pass: both reads filter in `vizier_core::service` |

**After design**: still passes. One existing behaviour changes on purpose: the WebUI's default turn limit for new agents goes from 10 to 60 minutes, matching the server (FR-024). `/overview/activity` keeps its "All" row unless `all=false` is sent. That is a default, not a shim, so it needs no entry in #82.

**Spec edits found in planning**:
- The edge case about questions asked on Discord, Telegram or WhatsApp now says they are answered there and never listed (spec updated).
- Live voice is not part of the agent form today, so FR-029 does not cover it.

## Project Structure

```text
crates/vizier-core/src/
  service/overview.rs            waiting items
  service/conversations.rs       recent conversations, sharing the item building
  storage/session.rs             the bounded read, implemented in storage/sqlite/session.rs
  questions/                     publish Stale when a set or ask opens or closes
  service/overview.rs (activity) the `all` parameter
crates/vizier-http/src/api/v1/overview/mod.rs    /waiting and /recent
design/src/components/           bare activity dots, one-line rows, face panel, ability list, save bar
webui/app/
  routes/home.tsx, agent-new.tsx, agent-config.tsx
  screens/home/                  Home, first run, phone Home
  screens/agents/                Guided, the shared settings page, addon list and catalogue
  lib/agentForm.ts               60m, picture at creation, the shared draft
  stores/handoff.ts              the message sent from Home
  screens/providers/ConnectForm.tsx   test before saving, for the first run
docs/src/getting-started/first-agent.md
```

**Structure Decision**: existing crates and folders. No new crate, and no change to `app/`.

## Order of work

1. **First run and Guided**: the shared draft and create routine, the face panel, Guided, the first run on Home, the turn limit.
2. **Home**: the storage read, the two routes, live updates, the new page, sending from it, the phone.
3. **Config and Custom**: the shared page, self-management, the addon list and catalogue, asking before leaving, the docs.

## Complexity Tracking

No violations.
