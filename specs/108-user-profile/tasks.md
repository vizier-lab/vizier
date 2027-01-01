# Tasks: User Profile

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: included where the spec promises privacy, sameness or speed, and for the constitution's dummyplug gate.

**Format**: `[ID] [P?] [Story?] Description`. `[P]`: different files, nothing unfinished needed first.

Each commit that changes a REST operation or type also carries its proto, `field-numbers.lock`, gRPC handler, `crates/vizier-http/api.lock.json` (`just api-lock`) and `webui/app/api/schema.d.ts` (`just openapi`). Comments in code never cite task or spec ids.

## Phase 1: Setup

- [X] T001 Rebase the branch on `master` once 107 (reactions) has merged; note the API minor in `crates/vizier-http/src/lib.rs` and resolve changes around `crates/vizier-core/src/agents/agent/system_prompt/context.rs`
- [X] T002 [P] Add `@dicebear/core` and `@dicebear/styles` at exactly 11.2.1 to `design/package.json` with both lockfiles (`design/`, `webui/`), and ship their licence text in `webui/public/licenses/dicebear.txt` with a line in `design/README.md`

## Phase 2: Foundational (blocks every story)

- [X] T003 Add `display_name`, `bio`, `notes`, `look`, `photo`, `welcome` to `UserProfile` with `#[serde(default)]`, plus `Look` and `ProfilePatch`, in `crates/vizier-core/src/storage/user.rs`; fix every `UserProfile` literal (`service/profile.rs`, tests). Test: a row stored before this reads with everything empty and `welcome` false
- [X] T004 Add `change_user_profile(user_id, ProfilePatch)` to `UserStorage`, one transaction that reads, patches and writes, in `crates/vizier-core/src/storage/{user,mod}.rs` and `storage/sqlite/user.rs`; delete the `user_profile` row inside `delete_user`. Tests: two patches of different fields both survive; nothing is left after a delete
- [X] T005 Text and face checks in `crates/vizier-core/src/service/profile.rs`: trim, drop control and direction characters, single-line name and bio, limits of 60, 120 and 2,000 characters refused as `too_long`, form of a `Look` refused as `bad_look`; `update` uses `change_user_profile` and is all or nothing. Unit tests for each rule
- [X] T006 Public person in new `crates/vizier-core/src/service/people.rs` (registered in `service/mod.rs`): `Person` and `by_ids` (at most 100, unknown left out). Test: serialized output holds no notes, aliases, linked accounts or `welcome`
- [X] T007 Add `InboxEvent::PersonChanged { user_id }` in `crates/vizier-core/src/transport/mod.rs` and the `person_changed` frame to everyone in `crates/vizier-core/src/service/inbox.rs`; publish it after a name, bio or avatar change (not notes alone) in `service/profile.rs` and after a delete in `service/users.rs`. Test in `crates/vizier-http/tests/inbox_stream.rs`
- [X] T008 REST for T005 and T006: extend `/auth/users/me`, `/auth/users/me/profile` and `/auth/users` in `crates/vizier-http/src/api/v1/auth.rs`, add `GET /people` in new `api/v1/people.rs` with its route in `api/v1/mod.rs` and the OpenAPI list; raise the API minor; regenerate the proto and serve it in `crates/vizier-grpc/src/services/{auth,people}.rs`; refresh the lock and `schema.d.ts`
- [X] T009 [P] Face drawing in new `design/src/lib/face.ts` from the mockup's `face.ts`: parts, colors, `HELD`, `defaultLook(id)`, `shuffledLook`, `drawFace(look, { wide })`, unknown part falls back to the account's default. `face.test.ts`: fixed default parts for ten ids, fixed drawings for five faces, no network access
- [X] T010 Add `look` to `design/src/components/Avatar/Avatar.tsx`: photo first, drawn face if it is missing or fails to load, today's drawing without `look`; stories for each

**Checkpoint**: profiles can be stored, read and drawn.

## Phase 3: User Story 1, a name and a face of my own (P1)

**Goal**: set a name, bio and avatar; everyone sees them everywhere.

**Independent test**: quickstart "Name and face".

