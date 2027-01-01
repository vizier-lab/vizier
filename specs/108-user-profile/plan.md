# Implementation Plan: User Profile

**Branch**: `108-user-profile` | **Date**: 2027-01-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/108-user-profile/spec.md`

## Summary

Each account gains a display name, a bio, notes for agents and an avatar (drawn face or photo). They are new optional fields of the stored `UserProfile`, so **no database migration** is needed. The server stores and checks; the client draws every face from the saved choices, or from the account id when nothing is saved. Other people read a small public part through new `/people` routes and hear about changes on the inbox stream. An agent is told about the one person it is answering in the per-request context block, which is never stored.

## Technical Context

**Language/Version**: Rust (edition 2024 workspace); TypeScript with React 19 in `webui/` and `design/`

**Primary Dependencies**: existing ones, plus `@dicebear/core` and `@dicebear/styles` 11.2.1 in `design/`, pinned exactly (R1). No new crate: `image` is already in `vizier-core`.

**Storage**: `user_profile.data` (JSON, SQLite and PostgreSQL alike) and the blob store for photos

**Testing**: `cargo test` (core, http, grpc), vitest and Storybook through `just web-check`; end to end with a `dummyplug` agent, whose `context` message echoes the context block ([quickstart.md](quickstart.md))

**Target Platform**: server, browser and desktop app; also phone widths

**Project Type**: engine library, HTTP/gRPC API, WebUI and component library

**Performance Goals**: card with agent row within 1 s at 1,000 agents (target under 300 ms on the server); changes on others' screens within 10 s; a list of 100 people resolved in one request

**Constraints**: faces draw offline; notes never reach another person, stored history or logs; the system prompt stays cacheable

**Scale/Scope**: up to 1,000 agents and about 1,000 people per instance; 2 new REST operations and 5 extended ones, 1 inbox frame, 3 new design components, 2 new or rebuilt screens

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean | Pass. Fields on an existing record, one context section, one inbox frame. Two npm packages are added because Lorelei's drawings cannot be reproduced in a few lines (R1). No fallback for servers without profiles: the app never connects to one. |
| II. Traits, no branching on kind | Pass. Storage additions go on `UserStorage` and `AgentStorage`, once, over the `Dialect` boundary. |
| III. Self-contained | Pass. Faces are drawn in the client from bundled data; no request leaves the instance. |
| IV. Portability | Pass. No platform code. |
| V. Errors and logging | Pass. `ServiceError`/`VizierError`; notes, bio and names are never logged. |
| Design before UI | Pass. [Mockup](../../design/mockups/user-profile.html) approved. |
| API carries its proto | Applies: proto, `field-numbers.lock`, handlers and `api.lock.json` in the same commit as the routes. |
| End to end with dummyplug | [quickstart.md](quickstart.md), with automated checks in `tests/dummyplug_e2e.rs`. |
| Agent seam, authorization in core | Pass. Rules live in `service/profile.rs` and `service/people.rs`. |
| Transport seam, dismissal, tokens | Pass. Calls go through `webui/app/api/`; the editor is a design `Dialog`; face colors are picture data, not `--vz-*` tokens. |

Re-checked after the design phase: no change.

## Decisions that shape the work

Reasons and alternatives are in [research.md](research.md).

1. **The client draws, the server stores** (R1, R2). One function in `design/` turns choices, or an account id, into a picture. Golden tests pin it, so an update cannot quietly change a face.
2. **No migration** (R3). New fields default to empty. An account with no "welcome due" mark is an existing one and never sees the step.
3. **Notes ride the context block** (R4), beside the client's own facts, built once per turn from the request's authenticated sender. That gives one person's notes at a time: a message that joins a running turn never rebuilds the block. They are never added to `OWNER.md`, which every visitor's turn carries.
4. **A photo is uploaded as any file, then adopted** (R5). Saving re-encodes it into a fresh file owned by the profile, which drops hidden details and makes it impossible to adopt someone else's file.
5. **Changes are announced by id only** (R6). Clients re-read a person only if they are showing them, so nobody is told names they have not met.
6. **The card's agents are worked out in SQL** (R7), without loading or decrypting agent settings, and a test holds the query to `can_view_agent`.
7. **Messages match people by account id, never by username** (R8).

## Project Structure

### Documentation (this feature)

```text
specs/108-user-profile/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── rest-api.md
│   ├── agent-context.md
│   └── ui.md
├── checklists/requirements.md
└── tasks.md             # made by /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── storage/user.rs                 # UserProfile fields, Look, ProfilePatch, trait methods
├── storage/agent.rs                # agents_in_common
├── storage/sqlite/{user,agent,session,share,upload,cleanup}.rs
├── service/profile.rs              # own profile: checks, photo, welcome, announce
├── service/people.rs               # NEW: public person, batch read, card
├── service/{setup,users,shares,files,inbox}.rs
├── transport/mod.rs                # InboxEvent::PersonChanged
└── agents/agent/
    ├── mod.rs                      # builds the section once per turn
    └── system_prompt/{person,user,context}.rs   # person.rs NEW

crates/vizier-http/src/api/v1/{auth,people,mod}.rs   # people.rs NEW
crates/vizier-http/{src/lib.rs,api.lock.json}        # API minor +1
crates/vizier-grpc/                                  # proto, lock, auth.rs, people.rs NEW
app/src-tauri/src/engine.rs                          # setup_owner marks the step as due

design/src/
├── lib/face.ts                     # NEW: parts, colors, default face, drawing
└── components/{PersonPortrait,AvatarEditor,ShuffleFace}/   # NEW, with stories
    {Avatar,AgentPortrait,UserMessage,UserMenu,ShareList}/  # extended

webui/app/
├── stores/people.ts                # NEW: batch, cache, refresh on change
├── api/endpoints/people.ts         # NEW
├── screens/shared/{PersonFace,LivePersonPortrait}.tsx   # NEW
├── screens/welcome/ThisIsYou.tsx, routes/welcome.tsx    # NEW
├── layouts/{RequireAuth,AppShell}.tsx
├── routes/{settings-profile,settings-users}.tsx
└── screens/{shell,chat,agents}/    # rail and phone menu, messages, sharing, owner names

docs/                               # feature-map, architecture/{agents,webui}, user docs
```

**Structure Decision**: the existing workspace layout. Engine rules go in `vizier-core`, routes in `vizier-http` and `vizier-grpc`, components in `design/` before `webui/` uses them. The desktop app changes in one place only.

## Order of work

1. Storage fields, checks and own-profile API (with photo and proto).
2. `design/`: drawing, avatar editor, then faces and names across the WebUI (story 1).
3. Agent context section and owner block (story 2). Independent of 2.
4. People card: query, route, component (story 3).
5. "This is you" (story 4), then the rail menu (story 5).
6. Docs, dummyplug run, lint.

## Risks

- **107 lands first** and may also raise the API minor and touch the context block's builder. Rebase, then take the next free minor; never reuse a number.
- **Recency on a very large history** (R7): a test with 1,000 agents and 100,000 messages decides. If it misses 300 ms, add a small "last talked" table instead.
- **Bundle size**: Lorelei adds about 125 KB before compression, served locally.

## Complexity Tracking

No violations.
