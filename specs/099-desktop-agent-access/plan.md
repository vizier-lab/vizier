# Implementation Plan: Agent Access on the Desktop, and Voice Calls That Do What Chat Does

**Branch**: `099-desktop-agent-access` | **Date**: 2026-12-26 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/099-desktop-agent-access/spec.md`

## Summary

Two changes that meet in one promise: in the app, an agent can use the browser and Companion, typed to or spoken to.

**Voice.** A spoken sentence gets its extras (tools, notes, model, effort, files, references) from the same function as a typed message, in the client and on the server. In the WebUI, `messageExtras` builds them for both. On the server, the checks a typed message passes move out of the socket's receive loop into one function, `admit`, and a sentence passes through it as the same `VizierRequest`. What belongs to one sentence travels with that sentence and is no longer kept on the call.

**Access.** The two addons are replaced by one record in `desktop.json`, on by default. The app's Rust side reads it before every browser or companion step, so the page cannot get around it. The WebUI's per-agent addon store becomes a store of that record. The engine keeps both addon kinds so that old apps and stored agents work, but agents can no longer add them and the new UI hides them.

## Technical Context

**Language/Version**: Rust (edition 2024), TypeScript 5 / React 19

**Primary Dependencies**: axum, tokio, Tauri; `@vizier/design`. No new dependency.

**Storage**: `desktop.json` gains one object. No database change.

**Testing**: `cargo test` in both workspaces, vitest, Storybook stories; end-to-end: dummyplug steps in [quickstart.md](quickstart.md), automated in `crates/vizier-http/tests/live_voice_frames.rs` and `app/src-tauri/tests/companion.rs`

**Target Platform**: the desktop app on Windows, macOS and Linux; the voice part also in browsers

**Project Type**: engine library, HTTP gateway, WebUI and desktop app

**Performance Goals**: a sentence without files leaves as fast as today; the access check is a read in memory

**Constraints**: older clients and servers keep working both ways; a key limited to live voice gains nothing; companion mode's consents do not change

**Scale/Scope**: one socket handler, the `live_voice` frames, one settings record, one page, one island state, about ten places that read the addon store

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean | Pass. No crate, trait or dependency. The addon store, its polling after each turn and the per-agent requests of the profile sweep go away. |
| II. Trait-based | Pass. Agents are kept from adding the old kinds by the existing `IntegrationKind::agents_may_install`; nothing in the engine branches on their ids. |
| III. Self-contained | Pass. Nothing external. |
| IV. Portability | Pass. No new system code; `platform/` is untouched. |
| V. Errors and logging | Pass. App commands use `CommandError`, as their neighbours do. |
| Design before UI code | Pass. The [mockup](../../design/mockups/desktop-agent-access.html) was reviewed on 2026-12-26. Its one new part, a wide segmented choice, is checked against `design/` first. |
| API change carries its proto | No REST operation or payload changes. Voice frames gain optional fields: `proto_in_sync` and the API lock are run, and regenerated if they say so. |
| End-to-end with dummyplug | Applies. See quickstart. |
| Compatibility tracked | Applies. Four entries for #82, listed in [research.md](research.md), R9. |
| Matching submodule branches | Neither submodule changes. The branch exists here only; `just checkout` would move their commits, so it waits for the user's word. |

Checked again after design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/099-desktop-agent-access/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── contracts/
│   ├── live-voice-sentence.md
│   └── agent-access-commands.md
├── quickstart.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── live_voice/frame.rs              # SentenceExtras replaces CallClient; `carried` on the transcript
├── live_voice/session.rs            # send_turn takes the admitted request
├── agents/agent/mod.rs              # the spoken note: say what you need from the person
└── integrations/kinds/{web_browser,computer_use}.rs   # agents_may_install = false
crates/vizier-http/
├── src/topic.rs                     # admit(), used by typed and spoken messages
└── tests/live_voice_frames.rs       # parity

app/src-tauri/src/
├── settings.rs                      # AgentAccess
├── agent_access.rs                  # new: read, change, first level, the event
├── browser/{manager,commands}.rs    # refused when off; saved browsers; the sweep
├── backend/{mod,embedded,remote}.rs # agent_ids in place of browser_agents
├── engine.rs                        # browser_agent_ids goes
├── companion/{mod,commands}.rs      # Allowed from the level, not from the server
└── shell.rs                         # commands registered

webui/app/
├── lib/messageExtras.ts             # new: what any message carries
├── lib/liveVoice/{outbox,session,frames}.ts
├── lib/clientTools/{builtin.tsx,browser.ts,computer.ts}   # addons.ts goes
├── lib/integrations.ts              # the two kinds hidden from people
├── stores/{turns,drafts,remote,agentAccess}.ts
├── screens/chat/{ChatView,Composer,useLiveVoice,useCompanionToggle,useRemoteToggle}
├── screens/companion/{Island,Talk}.tsx
├── screens/{search,settings,integrations}/
├── layouts/useAppActions.ts
├── api/transport/{common,tauri}.ts
└── routes/settings-agent-access.tsx # new
design/src/components/               # FilterTabs (fills its row), Island (off), with stories
docs/src/app/{browser,companion,remote-mode}.md, docs/src/configuration/{live-voice,shortcuts,search}.md
docs/architecture/{companion,desktop,live-voice,webui}.md, docs/feature-map.md
```

**Structure Decision**: the existing layout. New files are one page, one store, one shared function and one app module.

## Delivery Order

1. **Voice parity** (story 1), able to ship as its own pull request. It reads the browser's switch through `offered`, so it works with the addons as they are.
2. **The access record and its enforcement** (story 2), app side first, then the store and the page.
3. **Saved browsers** (story 3). The sweep's change must land in the same commit as step 2, or updating signs agents out.
4. **The island while off** (story 4).
5. **Hiding the old addons, #82, docs** (story 5).

## Risks

- **Moving the checks out of the receive loop** touches every typed message. It is a move without changes first, with the existing socket tests green, and only then used for speech.
- **Files on a call**: an upload must not hold up speech. See R3.
- **On by default** offers the browser to agents that never had it, on servers too. Accepted in the spec, and in the release notes.

## Complexity Tracking

No violations.
