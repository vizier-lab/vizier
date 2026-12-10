# Implementation Plan: Agent Profile Customization

**Branch**: `076-agent-profile-customization` | **Date**: 2026-12-11 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/076-agent-profile-customization/spec.md`

## Summary

An agent gets a **profile**: a style (Sigil, Beam, Bauhaus, Ring, Pixel), one of eight color slots (or Plain) and a pattern seed. The profile is stored on the agent's config as one optional field, written through its own endpoint (`PUT /api/v1/agents/{id}/profile`) that saves to storage directly and never reaches the agent host, so a change applies at once with no rebuild and no interrupted turn (the same shape as the sharing endpoint). The list and detail responses carry it, so every client sees the same face.

Drawing is entirely in the WebUI. `design/` gains the eight agent-color tokens (new roles in the theme system, derived for every scheme), a hook that resolves them to hex, and a `Sigil` that draws any style from a profile; the other styles come from `boring-avatars`, already a dependency. Call sites do not change one by one: `Sigil` looks the profile up by agent id through a small context the WebUI fills from the agents store. Config and the New agent dialog get the Profile controls from the approved mockups.

## Technical Context

**Language/Version**: Rust (edition of the workspace) for the engine and HTTP; TypeScript 5 / React 19 for `design/` and `webui/`

**Primary Dependencies**: no new crates and no new npm packages. `boring-avatars` 2.0.4 (already in `design/`) draws Beam, Bauhaus, Ring and Pixel; `utoipa` (existing, behind its flag) documents the endpoint; the WebUI types are regenerated with the existing `gen:api`.

**Storage**: the agent's config document, a JSON value behind `AgentStorage::update_agent` on both SQLite and PostgreSQL. One new optional field, `profile`, with a serde default: no schema migration, no PostgreSQL migration file. An agent without it reads as Plain.

**Testing**: `cargo test -p vizier-core` (service, access, config round trip), `cargo test -p vizier-http` (route, conformance baselines re-recorded), `cargo test -p vizier-core --test dummyplug_e2e profile`; `just web-check` (typecheck, token lint, vitest of `design/` and `webui/`). End-to-end: dummyplug agent steps in [quickstart.md](quickstart.md).

**Target Platform**: the single binary's WebUI (browser, and the Tauri desktop app through the same router and dispatcher); phone widths included.

**Project Type**: web service plus WebUI (and a desktop host that shares both).

**Performance Goals**: a profile change shows in the rail within 1 s (SC-001); drawing a face stays cheap enough for a list of agents (no per-face network call, no per-face observer: the color hook shares one observer like `useSchemeHues`).

**Constraints**: no agent rebuild on a profile write (FR-017); existing agents render identically (SC-002), so the id-derived sigil rule in `sigilCells.ts` is untouched and Plain draws exactly as today; every new color token needs a role (`vizier.test.ts`); no `fetch` outside `webui/app/api/transport/`.

**Scale/Scope**: eight color slots, five styles, about 18 `Sigil` call sites in `design/`, 8 in `webui/`, two screens changed (New agent dialog, Config), roughly 20 bundled color schemes in light and dark.

## Constitution Check

*GATE: passed before research; re-checked after design.*

| Principle / gate | Verdict |
|---|---|
| I. Lean | Pass. No dependency, no abstraction for a single use. The profile is one optional field and one endpoint; the call-site problem is solved by one lookup context rather than threading a prop through 26 components. |
| II. Trait-based extensibility | Pass. Nothing branches on a type tag in engine code (the profile is plain data). In `design/`, styles are a lookup table keyed by style, so adding a style is one entry. |
| III. Self-contained | Pass. No network, no new service. |
| IV. Portability | Pass. No platform code. |
| V. Errors and logging | Pass. The service returns `ServiceError` (`invalid`, forbidden, not found); no `unwrap` outside tests. |
| Design before UI code | Pass. Mockups reviewed: `mockups/agent-profile-picker.html`, `mockups/agent-profile-creation-and-config.html`. |
| Authorization lives in core | Pass. The check is `access::may(..., AgentAction::EditConfig)` in `service::agents`; the route only calls the service. |
| E2E through a dummyplug agent | Required and planned: [quickstart.md](quickstart.md), `dummyplug_e2e.rs`. |
| Verify what a change touches | Shared crate `vizier-core` changes, so the full CI matrix runs; run `cargo test --workspace` and the `web` job locally. |
| Lint hygiene / comments | Clippy zero warnings in both workspaces; comments carry the why only; no spec ids in code. |
| Matching submodule branches | **To do**: `just checkout 076-agent-profile-customization` creates the branch in `landing` and `dummyplug`; the git hook only made the workspace branch. No submodule is changed by this feature. |

No violations; Complexity Tracking is empty.

**Re-check after design**: the one place that looked like a smell is `Sigil` reading a context instead of taking a profile prop. It stays: the prop remains available and wins when given (stories, the preview card, the picker), and the context only supplies the default for callers that today pass nothing but an id. That is fewer touched files, not more indirection.

## Project Structure

### Documentation (this feature)

```text
specs/076-agent-profile-customization/
├── plan.md              # This file
├── research.md          # Decisions and rejected alternatives
├── data-model.md        # The profile, its states, how a face is resolved
├── quickstart.md        # Dummyplug end-to-end steps and UI checks
├── contracts/
│   └── profile-api.md   # PUT /agents/{id}/profile and the fields it adds
├── mockups/             # The two reviewed mockups
├── checklists/requirements.md
└── tasks.md             # Created by /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── schema/
│   ├── agent.rs              # AgentConfig.profile: Option<AgentProfile>; AgentProfile, ProfileStyle, ProfileColor
│   └── commands.rs           # AgentSummary.profile
├── service/agents.rs         # update_profile(); list/detail carry profile; update() keeps the stored profile
│                             # (and the stored avatar_url when the body omits it); create() accepts profile
└── tests_support.rs          # AgentSummary/AgentConfig literals gain profile: None
crates/vizier-core/tests/dummyplug_e2e.rs   # profile applies without interrupting a turn
crates/vizier-http/src/api/v1/agents/mod.rs # PUT /{agent_id}/profile, OpenAPI
crates/vizier-http/tests/                   # route + conformance baselines
design/src/
├── tokens/tokens.css         # --vz-agent-{red…magenta}, light and dark
├── lib/useSchemeColors.ts    # + useAgentColors() (hex values, one shared observer)
├── lib/agentFace.ts          # profile type, slot names, dot-color rule, tone palette for non-sigil styles
├── brand/Sigil/              # Sigil draws any style from a profile; sigilCells.ts untouched
├── lib/SigilProfiles.tsx     # context: agentId -> profile, so call sites need no new props
└── components/
    ├── SigilPicker/          # style tiles, color swatches, Reroll, picture; stories
    ├── AgentPreviewCard/     # shows the profile, new note
    └── ProfileCard/          # the creation dialog's Profile card (header, picker, narrow-screen face); story
