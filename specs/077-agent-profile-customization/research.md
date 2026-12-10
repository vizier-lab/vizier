# Research: Agent Profile Customization

Each entry is a decision, why, and what was rejected. The facts about today's code were read from the repository on 2026-12-11.

## R1. Where the profile is stored

**Decision**: one optional field, `profile`, on `AgentConfig` (`schema/agent.rs`), serialized only when set (`#[serde(default, skip_serializing_if = "Option::is_none")]`), holding `style`, `color` and `seed`, each optional.

**Rationale**: the config is a JSON document behind `AgentStorage::update_agent` on both backends, and `shared_to` and `avatar_url` already live there the same way. A defaulted field needs no SQLite change and no ordered PostgreSQL migration. An agent with no `profile` reads as "Sigil, Plain, pattern from id", which is exactly today's look, so there is nothing to backfill and SC-002 holds by construction.

**Rejected**: a separate table (a join on every agent list for three small values); folding the three values into `avatar_url` (it is a file reference, and overloading it would break every reader of it); a client-side-only setting (the profile must be the same for everyone who sees the agent, FR-014).

## R2. Applying a change without a rebuild

**Decision**: a dedicated service call, `service::agents::update_profile`, that loads the config, checks `AgentAction::EditConfig`, replaces the profile (and the picture, see R3) and calls `storage.update_agent` directly. It does not call `deps.agents.update`, which is what rebuilds an agent and stops its turns.

**Rationale**: `update_sharing` is the precedent in the same file: it edits the stored config and writes it without going through the agent host, and sharing changes never restart an agent. The agent host holds no profile (nothing in the agent loop reads it), so there is nothing for a running agent to pick up. Authorization stays in core (the route is a thin caller), so the desktop dispatcher, which drives the same router, gets it for free.

**The one trap**: the Config form saves through `update()`, which rebuilds the stored config from the request body and copies back only `owner_id` and `shared_to`. Without a change, a form save would erase the profile. So `update()` also keeps the stored `profile`, and keeps the stored `avatar_url` when the body omits it (see R3). A test pins both.

**Rejected**: putting the profile in the form's save (every color click would rebuild the agent and stop its turns, which is the thing we must avoid); a new `AgentsClient` operation (the seam is for work that must reach a running agent, and this does not).

## R3. The uploaded picture

**Decision**: the picture stays `avatar_url`. It is written by the same endpoint as the rest of the profile (the request carries `avatar_url` beside `style`, `color` and `seed`), so choosing Picture applies at once like the other tiles. `update()` keeps the stored `avatar_url` when the body omits it. The WebUI form stops carrying the picture.

**Rationale**: the spec makes the picture one of the styles, and a tile that needed Save (and a rebuild) beside tiles that apply at once would be the inconsistency the whole design avoids. Keeping the field name means every existing reader (list summaries, notifications, `agent_detail`) is untouched and no compatibility shim is added. REST clients that send `avatar_url` on create still work; on update, omitting it now keeps the current picture instead of clearing it, and clearing goes through the profile endpoint (an empty `avatar_url`).

