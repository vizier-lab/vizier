# Implementation Plan: Secret References and Global Secrets

**Branch**: `096-secret-references` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/096-secret-references/spec.md`

## Summary

A connection's secret fields may hold `${secret:NAME}`, and a global MCP server's `${global:secret:NAME}`. Global secrets are new, with their own page and permission.

The stored settings keep the reference. The value is filled in at the two places that already decide what may be used, so no connection kind changes (R1). A changed secret reaches agents through the check they already make before a turn, and bots through the look their watcher already takes every 5 seconds, even when an event is lost (R3). One check on every write decides who may add a reference or change a connection that has one (R5). The redactor that already scrubs scripts starts each turn knowing the values filled in (R8).

## Technical Context

**Language/Version**: Rust 2024 edition; TypeScript and React 19 in `webui/` and `design/`.

**Primary Dependencies**: none added.

**Storage**: one new table, in SQLite's idempotent schema and a PostgreSQL migration. One new value in an existing event table. No data migration.

**Testing**: `cargo test` (parser, resolve, permissions, storage, API), vitest and Storybook; end-to-end: the dummyplug steps in [quickstart.md](quickstart.md), automated in `tests/dummyplug_e2e.rs`, then by hand on SQLite, PostgreSQL and two nodes.

**Target Platform**: every current server and desktop target; no platform-specific code.

**Project Type**: Rust workspace (engine library, gateways, binary, desktop app) with a WebUI.

**Performance Goals**: a replaced secret is in use from the next turn, and by bots within 10 seconds (SC-002). An agent with references pays one more indexed read per turn, others none.

**Constraints**: a running turn is never stopped; a value never reaches a view, a log or an export; a storage failure never counts as a missing secret; existing connections behave the same.

**Scale/Scope**: 5 stories, 24 requirements; 1 table, 1 permission, 4 operations, 1 new Settings page, 1 new component and changes to 3 forms.

## Constitution Check

*GATE: passed before research, checked again after design: still passing.*

| Principle / gate | Status | How |
|---|---|---|
| I. Lean by default | Pass | No dependency, flag, crate or setting. Change log, revision, redactor, masking and encryption are reused. |
| II. Trait-based extensibility | Pass | Nothing branches on a kind: secret fields come from its listing, and `redact` changes once in the trait's default. |
| III. Self-contained default | Pass | Works on the default SQLite install; no outside secret store. |
| IV. Portability | Pass | No platform code. |
| V. Errors and observability | Pass | `VizierError`, `tracing`; values are scrubbed before an error is logged. |
| Optional capabilities behind flags | Pass | Not optional: it is part of how connections are set up. Each `channel-*` and `addon-*` flag is still built alone. |
| An API change carries its proto | Pass | Regenerated in the same change, with four handlers (R11). |
| Roles independent | Pass | Nodes share only storage and the existing event. |
| Design before UI code | Pass | [Mockup](mockup.html) reviewed on 2026-12-25; parts are built in `design/` with stories, then used. |
| E2E through dummyplug | Pass | [quickstart.md](quickstart.md). |
| Compatibility code tracked in #82 | Pass, none added | A new table and additive API fields only. |
| Lint, comments, commits | Pass | As the repository requires; no workspace `cargo fmt`. |

## Project Structure

### Documentation (this feature)

```text
specs/096-secret-references/
├── spec.md
├── mockup.html
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── http-api.md
│   ├── agent-tools.md
│   └── ui.md
├── checklists/requirements.md
└── tasks.md                     # /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── secrets/
│   ├── reference.rs             # new: parse and fill in references
│   ├── service.rs               # publish after a write; who uses a secret
│   └── redact.rs                # start with a connection's values
├── integrations/
│   ├── resolve.rs               # new: references to values, or why not
│   ├── references.rs            # new: what a write may do with references
│   ├── effective.rs             # returns resolved connections
│   ├── kind.rs                  # redact shows references
│   ├── service.rs, install.rs   # call the check; install.rs writes global secrets
│   └── mod.rs                   # values for the redactor
├── channels/                    # connections.rs resolves and re-looks; readers.rs scrubs errors
├── agents/                      # agent/mod.rs current_tools; process.rs redactor; mcp/ errors; tools/ descriptions
├── storage/                     # global_secret; token check on resolved values; schema and migration
├── encryption/                  # fields.rs, migrate.rs: the new table
├── agent_file/                  # references in export and import
├── service/                     # global_secrets.rs new; secrets, integrations, install_integrations, shares
└── access.rs, storage/user.rs   # settings:secrets
crates/vizier-http/              # api/v1/global_secrets.rs, API_VERSION, api.lock.json
crates/vizier-grpc/              # services/global_secrets.rs, auth.rs, generated proto
design/src/components/           # SecretPicker new; TextField, KeyValueEditor, SettingsNav
webui/app/                       # lib/secretRefs.ts, SecretInput, routes/settings-secrets.tsx, forms, permissions, search
docs/                            # secrets.md, install-integrations.md, mcp.md, channels.md, encryption.md,
                                 # architecture/integrations.md, feature-map.md
```

**Structure Decision**: Engine work in `vizier-core`, routes in `vizier-http` and `vizier-grpc`, parts in `design/` before `webui/`. The submodules don't change.

## Order of work

1. **References for agents** (Stories 1, 2): parser, resolve, refresh, missing secrets, token check, scrubbing. Works through the API before any UI.
2. **Permissions** (Story 4) for agents' connections. It ships with step 1, never after it: references without the check would leak.
3. **Global secrets** (Story 3): table, permission, operations, global scope.
4. **UI**: `design/`, then the picker in the forms, the page, "Used by" and deleting (Story 5).
5. **Export and import**, docs, feature map.

## Risks

- **A path that uses settings without resolving** would send the reference as text. A test runs every registered kind with a secret field and fails if the text gets through.
- **A resolved connection being saved** would store the value. Saving refuses an `Integration` that carries filled-in values.
- **`in_use` now depends on secrets being readable**: one that can't be decrypted leaves its agent without connection tools, as an unreadable connection does today. The log names the secret.

## Complexity Tracking

No violations.
