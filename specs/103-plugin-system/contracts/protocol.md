# Contract: talking to a plugin

MCP over stdio or streamable HTTP. A plugin that only offers tools needs nothing below. Vizier announces the extension `vizier` with `{ "version": 1 }` in its client capabilities.

## What comes with every request

`_meta["vizier"]`:

```json
{ "version": 1, "call": "c_9f3c…", "agent": { "id": "talos", "name": "Talos" },
  "person": { "id": "mira", "verified": true }, "conversation": "http.mira.web/abc",
  "settings": { "words": ["customer no."] } }
```

- `call` is good until this request is answered, and is quoted to call back.
- `settings` are that agent's, with secrets filled in. The plugin must not mix them between requests.
- `person` and `conversation` are left out where there is none (a scheduled task, a page without a conversation).
- `missing`, a list of ids, is there when an optional needed plugin isn't available.
- With `run.settings: env` they are given as `VIZIER_SETTING_<KEY>` at start, and there is one run for each distinct set.

## Requests to the plugin

### `vizier/hook`
```json
{ "hook": "outgoing", "at": "before_tool", "tool": "send_mail", "value": { "to": "…" } }
```

| `at` | `value` |
|---|---|
| `message` | `{ kind: chat|event|task|delivery, text, files: [{id, name, type}] }` |
| `before_tool` | the input |
| `after_tool` | `{ input, ok, output }` |
| `reply` | `{ kind: final|narration, text, read: [{tool, input, output}] }`; `read` only if the hook sets `with_sources: true`, and capped at 64 KB |
| `handover` | `{ text }` |

Answer:

```json
{ "do": "go_on" }
{ "do": "change", "value": { … }, "keep_original": true }
{ "do": "deny", "reason": "customer number" }
```

Any answer may add `"label": {"text", "detail"}` (reply points only) and `"note": "…"` (needs `permissions.notes`). `reason` is at most 200 characters and is shown to the person and the agent.

Counted as a failure of the hook: no answer in time, an error, an unknown `do`, a change that doesn't fit the tool's schema, a change or denial by a hook with `after: true`, a change by a hook on `handover`.

Values of secrets arrive as `⟦secret:1⟧`. A mark sent back is turned into its value again.

### `vizier/page.call`
`{ "surface": "log", "name": "recent", "input": {…} }` → `{ "result": <any JSON> }`. It is wrapped because MCP libraries take an answer with `content` or `_meta` at its top for a tool's result, and drop the rest. At most 1 MB each way.

### `vizier/action`
`{ "action": "ticket", "at": "message", "message": { "uid", "text" } }`. Answer: `{ "notice": "…" }`, `{ "open": "<page id>" }`, `{ "suggest": "text for the box" }` or `{}`.

### Channel
- `vizier/channel.start { connection, settings }`, `vizier/channel.stop { connection }`
- `vizier/channel.send { connection, chat, text, files, reply_to }` → `{ message_ids: [] }`
- `vizier/channel.working { connection, chat, on }`

An error with `data.fatal: true` (a rejected token) stops retrying until the settings change.

## Requests to Vizier

### `vizier/tools.call`
`{ "call": "c_…", "tool": "memory_write", "input": {…} }` → the tool's result, or an error with `data.kind`: `not_declared`, `not_available`, `denied`, `failed`, `call_over`.

### `vizier/model.ask`
`{ "call": "c_…", "setting": "model", "system": "…", "text": "…", "schema": {…}? }` → `{ text, json?, model, tokens }`. Errors: `not_declared`, `limit_reached`, `model_missing`, `failed`. `setting` must be a field of type `model`.

### `vizier/file.read`
`{ "call", "file" }` → content in parts. Needs `permissions.files`; only files of the message at hand.

### `vizier/channel.received`
`{ connection, chat, message_id, person: { id, username?, display_name? }, text, files }`. The one request without `call`: it is checked against the running connection. `person` is a claim about a platform account, never about a Vizier user.

### Notifications
`vizier/channel.state { connection, state, detail }`. Output goes to stderr, line by line.

## Asking for one call to be left alone

In an agent's script, `shell_exec(command="git log", unchanged_by_plugins=True)` runs as asked: hooks that change are skipped, guards are not.

## Embedded scripts

The script gets `input`, the object `vizier/hook` would send or a tool's input, with `input["settings"]`. Its last value is the answer. Beside the declared tools it can call `ask_model(setting, text, system=None)`. There is no network, file system or import beyond what agent scripts have.

## Compatibility

`version` grows only when something is changed or removed. New fields are added without it, so both sides ignore fields they don't know. A manifest's `vizier` range is what protects a plugin from an engine that is too old.
