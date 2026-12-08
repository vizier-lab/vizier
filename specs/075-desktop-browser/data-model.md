# Data Model: Desktop Browser

The feature adds no table. Persistent state reuses what exists: agent config, `client_tool_call` (outcome + state), `session_file` and the blob store. The rest lives in the desktop app's memory or its workspace folder.

## Persisted

### The Web browser addon: an integration

An `Integration` of kind `web_browser`, family `addon`, on one agent. It has no settings. The kind is registered by the desktop app alone.

| State | The desktop window |
|---|---|
| Present and `enabled` | Declares the `browser` tools for this agent |
| Present, switched off | Declares nothing; sign-ins are kept |
| Absent | Declares nothing; the agent's sign-ins are removed |

The kind's id is not `browser`, because addon ids are reserved tool category names and the client tools use that category.

### Client tool file (on a client tool result)

There is no new record: the files become `SessionFileRecord`s through the existing tool-attachment path.

| Field | Source | Notes |
|---|---|---|
| `file_id` | the client's upload (`POST /files/upload`) | Must be an existing upload: not an artifact, not already a file of this conversation (FR-035) |
| `see` | the result's file entry | `true`: the agent receives the image in its next step (FR-034) |
| `SessionFileRecord.sender` | the agent id | The file is the agent's, produced in that call (FR-033) |
| `SessionFileRecord.filename` | the upload's filename, numbered on a clash (`add_session_file`) | Reported to the agent in `session_files_added` |

Validation: at most 10 entries per result (FR-036). Each must exist as an upload, within the upload size limit.

### Browser call record (`client_tool_call`)

Every browser tool call is an ordinary client tool call. The browser card is built from them.

| Part | Holds |
|---|---|
| `arguments` | the tool's input (`contracts/browser-tools.md`) |
| `outcome.result` | the tool's result. Every result carries `page: { url, title, tab }` and `changed`. `open`/`go` and navigating `act` calls also carry the page picture's file name (`picture`). |
| `state` (only `ask_person`) | the hand-off: `{ handoff: "waiting" \| "driving" \| "handed_back" \| "declined" \| "closed", reason, need, at }` |

### Page record (derived, not stored separately)

The closed card's list (FR-030). It is derived from a turn's browser calls, in call order, keeping one entry per distinct navigation:

| Field | From |
|---|---|
| `title`, `url` | `outcome.result.page` |
| `at` | the call's timestamp |
| `picture` | `outcome.result.picture`, the name of a conversation file |

Pictures are conversation files, so they go away with the conversation or when the person clears its files. The card then shows the entry without a picture.

## In the desktop app (memory)

### Browser

| Field | Notes |
|---|---|
| `key` | `(agent_id, topic_id)`: one per conversation (FR-020) |
| `agent_id` | chooses the profile folder |
| `tabs` | ordered list of `Tab`, with one current |
| `state` | see transitions below |
| `last_used` | reset by any tool call, take over, hand back, or a watch frame request with activity |
| `refs_epoch` | bumped on each `read` and each navigation; refs from an older epoch are refused (`stale_ref`) |
| `downloads` | finished downloads not yet reported |

### Tab

| Field | Notes |
|---|---|
| `id` | short id (`t1`, `t2`, …) shown to the agent |
| `window_label` | `browser-<n>`: hidden window, no capability |
| `url`, `title` | last known |

### State transitions

```text
          open (first tool call)
 (none) ───────────────────────────▶ working
 working ──ask_person──────────────▶ waiting        (turn ends)
 waiting ──Take over──────────────▶ driving         (window shown)
 working ──Take over──────────────▶ driving         (turn stopped)
 driving ──Hand back / message────▶ working         (window hidden; client_event or the message starts the turn)
 waiting ──Decline────────────────▶ idle            (client_event "declined")
 working ──turn ends──────────────▶ idle
 idle    ──tool call──────────────▶ working
 idle    ──10 min unused──────────▶ closed
 any     ──close tool / Close / evicted at cap / app quits / Forget sign-ins──▶ closed
```

`closed` drops the Browser. The next tool call in that conversation opens a fresh one, with the same agent profile, so it is still signed in.

### Limits

| Limit | Value | Spec |
|---|---|---|
| Open browsers | 4; the least recently used idle one is evicted, otherwise `limit_reached` | FR-021 |
| Idle close | 10 minutes | FR-020 |
| Tabs per browser | 8; opening another is refused with `too_many_tabs` | (default) |
| Wait timeout | 1–20 s, default 10 s | FR-009 |
| Live frame interval | 150 ms while changing, 1 s otherwise | FR-024 |

## In the workspace (files)

| Path | Holds | Removed by |
|---|---|---|
| `.runtime/browser/<agent_id>/` | the agent's webview profile: cookies, storage, cache | Forget sign-ins; a startup sweep of agents that no longer exist; an inbox agent-deleted event |
| `.runtime/browser-downloads/<topic>/` | downloads waiting to be uploaded | deleted after upload, and swept at startup |