**Rejected**: moving the picture into the profile (a second home for the same file reference, plus a fallback to the old field, which is compatibility code to track in #82); leaving the picture in the form (the inconsistency above).

## R4. How a slot becomes a shade in every scheme

**Decision**: eight new theme roles, `agent/red` to `agent/magenta`, bound to `--vz-agent-*` tokens. They sit beside `hue/1` to `hue/5` and do not replace them. Resolution is in the same place every other color is:

- **Default theme**: `tokens.css` gets real values for both modes (the first colors in an otherwise monochrome UI, but only an agent whose owner picked one shows them; Plain stays ink on ground). They are tuned so light dots reach 3:1 on all eight.
- **Bundled schemes**: `derive.ts` derives the eight from the scheme's own accent and background, as it already derives `hue/1` to `hue/5`, at a lightness that reads on the scheme's ground. A preset that publishes a fitting palette (Catppuccin, Gruvbox, Solarized and the like, whose base16 accents are exactly these eight) states them in `presets.ts`, which wins over derivation.
- **Custom and imported schemes**: derived the same way, so a user's own scheme never has a missing slot (FR-007).

A hook, `useAgentColors()`, returns the eight as hex, next to `useSchemeHues`. It shares the existing single observer on the document's style and theme attribute, and reads the computed values when no scheme painted them, so the default theme works without a painted override.

**Dot color**: the theme's lightest of (ground, ink), flipping to the darkest when the lightest has under 3:1 against the chosen color. Computed from the resolved hex at draw time, so it needs no token. The contrast function already exists (`themes/contrast.ts`, `color.ts`).

**Check**: a vitest walks every preset in light and dark, all eight slots, and asserts the dots reach 3:1 (SC-004). The mockup showed a few mid-tones that fail either way (Latte orange, Solarized yellow and green); the test is what forces those slots to be tuned in `presets.ts` rather than shipped under the bar.

**Rejected**: reusing `hue/1` to `hue/5` (five slots, and in the default theme they are the faint grey by design); a fixed hex per slot with no theme (the requirement is that the color follows the theme); storing a hex on the agent (it would not follow the theme and could not be tuned).

## R5. How call sites get the profile

**Decision**: `Sigil` keeps its props and gains an optional `profile`. When it is not given, `Sigil` reads it from a context, `SigilProfiles`, keyed by `agentId`; the WebUI shell fills the context from the agents store. An agent absent from the context draws Plain from its id, which is today's behavior.

**Rationale**: 18 call sites in `design/` and 8 in `webui/` pass only an `agentId` (and sometimes `image`). Adding a prop to each, and to the components between them and their data, is a large diff with the same bug available at every site (one forgotten site draws the old face). One lookup is one place. The explicit prop still wins, which stories, the preview card (the agent does not exist yet) and the picker (showing unsaved choices) all need.

**Rejected**: threading `profile` through every component (above); a global singleton store inside `design/` (design components take data in, they do not own app state; the context keeps `design/` free of the WebUI's stores).

## R6. The sigil's rule must not move

**Decision**: `sigilCells.ts` is not edited. The pattern's input becomes `profile.seed ?? agentId`. An agent with no seed hashes its id exactly as before, so the 8×8 grid and every existing sigil are byte-for-byte what they are today.

**Rationale**: the file's own header says changing the rule changes every agent's sigil. A test pins the cells of a handful of known ids so a refactor cannot move them (SC-002).

**Other styles** take the same `seed ?? agentId` as the name they hash. They are drawn by `boring-avatars` as rounded squares from a five-tone palette made from the one chosen color (tints toward the theme's lightest, shades toward its darkest), as in the mockup; Plain uses a grey ramp from ink.

## R7. The seed

**Decision**: the client makes a short random string on Reroll and sends it; the server stores it as given after checking it is non-empty and at most 64 characters (otherwise `invalid`). "Use agent ID" sends no seed.

**Rationale**: the seed only has to differ from the last one and be stable once stored. Generating it on the server would cost a round trip per click in the preview, and the creation dialog needs one before the agent exists. Every generated style hashes it as a name, so any string works.

**Rejected**: a numeric counter (two people rerolling at once would collide); server-side generation (above).

## R8. Live update for other open clients

**Decision**: out of scope. A client that changes the profile updates its own store at once; other open tabs and people see it on their next agents refresh. The spec's edge case says last change wins and is seen on the next load.

**Rationale**: there is no per-agent change event in the agents store to reuse, and a profile change is rare. A push channel for it would be new infrastructure for no stated requirement.

## R9. A new agent's random color

**Decision**: the dialog picks the color when it opens, from the eight slots, and sends it with Create. Nothing is stored before Create, so cancelling leaves no trace.

**Rationale**: spec FR-020. It is client-side only; the server stores what it is sent and does not choose.

## R10. Documentation and generated artifacts

- `webui/openapi.json` and `app/api/schema.d.ts` are regenerated (`gen:api`) after the routes change; `vizier-http`'s conformance baselines are re-recorded for the added response field.
- `docs/architecture/webui.md` (themes: the eight roles, the context) and `agents.md` (the endpoint that never rebuilds) are updated in the same change; `docs/src` gains a short page on choosing an agent's face.
- No compatibility code is added, so nothing is added to #82.