webui/app/
├── lib/themes/{roles,derive,presets}.ts   # 8 agent/* roles, derived per scheme, overridden where a palette publishes them
├── lib/agentForm.ts          # profile in the creation form (random color at open)
├── api/endpoints/agents.ts   # updateProfile(); types; schema.d.ts regenerated
├── stores/agents.ts          # profile on the summary; setProfile() optimistic with rollback
├── routes/agent-config.tsx   # Identity card: picker + Reroll; form no longer carries the picture
├── screens/agents/NewAgentDialog.tsx      # Profile card; Review row; sends profile on create
└── screens/shell/…           # provider that fills SigilProfiles from the agents store
docs/
├── architecture/{webui,agents}.md         # the profile, the context, the endpoint that never rebuilds
└── src/                                    # user page: choosing an agent's face
```

**Structure Decision**: a vertical slice through the existing layers, each change in the layer that already owns it: data and the write in `vizier-core`, the route in `vizier-http`, drawing in `design/`, wiring in `webui/`. No new crate, module tree or flag.

## Phases

**Phase 0** ([research.md](research.md)) settles the six open design questions: where the profile is stored, how a change avoids a rebuild, what happens to the picture, how a slot becomes a shade in every scheme, how call sites get the profile, and how the sigil's rule survives.

**Phase 1** ([data-model.md](data-model.md), [contracts/profile-api.md](contracts/profile-api.md), [quickstart.md](quickstart.md)) fixes the data, the wire contract and the checks.

**Phase 2** is `/speckit-tasks`.

## Complexity Tracking

*Empty: no constitution violations.*