- [X] T011 [US1] Photo in `crates/vizier-core/src/service/profile.rs`: take `photo_upload` only from its recorded owner, at most 2 MB, real PNG, JPEG or WebP, square, 64 to 1,024 px checked before decoding; store a re-encoded new file, point the profile at it, then delete the previous photo and the raw upload unless a conversation uses it. `avatar: "drawn"` drops the photo and keeps the look. Tests: each refusal leaves the avatar as it was, no metadata survives, another person's upload answers `photo_not_found`
- [X] T012 [US1] Let any signed-in person read a file that is a profile photo: `upload_access` in `crates/vizier-core/src/storage/sqlite/upload.rs` and `may_read` in `service/files.rs`; count profiles as a use in `storage/sqlite/cleanup.rs`; delete the photo file with the account in `service/users.rs`. Tests in `crates/vizier-http/tests/file_access.rs`, including no access when signed out, and one for Cleanup
- [X] T013 [US1] Carry the photo fields through `crates/vizier-http/src/api/v1/auth.rs` with the codes of `contracts/rest-api.md`, and the proto and handler with them
- [X] T014 [P] [US1] `design/src/components/PersonPortrait/`: the card with face, name in text color, @username, role and bio, agent row optional; stories full, bare, long text, both themes
- [X] T015 [P] [US1] `design/src/components/ShuffleFace/` (large face, Shuffle, undo, Customize) and `design/src/components/AvatarEditor/` (a `Dialog` with Drawn and Photo, part tabs, swatches, `ImageCropper`, phone layout), with stories and a test that Cancel, Escape and an outside press change nothing
- [X] T016 [P] [US1] `webui/app/api/endpoints/people.ts` and new `webui/app/stores/people.ts`: requests made together become one of up to 100 ids, kept until `person_changed`, `resync` or a new `hello`; handle the frame in `webui/app/lib/inboxFrames.ts` and `webui/app/stores/notifications.ts`. Tests for batching and refresh
- [X] T017 [US1] New `webui/app/screens/shared/PersonFace.tsx` giving face and name from the store, or plain text and face without an account (needs T010, T016)
- [X] T018 [US1] Rebuild `webui/app/routes/settings-profile.tsx` as `#u1`: Name, Username, Other names and Bio; live card column with Change avatar; small face with pencil when narrow; connected accounts and password kept; `?avatar` opens the editor; saving updates `webui/app/stores/session.ts` and the people store at once
- [X] T019 [US1] Name and face in chat: `design/src/components/UserMessage/UserMessage.tsx` takes the person, `webui/app/screens/chat/MessageList.tsx` matches `sender.user_id` (documented in the OpenAPI, and typed in `webui/app/api/frames.ts`), never the username; unlinked senders stay as today; "You" stays. Tests for a reused username and a message with no account id
- [X] T020 [P] [US1] Name and face in the rail and phone menu: `design/src/components/UserMenu/UserMenu.tsx`, `webui/app/screens/shell/{ShellRail,MobileNavDrawer}.tsx`, keeping accounts and badges
- [X] T021 [P] [US1] Users page: `webui/app/routes/settings-users.tsx` shows face, name and @username, and filters by either
- [X] T022 [US1] Find people by display name: `search_people` in `crates/vizier-core/src/storage/sqlite/share.rs` and `service/shares.rs`, results with name and face in the API and proto. Test: prefix match, wildcards literal
- [X] T023 [US1] People in sharing and ownership: `design/src/components/ShareList/`, `webui/app/screens/chat/ShareDialog.tsx`, `webui/app/routes/agent-config.tsx`, `webui/app/screens/shared/LivePortrait.tsx` and `webui/app/routes/agent-details.tsx` (owner), `webui/app/routes/connect.tsx` (needs T017, T022)

**Checkpoint**: story 1 works alone.

## Phase 4: User Story 2, agents know me (P1)

**Goal**: an agent gets the name, bio and notes of the one person it is answering.

**Independent test**: quickstart "What agents are told".

- [X] T024 [US2] New `crates/vizier-core/src/agents/agent/system_prompt/person.rs`: the `## Who is writing` text of `contracts/agent-context.md` with JSON-string values, a version without notes, and an exhaustive match on `VizierRequestContent` for who counts (not limited, no app origin, known sender). Unit tests: every row of the contract's table, and text that tries to close its quotes
- [X] T025 [US2] Put the section after `## Client Context` in `system_prompt/context.rs`, built once at the start of a turn in `crates/vizier-core/src/agents/agent/mod.rs`; a different person's joined message adds only their name and bio. A failed read logs without content and leaves the section out
- [X] T026 [P] [US2] Owner's name and bio, never notes, in `crates/vizier-core/src/agents/agent/system_prompt/user.rs`, with a test
- [X] T027 [US2] "For agents" section in `webui/app/routes/settings-profile.tsx` with the approved helper text, groups included (after T018)
- [X] T028 [US2] End to end in `crates/vizier-core/tests/dummyplug_e2e.rs`, using `context`: own notes arrive, the owner's never reach a visitor, an edit counts at once, a scheduled run has none, two people in one turn leave only the starter's notes, and stored history has none

**Checkpoint**: stories 1 and 2 are the first release worth having.

## Phase 5: User Story 3, a card that says who this is (P2)

**Goal**: resting on a person shows their card with the agents you share.

**Independent test**: quickstart "Card".

