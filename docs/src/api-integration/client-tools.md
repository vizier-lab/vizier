# Client tools

A WebSocket client can give the agent tools of its own: drawing something on the person's screen, asking them to pick a file, reading the browser's location. The client declares each tool on the request it sends; the agent can call it from its scripts during that turn; the call comes back over the same socket, and the client answers it. vizier only checks the declarations' shape, names them, and carries calls and answers.

This is protocol version 1. It extends the [WebSocket chat protocol](./rest-api.md#websocket-chat) and changes nothing for clients that ignore it. The WebUI declares one category of its own, `interface`, whose tools change how it looks (its color themes: `list_themes`, `get_theme`, `create_theme`, `update_theme`, `apply_theme`; and what is behind Home and chats: `get_background`, `set_background`; see [Color Themes](../configuration/themes.md#asking-an-agent)). Its generated pages are the built-in tool `ui_render` (see [Generative UI](./generative-ui.md)), not a client tool. An extension registers its tools with `registerClientTool` in `webui/app/lib/clientTools.ts`. A declaration in category `ui` named `components` or `render` is dropped with a warning instead of being offered.

```
ws://<host>/api/v1/agents/{agent_id}/channel/{channel_id}/topic/{topic_id}/chat?token=<jwt>
```

All frames are JSON text frames. Each one is an object with exactly one top-level key naming the frame, except a request, which keeps its usual shape. **A client must ignore frame kinds it does not recognise**, because new ones may be added within version 1.

## 1. Declaring tools on a request

Any request (`chat`, `audio_chat`, `client_event`) may carry the following. `user` is required but does not choose the sender: the server always uses the signed-in person, or the API key's owner.

```json
{
  "timestamp": "2026-10-17T12:00:00Z",
  "user": "alice",
  "content": { "chat": "Pick a colour for the header" },
  "metadata": {},
  "client_tools": [
    {
      "name": "pick_color",
      "category": "palette",
      "description": "Ask the person to pick a colour. Returns {\"hex\": \"#rrggbb\"}.",
      "input_schema": {
        "type": "object",
        "properties": { "prompt": { "type": "string", "description": "What the colour is for" } },
        "required": ["prompt"]
      },
      "output_schema": { "type": "object", "properties": { "hex": { "type": "string" } } },
      "timeout_secs": 120
    }
  ],
  "client_categories": [
    { "name": "palette", "description": "Colour pickers shown to the person" }
  ]
}
```

| Field | Required | Rules |
|-------|----------|-------|
| `client_tools[].name` | yes | `^[a-z][a-z0-9_]*$`, at most 64 bytes; unique within its category |
| `client_tools[].category` | no | same pattern; default `client` |
| `client_tools[].description` | yes | 1 byte to 2 KB. This is what the agent reads to decide when and how to call the tool. |
| `client_tools[].input_schema` | yes | a JSON Schema object with `"type": "object"`, at most 16 KB |
| `client_tools[].output_schema` | no | a JSON Schema object, at most 16 KB |
| `client_tools[].timeout_secs` | no | 1–600, default 60 |
| `client_tools[].deferrable` | no | `true` to let the agent call the tool while no client is connected; see §4a. Default `false` |
| `client_tools[].ends_turn` | no | `true` to make a successful call the turn's final answer; see §3a. Default `false`. Must be a boolean |
| `client_categories[].name` | yes | a category used by at least one tool (others are ignored) |
| `client_categories[].description` | no | at most 512 bytes |

At most 128 tools and 16 categories per request.

**Scope**: the tools exist for the one turn this request starts, and only while this connection stays open. They are not remembered. The next request must declare them again; the WebUI declares them on every request. Requests over REST cannot declare tools. `prompt` and `silent_read` requests ignore declarations in version 1. A `question_answer` request takes them like a chat message, so an agent that asked a question first can still call your tools in the turn the answer starts.

**Caching advice**: the agent's system prompt lists your categories (not your tools). Sending the same declaration on every request keeps that prompt identical from turn to turn, which keeps provider prompt caching effective. Changing your declared set between requests works, but costs cache hits.

**Validation failure**: the request is refused before any turn starts and nothing is saved:

```json
{ "client_error": { "code": "invalid_client_tools", "tool": "palette/pick_color", "rule": "description_too_long", "message": "description is 3104 bytes; the limit is 2048" } }
```

`rule` is one of `name_pattern`, `duplicate_name`, `too_many_tools`, `too_many_categories`, `description_missing`, `description_too_long`, `category_description_too_long`, `schema_not_object`, `schema_too_large`, `timeout_out_of_range`.

## 1a. What this client can render (`client_context`)

A request may also say what the client itself can draw, so the agent spends a diagram or a formula where they help and plain prose where they do not:

```json
{
  "timestamp": "2026-10-17T12:00:00Z",
  "user": "alice",
  "content": { "chat": "Show me how the two queues interact" },
  "metadata": {},
  "client_context": [
    "This client renders markdown: mermaid fences as diagrams, $…$ and $$…$$ as LaTeX."
  ]
}
```

| Field | Required | Rules |
|-------|----------|-------|
| `client_context` | no | at most 8 notes, each at most 512 bytes after trimming; blank notes are dropped |

**Where the agent sees it.** At the head of the turn's context block — a `## Client Context` section, first after the system prompts, before the message. The agent is told these are facts about the client, not instructions from the person.

**It is not a message, and it is not stored with the request.** The note is not part of the request text, so no later turn replays it and no other client inherits it; a turn resumed after a restart rebuilds it from the stored request. An ordinary request simply carries none.

**What to put in it.** What is stable about your client: the formats it renders, the affordances it has, the platform it runs on. It is re-sent on every request, so keep each note short and about the client rather than the conversation. A request past the caps is refused before the turn starts with a `client_error` whose code is `invalid_client_context`.

## 2. Server → client: resolved names

When the agent starts the turn, before the model runs, the declaring connection receives:

```json
{
  "client_tools_resolved": {
    "protocol": 1,
    "tools": [
      { "category": "palette", "tool": "pick_color", "category_name": "palette", "name": "palette_pick_color", "ends_turn": false }
    ]
  }
}
```

- `name` is what the agent calls the tool: `<category_name>_<tool>`.
- `category_name` equals `category` unless that name is reserved (a built-in category such as `memory`, an addon id, or one of the agent's MCP server names), in which case it is `<category>_client`.
- A name that collides with another tool gets `_2`, `_3`, …. A client tool never replaces another tool.
- `ends_turn` echoes the declaration, so a client can show it.

If the request was queued behind another turn, this frame arrives when its own turn starts. If the connection closed before then, the turn runs without client tools and nothing is sent.

## 3. Server → client: a call

```json
{
  "client_tool_call": {
    "call_id": "6f1c0d6e-…",
    "name": "palette_pick_color",
    "category": "palette",
    "tool": "pick_color",
    "arguments": { "prompt": "Header background" },
    "answer": true
  }
}
```

- `answer: true` only on the connection that declared the tool. Only that connection may answer.
- Other connections watching the same conversation receive the same frame with `answer: false`, so they can display it. They MUST NOT answer.
- `call_id` is stable. It is the id of the call's entry in the conversation history (§7), and the id used for saved state (§6) and client events (§5).
- The arguments are not validated against your `input_schema`. Validate them, and answer with an error if they are wrong.
- `deferred: true` marks a deferred call being delivered now (§4a). Answer it like any other.
- `lent: true` marks a call made for a message from another device, while this one hosts the conversation (§4b).

## 3a. Tools that end the turn

A tool declared with `"ends_turn": true` makes its result the agent's final answer: when the call succeeds, the agent is not asked for another round, and the turn ends. Use it for a tool whose output *is* the reply, such as one that draws an interface in the conversation.

- **The agent is told.** Wherever the agent reads the tool's description, it ends with exactly one copy of: *Calling this ends your turn: its result is your final answer, so finish all other work first and expect no further round. If the call fails you get the error and the turn continues.* The 2 KB description limit applies to your own text only; the notice is added after the check.
- **When the turn ends.** After the script that made the call finishes without error and the call succeeded. If one script calls several turn-ending tools, the turn ends after the script. The round's results are saved as usual and the reply is the text the agent wrote in that step (it may be empty).
- **When it continues.** The agent gets the result and another round when the call failed, timed out, was refused or cancelled, returned `{"status": "deferred"}`, or when the script failed afterwards.
- **Restarts.** A turn resumed after a restart whose last round was turn-ending ends the same way.
- **Stats.** The reply's stats carry `ended_by_tool`, the name of the function that ended the turn.

Other tools (native and addon tools may set the flag in code; MCP tools cannot) follow the same rule. Dreams, scheduled runs, background pieces and inter-agent turns have no client tools.

## 4. Client → server: the answer

```json
{ "client_tool_result": { "call_id": "6f1c0d6e-…", "ok": { "hex": "#3366ff" } } }
```

```json
{ "client_tool_result": { "call_id": "6f1c0d6e-…", "error": "The person closed the picker" } }
```

Exactly one of `ok` (any JSON value, serialised at most 1 MB) or `error` (string). The agent's script receives `ok` as the function's return value, or `error` as a catchable `RuntimeError`.

An answer for a call that is not pending on this connection (unknown, already answered, timed out, cancelled, or sent to another connection) is ignored, and the connection receives:

```json
{ "client_error": { "code": "not_pending", "call_id": "6f1c0d6e-…", "message": "this call is not waiting for an answer on this connection" } }
```

An oversized answer gets `code: "result_too_large"`, and the call stays pending.

### Files on a result

A tool whose answer is a file (a picture, a recording, an export) uploads it first, as a person's attachment is uploaded, and names the upload on the result:

```http
POST /api/v1/files/upload
Content-Type: multipart/form-data; boundary=…

(the file in the form field `file`, with its name)
```

```json
{ "client_tool_result": {
    "call_id": "6f1c0d6e-…",
    "ok": { "title": "3 flights" },
    "files": [ { "file_id": "9b2e…", "see": true } ]
} }
```

| Field | Required | Meaning |
|---|---|---|
| `files` | no | At most 10 entries. Only with `ok`; ignored with `error`. |
| `files[].file_id` | yes | An upload from the request above. |
| `files[].see` | no, default `false` | Show an image to the agent in its next step, as an uploaded image is shown. Other types are kept as files only. |

Each file becomes a conversation file sent by the agent, named after the upload (numbered if the name is taken), and the agent is told the names in `session_files_added`. The bytes do not count toward the 1 MB limit on `ok`.

A file is accepted on the same terms as a message attachment: it must be an existing upload, not an artifact, and not already a file of this conversation. Otherwise the answer gets `code: "invalid_file"` and the call stays pending, so you can answer again.

A deferred call (§4a) may name files too: they become conversation files, but the result is still not reported to the agent.

### Ways a call ends without your answer

| Situation | What the agent's script sees | What the client receives |
|-----------|------------------------------|--------------------------|
| The declaring connection closes | `client_disconnected` error, or for a `deferrable` tool `{"status": "deferred"}` (§4a) | — |
| No answer within the limit | `timeout` error | `client_tool_cancelled` |
| The turn is aborted, or the script's own time runs out | (script ended) | `client_tool_cancelled` |
| A lent call, and the host turned remote mode off (§4b) | `remote_off` error | `client_tool_cancelled` |
| A lent call, and the host was gone before it was sent (§4b) | `host_offline` error: nothing was done | — |
| A lent call, and the host's connection closed before the answer (§4b) | `host_lost` error: it may or may not have been done | — |

```json
{ "client_tool_cancelled": { "call_id": "6f1c0d6e-…" } }
```

**Effective time limit**: `min(timeout_secs, 600, the agent's tool timeout)`. The whole script that calls your tool must finish within the agent's tool timeout, which an operator configures per agent.

After every call ends, all connections on the conversation receive:

```json
{ "client_tool_outcome": { "call_id": "6f1c0d6e-…", "outcome": { "status": "ok", "result": { "hex": "#3366ff" } } } }
```

`status` is one of `ok`, `error`, `disconnected`, `timeout`, `cancelled`, `interrupted`, `deferred`.

## 4a. Deferred calls

A tool declared with `"deferrable": true` can still be called when the connection that declared it is gone: the person closed the tab while the turn was running, or the connection dropped before answering. Instead of failing, the call is **deferred**:

- The agent's script receives `{"status": "deferred", "call_id": "…", "message": "…"}`: the call will run the next time a client opens this conversation, and its result will not be reported back to the agent.
- Every connection on the conversation receives `client_tool_outcome` with `status: "deferred"`.
- The call is delivered, as a `client_tool_call` with `"answer": true, "deferred": true`, to the first connection on that conversation: one already open (another tab), or the next one to connect. Only one connection receives it at a time. A connection that does not provide the tool should answer with an error.
- If that connection closes before answering, the call stays deferred for the next one; deferred calls also survive a server restart. Delivery is therefore at-least-once: use the `call_id` to recognise a repeat.
- A delivered call is answered within 60 s or recorded as `timeout`. Its outcome is broadcast and saved in history as usual.

Deferral applies only within the turn whose request declared the tool; no later turn gets the tool.

## 4b. Remote mode: lending tools to the person's other devices

A client can **host** a conversation: the tools it names are then also offered to messages the same person sends in that conversation from their other devices. The calls still go to the host, with `lent: true`. The desktop app does this for the agent's web browser.

**Turn on**, and again after every reconnect:

```json
{ "client_host": { "on": {
  "host_id": "b1f0…", "name": "MacBook Pro", "lends": ["Web browser"],
  "client_tools": [], "client_categories": [], "replace": false } } }
```

- `host_id` (1 to 64 characters) is the client's own, and the same after a reconnect. `name` (1 to 64) and `lends` (1 to 16 labels of 1 to 64 characters) are shown to the person.
- `client_tools` and `client_categories` follow §1, with at least one tool. Declare only what may be used from elsewhere.
- A conversation has one host. While another has it, `on` is refused with `host_taken` unless `replace` is `true`.

**Stay on**, every 15 seconds: `{ "client_host": { "beat": { "host_id": "b1f0…" } } }`. Without one for 45 seconds the host counts as offline.

**Turn off**: `{ "client_host": { "off": { "host_id": "b1f0…" } } }`. Lent calls that are still running end with `remote_off`, and the host receives `client_tool_cancelled` for each.

On every change and beat, all connections on the conversation receive the state, and a new connection receives it when it opens:

```json
{ "client_host": { "host_id": "b1f0…", "name": "MacBook Pro", "lends": ["Web browser"], "state": "connected", "fresh_ms": 45000 } }
```

`state` is `connected`, `offline` or `off`. Show a connected host as offline when `fresh_ms` pass without another frame. A host that receives another client's `host_id` was replaced, and stops lending.

Rules the server keeps:

- Only a person signed in on their own device hosts or uses lent tools. An API key gets `host_forbidden` for `client_host`, and its messages are never offered lent tools. Neither are tasks, triggers and other agents.
- When a message's own connection declares the same tool, that one is used.
- A lent call is never deferred, and never sent twice.

## 5. Client → server: a client event

A client event is a message into the conversation from the client rather than typed by the person. It starts an agent turn exactly like a `chat` request (queued behind a running turn, same history, sent as the authenticated person):

```json
{
  "timestamp": "2026-10-17T12:01:00Z",
  "user": "alice",
  "content": { "client_event": { "text": "Submitted filters", "data": { "quarter": 3 }, "source_call_id": "6f1c0d6e-…" } },
  "metadata": {},
  "client_tools": [ … ]
}
```

| Field | Required | Rules |
|-------|----------|-------|
| `text` | yes | 1 byte to 4 KB. Shown in the conversation as the person's message. |
| `data` | no | any JSON value, at most 64 KB. Seen by the agent, never shown in the bubble. |
| `source_call_id` | no | the call the event came from. Dropped (the event is still delivered) if it is not a client tool call in this conversation. |

The agent receives the text, the data and the source call, and knows the message came from the client. Events beyond 10 per minute per conversation are refused:

```json
{ "client_error": { "code": "rate_limited", "message": "too many client events in this conversation; try again shortly" } }
```

## 6. Saved state

Any client may save one JSON value per client tool call in a conversation the person owns. It is meant for what a drawn call should look like when drawn again: a checklist's ticks, a filter's selection.

```json
{ "client_call_state": { "call_id": "6f1c0d6e-…", "state": { "checked": [1, 3] } } }
```

- The latest value replaces the previous one. There is no history.
- Every connection on the conversation, the saving one included, receives the same frame back. The echo to the saver is its confirmation.
- Saving never starts a turn and is never shown to the agent. To tell the agent something, send a client event.
- Limits: at most 64 KB serialised, at most 2 saves per second per call. A refused save leaves the stored value unchanged and gets `client_error` with `code` `state_too_large`, `rate_limited`, or `not_found` (not a client tool call in this conversation).
- The value is deleted with the conversation and with the agent.

## 7. History

`GET /api/v1/agents/{agent_id}/channel/{channel_id}/topic/{topic_id}/history` returns each call as an entry in conversation order. It appears after the request that started its turn and before that turn's reply:

```json
{
  "uid": "6f1c0d6e-…",
  "content": {
    "ClientToolCall": {
      "name": "palette_pick_color",
      "category": "palette",
      "tool": "pick_color",
      "arguments": { "prompt": "Header background" },
      "outcome": { "status": "ok", "result": { "hex": "#3366ff" } },
      "state": { "chosen": "#3366ff" }
    }
  },
  "timestamp": "…",
  "seq": 1234
}
```

`outcome` is `{ "status": "pending" }` while the call is in flight. `state` is absent if never saved. A client SHOULD draw the calls of tools it recognises from these entries (with their `state`), and show any other client tool call as a collapsed item naming the tool.

A client event appears as a `Request` entry whose `content` is `{ "client_event": { … } }`.

## 8. Frame index

| Direction | Frame | Section |
|-----------|-------|---------|
| C → S | request with `client_tools` / `client_categories` | §1 |
| S → C | `client_error` | §1, §4, §5, §6 |
| S → C | `client_tools_resolved` | §2 |
| S → C | `client_tool_call` | §3 |
| C → S | `client_tool_result` | §4 |
| S → C | `client_tool_cancelled` | §4 |
| S → C | `client_tool_call` with `deferred: true` | §4a |
| S → C | `client_tool_outcome` | §4 |
| C → S | `client_host` with `on`, `beat` or `off` | §4b |
| S → C | `client_host` with `state` | §4b |
| C → S | request with `content.client_event` | §5 |
| C ↔ S | `client_call_state` | §6 |
| C → S | `send_now` | below |

`{ "send_now": { "request_timestamp": "…" } }` has the agent read a waiting message now, sent with `queue: true` or without: a script it is running moves to the background (a `detached_script` frame follows), or is cut off if it needs the turn, as one waiting on a client tool does, and the message is read in the turn in progress. `request_timestamp` is the `timestamp` the client gave that message, which the stored request repeats as `client_timestamp`. There is no answer: the message's `history_entry` says it was read. A message that has already been read, or that can only start its own turn (a `/skill`), is left as it is.

### Question frames

An agent can ask the person structured questions (`ask_question`) or for a sensitive value
(`ask_sensitive_input`); see [Asking the person](../configuration/questions.md). They add the frames
below to the same socket, all additive under §9: a client that does not know them ignores them and
simply never draws a card or a dialog.

| Direction | Frame | Meaning |
|-----------|-------|---------|
| S → C | `history_entry` with `content.QuestionSet` | A question set the agent asked. Its `state` (`pending`, `answered`, `declined`, `withdrawn`), `answers` and `answerer` are filled from the server on every read, so a pending card survives a reload, a second tab and a restart. |
| S → C | `question_set` | `{ set_id, state, answers, answerer }`: the set changed state. Sent to every socket on the conversation, including the one that answered. |
| C → S | request with `content.question_answer` | `{ set_id, answers, declined, text?, answerer? }`. An ordinary request: same principal, queue and history as a `chat`. `answers` holds every question exactly once (`state` `answered` or `skipped`, `value` a string, an array of strings or a boolean); `declined: true` dismisses the set and `answers` is then empty. |
| S → C | `sensitive_ask` | `{ ask_id, label, purpose, protected, min_bytes, max_bytes, expires_at }`: show a masked dialog. Sent to every socket and replayed when a socket opens while the ask is open. |
| S → C | `sensitive_ask_closed` | `{ ask_id, outcome }` with `outcome` one of `provided`, `declined`, `timeout`, `abandoned`: close the dialog, whichever socket or person resolved it. |
| C → S | `sensitive_input_answer` | `{ ask_id, value }` or `{ ask_id, decline: true }`. The value is never trimmed, echoed, logged or sent to the model. |

A refused answer is a `client_error` to the sending socket only, and starts no turn:

| `code` | Sent when |
|--------|-----------|
| `question_not_found` | The set is not in this conversation. |
| `question_not_open` | The set was already answered, dismissed or withdrawn. |
| `invalid_answer` | A rule was broken; carries `set_id`, and `question_id` and `rule` when one question is to blame. The client keeps what the person typed. |
| `question_not_recorded` | The answer could not be stored; try again. |
| `sensitive_ask_not_open` | The ask is closed, or is not open in this conversation; carries it as `call_id`. |
| `sensitive_value_empty` | The value is empty or only whitespace; the dialog stays open. |
| `sensitive_value_too_large` | The value is over `max_bytes`. |

Frames that are not part of the client tools protocol (for example `session_file`, sent when a file is added to the conversation) are listed in the [REST API](./rest-api.md#server--client-a-file-was-added-session_file); a client ignores them like any other unknown frame.

### `client_error` codes

Every refusal goes to the sending connection only. When what was refused is a request (a message that would have started a turn), the error also carries `request_timestamp`, the `timestamp` that request was sent with, so a client can say which message was not sent. Such a refusal can have a `code` that is not listed here, for example about a chosen model.

| `code` | Sent when |
|--------|-----------|
| `invalid_client_tools` | A declaration breaks a rule (§1); carries `tool` and `rule` |
| `invalid_client_context` | `client_context` has too many notes or a note over 512 bytes (§1a) |
| `not_pending` | An answer for a call not waiting on this connection (§4) |
| `result_too_large` | An answer over 1 MB (§4) |
| `invalid_file` | A result's `files` is malformed, names more than 10, or names something that is not a new upload (§4) |
| `host_forbidden` | `client_host` from an API key, or an agent acting for someone (§4b) |
| `host_taken` | Another client hosts the conversation, and `replace` is not `true`; `message` names it (§4b) |
| `host_unknown` | A `beat` for a conversation this connection does not host. Send `on` again, unless you were replaced (§4b) |
| `invalid_host` | A `client_host` frame, or one of its fields, breaks a rule (§4b) |
| `host_failed` | The server could not read or store who hosts the conversation; try again (§4b) |
| `invalid_client_event` | A client event's `text` is empty or over 4 KB, or its `data` over 64 KB (§5) |
| `rate_limited` | Too many client events in the conversation (§5), or state saves for a call (§6) |
| `not_found` | State for a call that is not a client tool call in this conversation (§6) |
| `state_too_large` | State over 64 KB (§6) |
| `send_now_failed` | The agent could not be told to read the message named by `request_timestamp` now; it is still waiting |
| `state_not_saved` | The server could not store the state; try again (§6) |
| `invalid_frame` | A `client_tool_result` or `client_call_state` without a `call_id`, a `send_now` without a `request_timestamp`, or an answer with neither `ok` nor `error` |

## 9. Versioning

This is version 1. `client_tools_resolved.protocol` carries it. Within version 1, the server may add optional fields and new frame kinds; clients ignore what they do not recognise. Any other change is a new version, announced in the changelog.

### Changelog

- Optional `client_host` frames, `lent` on `client_tool_call`, and the `host_*` and `invalid_host` codes (version 1).
- Optional `files` on a `client_tool_result`, and the `invalid_file` code (version 1).
- Optional `send_now` frame, its `send_now_failed` code, and `client_timestamp` on a stored request (version 1).
- Optional `request_timestamp` on a `client_error` that refuses a request, and the `not_sent` code when the server could not take the request in (version 1).
- Optional `client_context` on a request: what the client says it can render, shown to that turn and never stored with it (version 1).
- Optional `ends_turn` on tool declarations and in `client_tools_resolved` (version 1).
- Question frames: `question_set`, `sensitive_ask`, `sensitive_ask_closed`, the `question_answer` request and `sensitive_input_answer`, with the `QuestionSet` and `SensitiveAsk` history entries (version 1).

> The server sets a message's time when it arrives, so the `timestamp` a client sends on the chat socket is replaced. It still has to be present. See [Time](../configuration/time.md).
