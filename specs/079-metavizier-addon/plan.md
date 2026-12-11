# Implementation Plan: Metavizier Addon

**Branch**: `079-metavizier-addon` | **Date**: 2026-12-11 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/079-metavizier-addon/spec.md`

## Summary

Metavizier is a built-in addon whose tools create, change, connect and delete other agents as the person who is talking. Each call works out who that is, resolves their current role, and calls the same service functions the HTTP API calls, so there is no second set of access rules.

Three things do not exist yet and carry the weight of the feature:

1. **A sender that cannot be forged.** The `user` on a request is a name to show, which unlinked people share, so requests gain a server-stamped `sender`, and a turn knows whether exactly one identified person is asking.
2. **A rule that stops the capability spreading**, enforced in the integration service below every caller.
3. **A deletion confirmation the agent cannot word or fake**, over the existing question cards.

Around them: a partial update for agent settings, a change record with one new page, and a notification to the owner.

## Technical Context

**Language/Version**: Rust (workspace edition); TypeScript 5 / React 19 for `design/` and `webui/`

**Primary Dependencies**: no new crates and no new npm packages

**Storage**: one new table, `agent_change`, on SQLite and PostgreSQL (`0023_agent_change.sql`); pending deletions in `StateStorage`; one optional field on the stored request JSON. No data migration.

**Testing**: `cargo test --workspace`; `cargo test -p vizier-core --no-default-features --features addon-metavizier`; storage tests on both backends; conformance baselines re-recorded; `just web-check`. End-to-end: dummyplug agent steps in [quickstart.md](quickstart.md).

**Target Platform**: the server binary and the desktop app, every OS alike

**Project Type**: engine library, web service, WebUI, desktop host

**Performance Goals**: no cost to a turn that does not use the addon beyond stamping the sender. Each call adds a few primary-key reads.

**Constraints**: role, share and addon changes apply on the next call without a restart (FR-008); no setting value or secret in a record, log, notification or listing; agents are reached only through `AgentsClient`

**Scale/Scope**: 11 tools, 1 permission, 1 table, 1 route, 1 new page, 1 dialog

## Constitution Check

*GATE: passed before research; re-checked after design.*

| Principle / gate | Verdict |
|---|---|
| I. Lean | Pass. No dependency. Two new trait methods, each with a present use: `required_permission` serves metavizier and Shell, `agents_may_install` is the spread rule itself. No approval queue, rate limit or scopes. |
| II. Trait-based extensibility | Pass. The addon is an `IntegrationKind`; its limits are trait methods, so dispatch never names a kind. This also removes the WebUI's `kind === 'shell'` check. |
| III. Self-contained | Pass. No network or service. |
| IV. Portability | Pass. No platform code. |
| V. Errors and logging | Pass. Tools return `VizierError` with the service's message; `tracing` only. |
| Optional capability behind a flag | Pass. `addon-metavizier`; the API's shape does not depend on it. |
| Design before UI code | **Needs the user's review** of [mockups/metavizier.html](mockups/metavizier.html) before any UI task. Engine work does not wait for it. |
| Authorization lives in core | Pass. `access`, `service` and `integrations/service.rs`; the new route only calls a service. |
| E2E through a dummyplug agent | Planned: [quickstart.md](quickstart.md), `dummyplug_e2e.rs`. |
| Verify what a change touches | Core changes, so CI runs everything; run the flag alone locally. |
| Matching submodule branches | **To do**: `just checkout 079-metavizier-addon`. `landing` and `dummyplug` show local changes now, so check them first. Neither is changed by this feature. |
| Compatibility code | None. An old stored request without a sender is refused, which needs no shim. |

No violations; Complexity Tracking is empty.

**Re-check after design**: the widest change is the `asker` field on `ToolContext`, which touches about twenty places that build one. It stays, because its default is "nobody" and a forgotten place therefore refuses instead of allowing.

## Project Structure

### Documentation (this feature)

```text
specs/079-metavizier-addon/
├── plan.md              # This file
├── research.md          # Decisions and rejected alternatives
├── data-model.md        # Sender, asker, patch, deletion request, change record
├── quickstart.md        # Dummyplug end-to-end steps and UI checks
├── contracts/
│   ├── agent-tools.md   # The tools, their refusals and the deletion card
│   └── http-api.md      # Changed and new routes
├── mockups/metavizier.html
├── checklists/requirements.md
└── tasks.md             # Created by /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/
├── Cargo.toml                       # addon-metavizier, in full
└── src/
    ├── access.rs                    # perm::METAVIZIER
    ├── auth/mod.rs                  # AuthMethod::OnBehalf { agent_id }
    ├── schema/
    │   ├── request.rs               # RequestSender; VizierRequest.sender
    │   ├── agent_change.rs          # new
    │   └── notification.rs          # AgentChanged
    ├── metavizier/                  # new: acting(), change record, deletion request, views
    ├── agents/
    │   ├── asker.rs                 # new: Asker and its rules
    │   ├── agent/mod.rs             # fill the asker; add mid-turn senders; tool context deps
    │   ├── detached/                # reset the asker
    │   └── tools/{mod.rs,metavizier/,self_integrations.rs}
    ├── integrations/
    │   ├── kind.rs                  # required_permission, agents_may_install, warning, deps
    │   ├── kinds/{metavizier.rs,shell.rs,mod.rs}
    │   └── service.rs               # Actor::OnBehalf and the three rules
    ├── questions/                   # present(), shared with ask_question
    ├── service/{agents.rs,integrations.rs,agent_changes.rs}   # patch(); actor from principal; list
    ├── notifications/               # agent_changed
    ├── platform_links/sender.rs, live_voice/session.rs        # stamp the sender
    └── storage/{user.rs,agent_change.rs,sqlite/agent_change.rs,sqlite/notification.rs}
        └── sql/postgres/migrations/0023_agent_change.sql
