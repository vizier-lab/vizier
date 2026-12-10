---

description: "Task list for agent profile customization"
---

# Tasks: Agent Profile Customization

**Input**: Design documents from `specs/077-agent-profile-customization/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/profile-api.md](contracts/profile-api.md), [quickstart.md](quickstart.md)

**Tests**: included. The plan makes them part of the work: the constitution requires an end-to-end dummyplug check for an HTTP/WebUI change, SC-002 and SC-004 are only provable by tests, and the form-save trap in research R2 needs one pinned.

**Organization**: grouped by user story. The profile's data and its drawing are shared by every story, so they are Foundational; each story phase then adds the screen or behavior that story is about.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1 to US6, as in the spec
- Paths are from the repository root. `design/` is built (with a story) before `webui/` uses it.

---

## Phase 1: Setup

- [ ] T001 (skipped: `just checkout` would reset the modified `dummyplug` pointer and nothing in a submodule changes) Run `just checkout 077-agent-profile-customization` so the branch exists in `landing` and `dummyplug` as well as the workspace (the git hook only made the workspace branch); change nothing in either submodule.
- [X] T002 Re-read the themes section of `docs/architecture/webui.md` and `docs/architecture/agents.md`, and keep their rules: a new `--vz-*` color token needs a role (`vizier.test.ts`), only `webui/app/api/transport/` may call `fetch`, authorization stays in `vizier_core::service`.

---

## Phase 2: Foundational (blocks every story)

**Purpose**: the profile exists as data on the agent and as something a face can be drawn from, in every theme. After this phase nothing is visible yet except that every existing agent still draws as before.

### Engine: the data

- [X] T003 [P] Add `AgentProfile { style, color, seed }`, `ProfileStyle` (`sigil`, `bauhaus`, `ring`, `pixel`) and `ProfileColor` (`plain`, `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `purple`, `magenta`) to `crates/vizier-core/src/schema/agent.rs`: lowercase serde names, every member optional, `utoipa::ToSchema` behind the `utoipa` flag, `///` docs written as user-facing text. Re-export from `crates/vizier-core/src/schema/mod.rs`.
- [X] T004 Add `profile: Option<AgentProfile>` to `AgentConfig` in `crates/vizier-core/src/schema/agent.rs` with `#[serde(default, skip_serializing_if = "Option::is_none")]`. Fix every `AgentConfig` literal the compiler flags (`crates/vizier-core/src/tests_support.rs`, `crates/vizier-core/src/service/agents.rs` `into_config`, `crates/vizier-core/src/agents/mod.rs`, `crates/vizier-core/src/agents_client.rs`, `crates/vizier-http/src/test_support.rs`, `crates/vizier-core/examples/headless.rs`) with `profile: None`.
- [X] T005 Add `profile: Option<AgentProfile>` (same serde attributes) to `AgentSummary` in `crates/vizier-core/src/schema/commands.rs` and to `AgentDetail` in `crates/vizier-core/src/service/agents.rs`; fill both from the stored config in `list()` and `detail()`; fix the nine `AgentSummary` literals the compiler flags.
- [X] T006 [P] Unit tests in `crates/vizier-core/src/service/agents.rs` (or its test module): an agent with no profile serializes with no `profile` field; one with a profile round-trips through storage on SQLite; an unknown style or color is rejected by deserialization.

### Design: tokens and color

