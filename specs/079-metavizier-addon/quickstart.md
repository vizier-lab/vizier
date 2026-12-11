# Quickstart: verify 079 end to end

## Setup

- **Agents**: `steward` (offline `dummyplug`, owned by alice, Metavizier installed), `research` and `ledger` (dummyplug, owned by alice), `bobs` (owned by bob).
- **People**: alice and bob (roles with `metavizier`, `agents:create`, `agents:integrations`); carol (the same plus `agents:manage_all`); dave (no `metavizier`). `steward` is shared with bob and dave (Chat).
- **Driving the steps**: send `tools`, then the tool's name, then the JSON request; the reply echoes the result (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`). `name {…}` below means that exchange, in the named person's own conversation with `steward`.
- **Runs**: (T) = `cargo test -p vizier-core metavizier`, `cargo test -p vizier-core --test dummyplug_e2e metavizier`, `cargo test -p vizier-http --test metavizier`. (W) = `just web-check`. (UI) = `just run`, at 1280 px and 375 px, light and dark.

## 1. Create (Story 1)

| Step | Do | Expect |
|---|---|---|
| (T) | alice: `metavizier_create_agent {"agent_id":"helper","name":"Helper","provider":"dummyplug","model":"…"}` | created; stored `owner_id` is alice; `helper` answers a message |
| (T) | the same without `agents:create` on her role | refused, names `agents:create`; nothing stored |
| (T) | a model that is not offered | refused before any build; nothing stored |

## 2. List and change (Story 2)

| Step | Do | Expect |
|---|---|---|
| (T) | alice, then bob: `metavizier_list_agents {}` | alice sees hers, not `bobs`; bob sees `bobs` (can edit) and `steward` (cannot) |
| (T) | alice: `metavizier_update_agent {"agent_id":"research","changes":{"description":"x"}}` on an agent with non-default memory limits, sharing and a face | only `description` differs in the stored config |
| (T) | bob on `research`; alice on `bobs` | both "no agent"; the same text as an id that does not exist |
| (T) | alice on `steward` itself | refused |
| (T) | change to a config that cannot start | refused; `research` still answers on the old config |
| (T) | `metavizier_get_agent` on an agent with secrets and a legacy shell env | no secret value in the reply |

## 3. Never spreads (Story 3)

| Step | Do | Expect |
|---|---|---|
| (T) | carol: `metavizier_add_integration {"agent_id":"research","kind":"metavizier","name":"Metavizier"}` | refused; no integration stored |
| (T) | give `research` the addon self-management grant; on it: `create_integration {"kind":"metavizier",…}`, and `update_integration` to turn on a disabled one | both refused; removing its own works |
| (T) | dave: any metavizier tool | refused, names `metavizier` |
| (T) | a scheduled run, a trigger run, a subagent, a consultation, a detached script and its delivery turn, an app page's message | each refused: nobody asking; a dream is not offered the tools |
| (T) | an unlinked Telegram sender; then linked to alice | refused with `/connect`; then works |
| (T) | alice's turn runs `slow`; bob's message is read mid-turn; then a metavizier call | refused: several people |
| (T) | a scoped API key | refused |
| (T) | a WebSocket frame from dave with `"sender":{"user_id":"alice"}` and `"user":"alice"` | treated as dave |

## 4. Delete (Story 2)

| Step | Do | Expect |
|---|---|---|
| (T) | alice: `metavizier_request_deletion {"agent_ids":["helper"]}` | the turn ends with Vizier's question naming Helper; `helper` still exists |
| (T) | `metavizier_confirm_deletion` before answering; after "Keep"; after bob answers in a shared group; in a later turn than the answer | nothing deleted each time |
| (T) | an ordinary `ask_question` answered yes, its id passed to `metavizier_confirm_deletion` | refused |
| (T) | alice answers Delete, then `metavizier_confirm_deletion` | `helper` is gone |

## 5. Integrations (Story 4)

| Step | Do | Expect |
|---|---|---|
| (T) | alice: add `brave_search` to `research` with a key; list; turn off; remove | works with no restart; the key is masked |
| (T) | a role without `agents:integrations`; a role without `agents:shell` adding `shell` | refused, naming the permission |
| (T) | `HTTP POST /agents/research/integrations` with `shell` as someone without `agents:shell` | `403` (new); turning an existing one off is `200` |

## 6. Taking it back (Story 5)

| Step | Do | Expect |
|---|---|---|
| (T) | during one turn, remove `metavizier` from alice's role between two calls; again with the addon turned off | the second call is refused; no restart |
| (UI) | Addons page as alice, dave's role, and a manager without the permission | offered with the warning; not offered; installed one can be turned off and removed only |

## 7. The record (Story 6)

| Step | Do | Expect |
|---|---|---|
| (T) | `HTTP GET /agent-changes` as alice after the steps above | every change, newest first, with who and which agent; names only; `helper` marked as gone |
| (T) | carol changes `research` through `steward` | alice is notified; carol is not; alice changing her own is silent |
| (T) | carol deletes `ledger` | alice still sees the row and the notification |
| (T) | as dave | an empty list |
| (T) | a tool timeout shorter than the build | the change finishes and its row exists |
| (UI) | Settings › Agent changes, filter, empty state, notification link | as in the mockup |

## 8. Alone

`cargo test -p vizier-core --no-default-features --features addon-metavizier`, the storage tests on PostgreSQL, clippy in both workspaces, and `just app-test`.

**Needs a real model** (SC-001): ask a live agent in plain words for a new agent and talk to it, in under two minutes.