crates/vizier-http/src/
├── topic.rs                         # clear, then stamp the sender
└── api/v1/agent_changes.rs          # GET /agent-changes
design/src/components/IntegrationLogo/   # the metavizier logo, with its story
webui/app/
├── routes/{integrations-addons.tsx,settings-agent-changes.tsx}
├── api/endpoints/agentChanges.ts; schema.d.ts regenerated
└── lib/{permissions.ts,access.ts,agentChanges.ts}
docs/
├── architecture/{agents,integrations,tools,notifications}.md
└── src/configuration/metavizier-addon.md, build-flavours.md, agents.md, api-integration/rest-api.md, SUMMARY.md
.github/workflows/ci.yml             # the flag, in changes and in the flag list
```

**Structure Decision**: a vertical slice through the existing layers. The addon's own logic sits in `metavizier/`, with thin tools over it. Nothing else in the engine refers to metavizier by name.

## Build order

1. **Who is asking**: `RequestSender`, stamping at every entry, `Asker`. Nothing uses it yet, so it can be tested alone.
2. **The spread rule**: trait methods, `OnBehalf`, the Shell check on the server.
3. **Create, list, change** (Stories 1 to 3): `acting()`, `patch()`, the addon and its first tools, the change record. This is the first usable version.
4. **Delete**: `questions::present`, the two deletion tools.
5. **Integrations** (Story 4).
6. **Notification, route and WebUI** (Stories 5 and 6), after the mockup is approved.
7. **Docs, CI and the full quickstart**.

The addon must not be registered before step 2 is in place.

## Risks

| Risk | Answer |
|---|---|
| An entry point is missed when stamping | It reads as nobody and is refused; a test sends one message through each entry |
| Text the agent reads talks it into changing agents | It can reach only what the asking person can manage, deletion needs their own yes, and every change is recorded |
| The server-side Shell check surprises someone | Only a role without `agents:shell` using the API directly notices; the WebUI already blocked it. Noted in the docs and the changelog |
| A long build outlives the tool call | The change and its record run in their own task (research R7) |

## Complexity Tracking

*Empty: no constitution violations.*