- [X] T029 [US3] `agents_in_common(viewer, person)` returning ids and names in `crates/vizier-core/src/storage/{agent,mod}.rs` and `storage/sqlite/agent.rs`: owner, `chat` grant, or a role that sees all. Test: equal to `can_view_agent` for both people over every mix of owner, grants and roles
- [X] T030 [US3] The viewer's newest web message per agent in `crates/vizier-core/src/storage/{session,mod}.rs` and `storage/sqlite/session.rs`
- [X] T031 [US3] `card` in `crates/vizier-core/src/service/people.rs`: newest four, then by name, and the total; only those four are loaded. Tests: own card, none in common, nothing differs for agents the viewer may not use, and 1,000 agents with 100,000 messages under 300 ms (if not, add a "last talked" table as in research R7)
- [X] T032 [US3] `GET /people/{user_id}/card` in `crates/vizier-http/src/api/v1/people.rs`, with proto and handler
- [X] T033 [P] [US3] Agent row (four faces, "1 agent", "1,000 agents", none) in `design/src/components/PersonPortrait/`, and `personFor` for `data-person` beside `data-agent` in `design/src/components/AgentPortrait/AgentPortraits.tsx`; story, and tests for swapping between both kinds, touch and keyboard
- [X] T034 [US3] New `webui/app/screens/shared/LivePersonPortrait.tsx` (person at once, agents when they arrive, kept a minute), used in `webui/app/layouts/AppShell.tsx`; mark faces and names with `data-person` in `PersonFace`, messages and the rail face, which is left out while its menu is open

**Checkpoint**: cards work wherever a person is shown.

## Phase 6: User Story 4, "This is you", once (P2)

**Goal**: new accounts choose a face and name once.

**Independent test**: quickstart "New-user step".

- [X] T035 [US4] One helper in `crates/vizier-core/src/service/profile.rs` marks the step as due, called by `service/setup.rs`, `service/users.rs` and `app/src-tauri/src/engine.rs` (`setup_owner`), and not by the old-storage import in `dependencies.rs`; `welcome_done` clears it for good. Tests: the three paths mark it, an existing or imported account never has it
- [X] T036 [US4] New `webui/app/screens/welcome/ThisIsYou.tsx` and `webui/app/routes/welcome.tsx` in `AuthFrame`, as `#n1` and `#pn`; Continue saves, Skip sends only `welcome_done` (needs T015)
- [X] T037 [US4] Send a person whose step is due to `/welcome` and then back to the address they asked for, in `webui/app/layouts/RequireAuth.tsx` and `webui/app/routes.ts`; leave companion windows alone. Tests: once, unanswered comes back, `/connect` links survive

## Phase 7: User Story 5, getting there quickly (P3)

**Goal**: profile and avatar from the rail menu.

**Independent test**: both entries open the right place.

- [X] T038 [US5] "Your profile" and "Change your avatar" in `design/src/components/UserMenu/UserMenu.tsx`, wired in `webui/app/screens/shell/{ShellRail,MobileNavDrawer}.tsx`, as `#m1`; story and test (after T020, T018)

## Phase 8: Polish

- [X] T039 [P] User docs: new `docs/src/configuration/user-profile.md` in `docs/src/SUMMARY.md` (who sees what, notes reach every agent and groups); update `docs/src/configuration/{sharing,channel-identities}.md` and `docs/src/api-integration/rest-api.md` where they describe people
- [X] T040 [P] `docs/feature-map.md`, `docs/architecture/agents.md` (who the context block describes), `docs/architecture/webui.md` (people store and faces), and a short rule in `CLAUDE.md`: notes only through the context section, never the owner block
- [X] T041 Gates, run side by side where they don't share a build folder: `cargo clippy --workspace --all-targets`, `cargo test --workspace` (with `proto_in_sync`, `every_operation_served`, `api_lock`), `just web-check`, `just app-test` and clippy in `app/`; also the card and profile queries against PostgreSQL
- [ ] T042 Walk all of `quickstart.md` on a running binary and the desktop app, both themes and a phone width, and compare each screen with the mockup (done in the browser, light, dark and phone; still to walk: the desktop app)

## Dependencies

```text
Setup ─► Foundational ─┬─► US1 ─┬─► US3 (T034 needs T014, T017)
                       │        ├─► US4 (T036 needs T015)
                       │        └─► US5
                       └─► US2 engine part (T024 to T026, T028) needs nothing from US1
All ─► Polish
```

Within Foundational: T003 → T004 → T005 → T006 → T007 → T008; T009 → T010 can run beside them after T002.

## Parallel examples

- **Foundational**: storage and service (T003 to T008) beside drawing (T009, T010).
- **US1**: T014, T015 and T016 together, beside the photo work (T011 to T013); then T020 and T021 together after T017.
- **US2**: T024 to T026 beside all of US1's UI.
- **US3**: T029 to T032 beside T033.

## Implementation strategy

1. **MVP**: phases 1 to 3. Names and faces everywhere, useful alone.
2. Add US2 before release, so the notes field and its privacy arrive together.
3. Then US3, US4 and US5, each finished and checked alone.
4. Commit after each task or small group, in conventional-commit format.
