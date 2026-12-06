# Implementation Plan: Sharee Permissions and Simpler Roles

**Branch**: `074-sharee-permissions` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/074-sharee-permissions/spec.md`

## Summary

Roles shrink to 15 install-wide permissions: admin, basics, and feature limits that cap even owners. Owners may do everything else on their own agents. Each share on an agent carries a set of ten grants, offered as three presets: Chat, Collaborator and Full.

Every agent access check moves to one engine decision, `access::may(caller, agent, AgentAction)`. It replaces `can_view_agent`, `can_edit_agent`, `can_show_platform_chats`, `Caller::manages` and the six `ALL`/`OWNED` constant pairs.

Storage and upgrade:
- **Shares** live in `AgentConfig.shared_to`, whose elements become `Share { user_id, grants }`. A lenient deserializer reads old bare ids as Chat.
- **Roles** are rewritten once at startup by a temporary migration.

The WebUI stops mirroring rules and reads a per-caller `access` field instead. The sharing tab gains a preset picker and the Roles page regroups, with both mocked up first. Details: [research.md](research.md).

## Technical Context

**Language/Version**: Rust 2024 (workspace toolchain); TypeScript (React Router WebUI, `design/` Storybook)

**Primary Dependencies**: existing only (serde, axum via `vizier-http`, utoipa). No new crates.

**Storage**: SQLite (default) and PostgreSQL through `SqlStorage`.
- Shares live in the serialized agent config, so there are no schema files in either dialect.
- Roles keep their table; only their values are rewritten.
- One migration marker key is added.

**Testing**: `cargo test --workspace`; `cargo test -p vizier-core --no-default-features --features <flag>` for flags touched (`utoipa`); the conformance suite with re-recorded baselines; `just web-check`. End-to-end: the dummyplug steps in [quickstart.md](quickstart.md), per the constitution's e2e gate.

**Target Platform**: the `vizier` server (Linux/macOS/Docker) and the desktop app (macOS/Linux/Windows), through the same core services.

**Project Type**: Rust workspace: engine library, HTTP gateway, binary, Tauri app, WebUI.

**Performance Goals**: an access decision is in-memory over the already-loaded agent config, with no extra storage reads per check.

**Constraints**:
- Authorization lives in core, never in handlers.
- The gateway reaches agents only through `AgentsClient`.
- Temporary migrations never block startup.
- Compatibility code gets a #82 entry.
- No `Utc::now` in new code.
- Clippy stays at zero warnings.

**Scale/Scope**:
- ~60 access-check call sites across ~25 service files, plus `vizier-http/src/topic.rs`.
- WebUI: `lib/access.ts`, `lib/permissions.ts`, the sharing tab, the Roles page, the agent screens that hide controls.
- `design/`: `ShareList`.

## Constitution Check

*GATE: checked before Phase 0 research and re-checked after Phase 1 design.*

| Gate | Status |
|---|---|
| I. Lean by default | ✓ No new crate, table or trait. One enum (`AgentAction`) and one function replace six constant pairs and four helpers. |
| II. Trait-based extensibility | ✓ The `AgentAction` match is a closed authorization table, not dispatch over pluggable kinds. It removes the duplicated `all/owned` rule from six modules and the WebUI's mirror of it. |
| III. Self-contained default | ✓ No external service. Both backends are covered without dialect-specific schema. |
| IV. Portability | ✓ No platform code. |
| V. Unified errors & observability | ✓ Refusals are `ServiceError::Forbidden` with the missing name. The migration logs through `tracing`. |
| Authorization in core | ✓ The `model_override` check leaves `vizier-http/src/topic.rs` for core. |
| Ownership fencing / agent seam | ✓ Not touched. Access reads `AgentConfig` from storage, as today. |
| Temporary migrations | ✓ `migrate_role_permissions_v1` logs and retries. It gets a #82 entry, as do the lenient `shared_to` reader and the `agents:shell_config` alias. |
| Design before UI code | ⚠ Required, and the tasks are ordered for it. The sharing tab, Roles page and sharee view are mocked up and approved before `design/` or `webui/` code. `ShareList` changes in `design/` (with a story, both themes) before `webui/` uses it. |
| E2E via dummyplug | ✓ [quickstart.md](quickstart.md) scripts every story. |
| Verify what a change touches | ✓ `utoipa` flag alone (OpenAPI types change); `just web-check`; the `app/` workspace compiles (it hosts core). |
| Comments carry the why | ✓ No spec or task ids in code comments. |

Post-design re-check: there are no violations, so Complexity Tracking stays empty.

## Project Structure

### Documentation (this feature)

```text
specs/074-sharee-permissions/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── http-api.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── access.rs                      # AgentAction, ShareGrant, Preset, may(), Denied, access_of(); the matrix test
├── schema/agent.rs                # Share; shared_to: Vec<Share> with the lenient reader
├── schema/commands.rs             # shared_to element type follows
├── storage/user.rs                # AVAILABLE_PERMISSIONS = 15; RETIRED_PERMISSIONS
├── dependencies.rs                # migrate_role_permissions_v1 + tests
├── service/roles.rs               # check_permissions: retired names, shell_config alias
├── service/agents.rs              # sharing get/patch (shares, set, presets); delete/edit via may(); access field
├── service/users.rs               # delete removes the user's shares
├── service/{memory,core,skills,artifacts,tasks,triggers,topics,conversations,
│            integrations,custom_tools,secrets,shares,setup_state,inbox,overview,
│            link_targets,detached,apps}.rs   # call may() with the matching action
├── {artifacts,custom_tools,integrations,secrets,triggers}/access.rs  # ALL/OWNED constants removed
└── consultations/access.rs        # may(.., Chat)

crates/vizier-http/src/
├── topic.rs                       # model choice asks core
├── api/v1/agents/mod.rs           # OpenAPI for the sharing shapes
└── tests/conformance/             # fixtures renamed, sharee fixtures, baselines re-recorded

design/src/components/ShareList/   # per-person preset menu + story
webui/app/
├── lib/access.ts                  # helpers read agent.access.actions
├── lib/permissions.ts             # three groups, 15 entries
├── routes/agent-config.tsx        # sharing tab: presets
├── routes/settings-role.tsx       # Roles page
├── api/endpoints/agents.ts        # sharing + access types
└── screens/…                      # hide controls by access

docs/architecture/agents.md        # the access rule, one paragraph
docs/src/                          # roles and sharing pages; rest-api.md visibility line
```

**Structure Decision**: The engine change is in `vizier-core` (`access.rs` plus call sites). HTTP changes are limited to OpenAPI shapes, removing the `topic.rs` check and the conformance tests. The UI changes in `design/` first, then `webui/`. No new crate or module.

## Delivery order

1. **Engine core**: `access.rs` (types, `may`, matrix test), `Share` with its lenient reader, the role catalogue and retired names, the migration. This is the foundation, and it lands with call sites still compiling through thin wrappers.
2. **Call sites**: move every service to `may`, delete the `ALL`/`OWNED` constants and `manages`, move the `topic.rs` check to core, remove shares on user delete.
3. **API**: sharing `set` and presets, the `access` field, OpenAPI, conformance fixtures and baselines.
4. **Mockups → `design/` → `webui/`**: sharing tab, Roles page, sharee view.
5. **Docs and #82**: architecture note, user docs, and #82 entries for the three compatibility items.
6. **Verify**: the quickstart end to end, `just run` against an upgraded copy of a real workspace, and the clippy and flag jobs.

## Complexity Tracking

None.