- [X] T007 [P] Add the eight tokens `--vz-agent-red` … `--vz-agent-magenta` to `design/src/tokens/tokens.css` for the light and dark default theme (values tuned so light dots reach 3:1 on all eight; the mockup's Vizier set is the starting point), and the matching typed entries in `design/src/tokens/tokens.ts`.
- [X] T008 Add an `agent` role group and eight roles `agent/red` … `agent/magenta` (bound to the tokens above) to `webui/app/lib/themes/roles.ts`, and derive them in `webui/app/lib/themes/derive.ts` from the scheme's accent and ground at a lightness that reads on that ground, as `hue/1` to `hue/5` are derived. Extend `webui/app/lib/themes/vizier.test.ts` and `derive.test.ts` so the new tokens and roles are covered.
- [X] T009 [P] Add `useAgentColors()` to `design/src/lib/useSchemeColors.ts`: the eight colors as hex, null-free (falls back to the computed token values when no scheme painted them), sharing the existing single observer.
- [X] T010 [P] Create `design/src/lib/agentFace.ts`: the `AgentProfile` TypeScript type, the slot list and names, `dotColor(shade, lightest, darkest)` (lightest unless under 3:1, then darkest), and `toneRamp(shade, lightest, darkest)` (the five tones for the non-sigil styles; a grey ramp from ink for Plain). Add `design/src/lib/agentFace.test.ts` for the dot rule and the ramp.

### Design: drawing a face

- [X] T011 Add `design/src/lib/SigilProfiles.tsx`: a context mapping agent id to profile, a provider and a `useSigilProfile(agentId)` hook; an id with no entry returns undefined. Export from `design/src/index.ts`.
- [X] T012 Rework `design/src/brand/Sigil/Sigil.tsx` to draw any style from a `profile` prop, falling back to the context profile for its `agentId`, and to Plain (today's look) when there is none: Sigil is the 8×8 dots on the shade with `dotColor`; the other styles use `boring-avatars` as a rounded square with `toneRamp`; a `seed` replaces the agent id as the name hashed; `image` still wins. Keep `sigilCells.ts` untouched. Styles are one lookup table keyed by style, not a `switch` in the component.
- [X] T013 [P] Add `design/src/brand/Sigil/sigilCells.test.ts` pinning the cells of fixed ids (`research`, `nancy`, `shen`, `ledger`, plus one that needs the `#` retry) and `design/src/brand/Sigil/Sigil.test.tsx` asserting a Sigil with no profile renders the same markup as before the change (ink dots, ground background, `border-border-strong`).
- [X] T014 [P] Update `design/src/brand/Sigil/Sigil.stories.tsx`: every style, every color, every size, Plain, live, with a picture, in both themes.

### WebUI: wire the context

- [X] T015 Regenerate the WebUI types after the engine types exist: run the OpenAPI export and `npm run gen:api` in `webui/` so `webui/openapi.json` and `webui/app/api/schema.d.ts` carry `profile` on the summary and detail. Mirror the type in `webui/app/api/endpoints/agents.ts`.
- [X] T016 Add a provider that fills `SigilProfiles` from the agents store, mounted once in `webui/app/layouts/AppShell.tsx`, and keep `webui/app/stores/agents.ts` carrying `profile` on each summary. Add a case to `webui/app/stores/agents.test.ts`.

**Checkpoint**: `cargo test -p vizier-core` and `just web-check` pass; run the app and confirm every existing agent looks exactly as before (quickstart §1).

---

## Phase 3: User Story 1 - Give an agent a color and a style (Priority: P1) MVP

**Goal**: an owner picks a style and a color in Config and sees it everywhere at once, with no save and no restart.

**Independent Test**: quickstart §2, §3 and §6 (first rows): change the profile while a turn runs; the turn finishes, the agent is not restarted, the rail changes, "Unsaved changes" does not appear.

### Tests for User Story 1

- [X] T017 [P] [US1] `crates/vizier-core/tests/dummyplug_e2e.rs`: add a `profile` test: start a long dummyplug tool call, call `service::agents::update_profile` as the owner, assert the turn completes with its normal reply and the agent was not restarted, and that `service::agents::detail` shows the new profile.
- [X] T018 [P] [US1] Service tests for `update_profile` in `crates/vizier-core/src/service/agents.rs`: the owner and an `agents:manage_all` holder succeed; a Full sharee is refused; a person with no access gets not found; unknown agent is not found.
- [X] T019 [P] [US1] The form-save trap (research R2): a test that `service::agents::update` with a body that has no `profile` and no `avatar_url` leaves the stored profile and picture exactly as they were, and that a body which does send `avatar_url` still sets it.
- [X] T020 [P] [US1] `crates/vizier-http/tests/agent_profile.rs` (modelled on `agent_sharing.rs`): `PUT /agents/{id}/profile` over the real router for the owner, a sharee (403), a stranger (403) and an unknown agent (404); the response shape from the contract.
- [X] T021 [P] [US1] Conformance: add vectors for the new route to `crates/vizier-http/tests/conformance/groups/agents.rs` and re-record the baselines; the route must not remain in `pending.txt`.

### Implementation for User Story 1

- [X] T022 [US1] In `crates/vizier-core/src/service/agents.rs` add `UpdateProfileRequest { style, color, seed, avatar_url }` and `update_profile()`: load the config, `may(who, &config, AgentAction::EditConfig)`, replace `config.profile` (all members absent becomes `None`) and `config.avatar_url` (empty becomes `None`), write with `storage.update_agent` directly (never `deps.agents.update`), return the profile and picture. Use `ServiceError`, no `unwrap`.
- [X] T023 [US1] In the same file make `update()` keep the stored profile and keep the stored `avatar_url` when the body omits it (next to where it already keeps `owner_id` and `shared_to`).
- [X] T024 [US1] Add the route `PUT /{agent_id}/profile` to `crates/vizier-http/src/api/v1/agents/mod.rs` with the OpenAPI annotations, calling only the service; re-export `UpdateProfileRequest`. Then re-run T015's type generation.
- [X] T025 [P] [US1] Add `updateProfile()` to `webui/app/api/endpoints/agents.ts` (through the existing client, no `fetch` outside the transport).
- [X] T026 [US1] Add `setProfile()` to `webui/app/stores/agents.ts`: apply the change to the summary at once, call `updateProfile`, restore the previous summary and raise a toast ("Couldn’t save the profile. It’s back to how it was.") on failure. Cases in `webui/app/stores/agents.test.ts`: success, failure rollback.
- [X] T027 [P] [US1] Build the choice controls in `design/`: `design/src/components/SigilPicker/StyleTiles.tsx` (a labelled radio group of tiles, each drawn in the current color and pattern) and `design/src/components/SigilPicker/ColorSwatches.tsx` (Plain plus eight named swatches, the chosen one checked, the color named in text). Keyboard: one tab stop per group, arrow keys move. Stories for both.
- [X] T028 [US1] Rework `design/src/components/SigilPicker/SigilPicker.tsx` to the approved Identity layout (face, tiles, swatches; Reroll comes in US2, Picture in US4) and update `SigilPicker.stories.tsx`.
- [X] T029 [US1] In `webui/app/routes/agent-config.tsx` put the picker in the Identity card and bind it to `setProfile`; show the quiet line "Style, color and reroll apply at once. Nothing restarts." beside a check that lights for about 1.5 s after a change. The profile is not part of the form: no "Unsaved changes", Save stays untouched.
  - Changed 2026-12-11: the face is a form draft saved by Save changes (`configChanged` / `faceChanged` in `agentForm.ts`); a face-only save skips the restart and its confirmation. The store's `setProfile` was removed.
- [X] T030 [US1] Stop the form carrying the picture: remove `avatarUrl` from the save body in `webui/app/lib/agentForm.ts` (`toInput`) and update `webui/app/lib/agentForm.test.ts`, so a form save never overwrites a picture changed through the profile.

**Checkpoint**: US1 works alone: change color and style in Config, see the rail change, nothing restarts.

---

## Phase 4: User Story 2 - Reroll the pattern (Priority: P1)

**Goal**: Reroll gives another pattern, which persists, and "use agent ID" brings the original back.

**Independent Test**: quickstart §6 (Reroll rows): three rerolls differ, the last survives a reload, "use agent ID" restores the original.

- [X] T031 [P] [US2] Service tests for the seed in `crates/vizier-core/src/service/agents.rs`: a seed of 1 to 64 characters is stored trimmed; an empty or all-space seed and a 65-character seed are refused with `invalid`; sending no seed clears it.
- [X] T032 [US2] Validate and trim `seed` in `update_profile()` (`crates/vizier-core/src/service/agents.rs`).
- [X] T033 [P] [US2] Add `newSeed()` (a short random string) to `design/src/lib/agentFace.ts` with a test that two calls differ.
- [X] T034 [US2] Add the Reroll button and the "From the agent ID / Rerolled · use agent ID" hint under the face in `design/src/components/SigilPicker/SigilPicker.tsx`, and extend its stories. Reroll never produces the seed already shown.
- [X] T035 [US2] Wire Reroll and "use agent ID" to `setProfile` in `webui/app/routes/agent-config.tsx` (seed set, or seed removed).
- [X] T036 [US2] Make sure every generated style, not only Sigil, draws from the seed (`design/src/brand/Sigil/Sigil.tsx`), with a test that two seeds give two different faces in each style.

---

## Phase 5: User Story 3 - Choose a profile while creating an agent (Priority: P1)

**Goal**: the New agent dialog's Identity step has the Profile card, the Preview card shows the face live, and Create saves it.

**Independent Test**: quickstart §5.

- [X] T037 [P] [US3] Test in `crates/vizier-core/src/service/agents.rs`: `create` with a `profile` stores it; without one, stores none.
- [X] T038 [US3] Add `profile: Option<AgentProfile>` (serde default) to `CreateAgentRequest` and set it in `into_config` (`crates/vizier-core/src/service/agents.rs`); regenerate the WebUI types (T015's command); extend the creation vector in `crates/vizier-http/tests/conformance/groups/agents.rs` and re-record.
- [X] T039 [P] [US3] Create `design/src/components/ProfileCard/ProfileCard.tsx`: the Card with the Profile header (title, "Its face in the rail and in chat.", the pattern hint and Reroll on the right), the style tiles and the color swatches, and the face itself shown only where the Preview card is hidden. Reuse `StyleTiles` and `ColorSwatches`. Story with both widths. Export from `design/src/index.ts`.
- [X] T040 [P] [US3] Update `design/src/components/AgentPreviewCard/AgentPreviewCard.tsx` to take the profile (so the preview draws it) and replace the note with "The pattern follows the agent ID until you reroll. You can change the whole profile later in Config, and nothing restarts."; update its stories.
- [X] T041 [US3] In `webui/app/lib/agentForm.ts` add `profile` to the creation form, a `randomColor()` chosen each time the form is emptied, and include it in `toInput`; tests in `webui/app/lib/agentForm.test.ts` (the color is one of the eight; two empties may differ; cancel leaves nothing).
- [X] T042 [US3] In `webui/app/screens/agents/NewAgentDialog.tsx` add the ProfileCard under Identity, pass the profile and the live agent id to the Preview card, make the Agent ID follow the name as today, stop the face following it once a seed is set, add the "Profile" row ("Green sigil") to the Review step, and send the profile on Create. Name and Agent ID sit side by side as in Config so the card fits without scrolling at 800 px tall.
- [ ] T043 [US3] Check the dialog at 375 px: the Profile card shows the face; at 1280 px the Preview card shows it.

---

## Phase 6: User Story 4 - Existing agents and pictures do not change (Priority: P2)

**Goal**: nothing looks different after the upgrade; the picture is still a choice, and removing it brings the generated face back.

**Independent Test**: quickstart §1 and §6 (Picture rows).

- [X] T044 [P] [US4] Test in `crates/vizier-core/src/service/agents.rs`: an agent stored by the previous version (a config JSON with no `profile`) loads, lists and details with no `profile`, and saving it unchanged writes none.
- [X] T045 [P] [US4] Add the Picture tile to `StyleTiles` (dashed, last) and the picture state to `SigilPicker`: while a picture is set it is drawn, Color and Reroll are dimmed and inert, and choosing any style clears the picture; stories.
- [X] T046 [US4] In `webui/app/routes/agent-config.tsx` route Picture through `setProfile` (the file picker, the existing `ImageCropper`, `uploadFile`, then `avatar_url`), and choosing a style sends an empty `avatar_url`. The profile underneath is kept, so removing the picture restores it.
- [X] T047 [US4] Make the picture win in `design/src/brand/Sigil/Sigil.tsx` and in `design/src/components/AgentPreviewCard/AgentPreviewCard.tsx` while keeping the profile underneath; extend `Sigil.test.tsx`.

---

## Phase 7: User Story 5 - Color follows each viewer's theme (Priority: P2)

**Goal**: every bundled scheme, in light and dark, gives all eight colors a shade the dots can be read on.

**Independent Test**: quickstart §7 (first rows): the contrast test passes for every preset.

- [X] T048 [US5] Add `webui/app/lib/themes/agentColors.test.ts`: for every preset in `webui/app/lib/themes/presets.ts`, light and dark, resolve the eight slots and assert `dotColor` reaches 3:1 against each (SC-004). Run it and list the failing slots.
- [X] T049 [US5] State the eight agent colors in `webui/app/lib/themes/presets.ts` for the presets whose published palette has them (Catppuccin, Gruvbox, Solarized, Nord, Tokyo Night, Dracula and the rest where the source lists the accents), and tune the slots T048 reports as failing until it passes. Keep each scheme recognisably its own.
- [X] T050 [P] [US5] Make a custom or imported scheme always yield all eight slots: confirm `webui/app/lib/themes/customs.ts` and `file.ts` go through `derive.ts`, and add a case to `webui/app/lib/themes/file.test.ts` for a scheme that supplies none (FR-007).
- [X] T051 [P] [US5] Make `design/src/lib/useSchemeColors.ts` re-render faces on a theme or light/dark switch (an agent keeps its slot, only the shade changes); a test with a stubbed document style.
- [ ] T052 [US5] Check by eye in the built-in browser: Yellow in the default theme, Catppuccin and Gruvbox, light and dark, against the mockup's matrix.

---

## Phase 8: User Story 6 - Readable at every size, and when live (Priority: P3)

**Goal**: the live signal and the smallest faces hold up on every color.

**Independent Test**: quickstart §7 (live and size rows).

- [X] T053 [P] [US6] Give the live signal on a colored sigil a ring in the dot color in `design/src/brand/Sigil/Sigil.tsx`, and a story showing a live agent in every color at every size.
- [X] T054 [P] [US6] Check each style at 14 px and 22 px and, where one reads as a smudge, drop it from the choices at those sizes (the face then falls back to Sigil in that color) or adjust its tones; record the result in the Sigil story.
- [X] T055 [P] [US6] Keyboard and screen reader pass on the controls in `design/src/components/SigilPicker/` (one tab stop per group, arrows move, every option and the chosen color named) and honor `prefers-reduced-motion` for the face change; component tests.

---

## Phase 9: Polish and cross-cutting

- [X] T056 [P] Update `docs/architecture/webui.md` (the eight agent roles, `useAgentColors`, the `SigilProfiles` context, the rule that a face is drawn only from `Sigil`) and `docs/architecture/agents.md` (the profile endpoint saves directly and never rebuilds; `update()` keeps the stored profile and picture).
- [X] T057 [P] Add a short user page under `docs/src/` on choosing an agent's face (style, color, reroll, picture, "applies at once") and link it from the agents docs.
- [ ] T058 Run `cargo clippy --workspace --all-targets` (root, Linux or WSL) and in `app/` for zero warnings, and `cargo test --workspace`.
- [ ] T059 Run `just web-check` (typecheck, token lint with no new findings, vitest for `design/` and `webui/`).
- [ ] T060 Run the dummyplug end-to-end script in [quickstart.md](quickstart.md) against a running binary (`just run` with `dev.vizier.yaml`) and the desktop app (`just app-dev`) for the dispatcher path; tick each row.
- [ ] T061 Confirm no spec ids appear in new code comments, and that nothing was added that belongs in #82 (no compatibility code).

---

## Dependencies and order

- **Setup (T001-T002)** then **Foundational (T003-T016)**; nothing in a story phase starts before the checkpoint.
- Inside Foundational: T003 before T004 and T005; T007 before T008 and T009; T010 before T012; T011 before T012; T012 before T013 and T014; T015 after T005 (the summary and detail types are enough; the write route comes in US1 and the types are regenerated again then); T016 after T015.
- **US1** needs Foundational. **US2** needs US1 (it extends the picker and `update_profile`). **US3** needs Foundational and the shared `StyleTiles`/`ColorSwatches` from US1 (T027); its backend half (T037-T038) can start right after Foundational. **US4** needs US1's picker. **US5** needs only Foundational and can run in parallel with US1 to US4. **US6** needs US1.
- Polish after everything it documents.

## Parallel opportunities

- Foundational: T003 ∥ T007 ∥ T009 ∥ T010 start together; T006 ∥ T013 ∥ T014 once their code exists.
- US1: the five test tasks T017-T021 are in different files and run together; T025 ∥ T027.
- US3's backend (T037-T038) ∥ its design work (T039, T040).
- US5 (T048-T052) ∥ US1 to US4.
- Polish: T056 ∥ T057.

## Implementation strategy

1. **MVP = Setup, Foundational and US1.** That is the feature a person can use: pick a style and a color in Config, applied at once. Stop and run quickstart §1, §2, §3 and the first rows of §6 before going on.
2. Add **US2** (Reroll) and **US3** (creation), both P1; they are small once the picker exists.
3. Add **US4** (picture and no-change guarantee) and **US5** (every scheme passes 3:1) before shipping: US4 protects existing agents and US5 is a success criterion.
4. **US6** and Polish last. Ship as one pull request titled `feat(agents): choose an agent's style, color and pattern`.
