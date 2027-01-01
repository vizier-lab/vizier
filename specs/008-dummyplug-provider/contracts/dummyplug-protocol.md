# Contract: Dummyplug Chat Protocol

**Feature**: `008-dummyplug-provider`

This is the user-facing contract of a dummyplug agent. It applies to every channel (WebUI, HTTP REST/WS, Discord, Telegram), because it lives entirely in the model layer. "Message" below means the user's text after the channel's framing is removed (see research R4).

## 1. `tools`: list tools

**Input**: the message is `tools`, compared case-insensitively after trimming.

**Output** (Markdown text):

```text
**Available tools** (N):

- `read_core` — Read this agent's CORE document.
- `write_memory` — …
- `mcp_fs__read_file` — …

Send a tool name to get a sample request.
```

- There is one line per `ToolDefinition`, in the order the agent provides them. That order is sorted by tool name (byte order, so upper-case names such as `READ_CORE` come first).
- Only the first line of each description is shown, truncated to 120 characters.
- With zero tools, the reply is `This agent has no tools available.`

## 2. `<tool name>`: sample request

**Input**: the message exactly equals a tool's name (case-sensitive, trimmed).

**Output**:

````text
**`write_memory`** — <full description>

Required:
- `title`: Title of the memory
- `content`
Optional:
- `tags`: Tags used to group related memories

```json
{
  "tool": "write_memory",
  "arguments": {
    "content": "content",
    "tags": ["tags"],
    "title": "title"
  }
}
```

Send the JSON back (edit the values first) to run the tool.
````

- Each argument is listed on its own line as `` `name`: description ``, with required arguments in the order the schema's `required` list gives and optional ones alphabetically. Keys in the JSON block are alphabetical, because JSON objects in Vizier don't keep declared key order. The description is the property's `description` from the schema, or the `description` of the definition a `$ref` points to. It is collapsed to a single line, with inner whitespace and newlines folded to single spaces. When no description exists, only `` `name` `` is shown (see `content` above).
- Nested object properties are not listed separately. Their descriptions are only shown for top-level arguments.
- A `Required:` or `Optional:` heading is omitted when its group is empty. A tool with no parameters gets no argument list and `"arguments": {}`.
- The JSON block must be accepted unchanged by §3 (FR-005 / SC-003).

## 3. `{ … }`: run a tool

**Input**: the message, after one optional surrounding code fence is stripped, starts with `{`.

**Shape**:

```json
{ "say": "<text>", "tool": "<tool name>", "arguments": { } }
```

- `tool` (string, required)
- `arguments` (object, optional, defaults to `{}`)
- `say` (string, optional, spec 053): text the model writes in the same message as the tool call, ahead of it. This is how a test produces a mid-turn message or a mid-turn mention. An empty string is the same as leaving it out.
- `delay_ms` (integer 0 to 10000, optional, spec 062): how long dummyplug waits before answering with the tool call, so a test can send a message while the turn is busy. Outside that range: `Invalid tool request: delay_ms must be an integer from 0 to 10000`. With `delay_ms` present, `tool` may be left out: `{"say": "done", "delay_ms": 2000}` waits, then answers with `say` as the final text and no tool call (a busy turn with no round boundary).
- `quiet` (boolean, optional, spec 107): after the tool ran, answer with no text at all instead of the echo of §4, so a test can end a turn on a reaction alone.
- Any other keys are ignored.

**Outcomes**:

| Case | Reply |
|------|-------|
| Valid and known tool | The agent executes the tool through the normal tool path. The tool call and the tool response appear in session history and the UI. The final reply follows §4. |
| Invalid JSON | `Could not parse tool request: <parser error>` plus the expected shape |
| Wrong shape, including a `say` that is not a string | `Invalid tool request: <reason>` plus the expected shape |
| Unknown tool | ``Unknown tool `<name>`. Send `tools` to list available tools.`` |

No tool runs in any of the error cases.

## 4. Tool result echo

After a tool from §3 returns, the final reply of the turn is:

```text
**Tool result** (`<tool name>`):
<tool output or error text>
```

Dummyplug never starts another tool call in the same turn.

## 5. Anything else: lorem ipsum

This covers every other input, including scheduled task prompts, dream prompts, handover/summary prompts, and image-description prompts.

**Output**: 1–3 paragraphs of random lorem ipsum. It is never empty and differs between calls.

## 6. `context`: echo the context block

Added by `specs/013-reaction-awareness` (`contracts/dummyplug-context.md`).

**Behaviour**: when the command text of the incoming user message, trimmed, is exactly `context` (case-insensitive), the reply is one text message:

- the verbatim text of the per-request context block, which is the user-content block starting with `# Context\n` (`CONTEXT_HEADER`); or
- `(no context block)` if the message didn't carry one.

Usage is zero, as in §5.

**Precedence**: checked after §1 (`tools`) and before §7 (`pruned`), §2 (tool name), §3 (JSON) and §5 (lorem). No built-in tool is named `context`, so §2 can't shadow it.

**Compatibility**: additive. Every message that produced a §1 to §5 reply before still produces the same reply, so existing quickstart scripts are unaffected. It exists because what the agent *receives* (for example the `## Reactions` section) is otherwise unobservable offline.

## 7. `pruned`: list the placeholders the model was sent

Added by `specs/060-prune-tool-outputs` (`contracts/dummyplug-pruned.md`).

**Behaviour**: when the command text of the incoming user message, trimmed, is exactly `pruned` (case-insensitive), the reply is one text message listing every tool result in the received request that is a pruning placeholder (`[output pruned (<size>) - use recall_history("<record>") to recall]`), in order:

```text
<n> pruned:
- <call_id> <record> <size>
```

or `(nothing pruned)` when there is none. Usage is zero, as in §5.

**Precedence**: checked after §1 (`tools`) and §6 (`context`), before §2 (tool name), §3 (JSON) and §5 (lorem). No built-in tool is named `pruned`.

**Compatibility**: additive, like §6. It exists because which outputs the model was sent pruned is otherwise unobservable offline.

## 8. Read mid-turn: what a running turn read at a round boundary

Added by `specs/062-steer-busy-turn` (`contracts/dummyplug-steer.md`).

**Behaviour**: when the request's newest message is a user message right after tool results and at least one of its text parts carries Vizier's frontmatter (a message the person sent while the agent worked, or finished background work), the reply is:

```text
**Read mid-turn**:
<each such part's text, frontmatter removed, one per line>
```

instead of the §4 tool-result echo. A part whose frontmatter says `sender: background` is prefixed `background: `. A plain note without frontmatter (`[Images loaded …]`) is not a mid-turn read and keeps the earlier behaviour.

**Precedence**: checked right after §4 (trailing tool results), before every command.

**Compatibility**: additive. It exists because which messages reached the turn's next step is otherwise unobservable offline.

## 9. `sender`: echo the frontmatter

Added by `specs/069-platform-account-linking` (`contracts/agent-sender.md`).

**Behaviour**: when the command text of the incoming user message, trimmed, is exactly `sender` (case-insensitive), the reply is that message's frontmatter block verbatim, the text between its `---` lines, so a test can read who the agent was told sent it. A message without frontmatter gets `(no frontmatter)`.

## 10. Reflections and dreams

A request whose instruction, its last user message, starts with the heading `# Reflection` or `# Dream` is a learning pass. Dummyplug looks before the instruction, in the system prompt and every message, for the newest fenced block named `on_reflection` or `on_dream`, and answers from it:

| The block | The answer |
|---|---|
| none | `Nothing to record.` |
| `{"say": "…"}` | the text of `say` |
| `{"tool": "…", "arguments": {…}}`, optionally with `say` | the tool call; once it has run, `say`, or `Nothing to record.` without one |

`delay_ms` (§3) delays the first answer, and `say_delay_ms` the one given after the tool ran. A chat message that is *only* such a block runs as a tool request there, so a test writes some text beside it.

````text
remember how we release
```on_reflection
{"tool": "memory_write", "arguments": {"path": "release", "title": "Release", "content": "Tag from develop."}, "say": "Learned:\n- Releases are tagged from develop."}
```
````

## 11. The model, its effort and its reasoning

Added by `specs/092-activity-models`. All are exact messages, case-insensitive.

| Message | Reply |
|---|---|
| `which-model` | `model=<model> effort=<level or default>`, read from the request's `model` and `reasoning_effort`, so a test sees what was really sent |
| `reason <text>` | `ok`, with `reasoning_content: <text>` |
| `reason <text>`, then a tool request (§3) on the lines below | that tool call, with `reasoning_content: <text>` |
| `what-reasoning` | the `reasoning_content` of every earlier assistant message in the request, one per line, or `(none)` |

Vizier offers `low`, `medium` and `high` for this provider, and nothing for a model id ending in `-plain`. It sends `reasoning_content` back to the model that wrote it.

## Provider API

| Endpoint | Behavior for `dummyplug` |
|----------|--------------------------|
| `PUT /api/v1/providers/dummyplug` | Accepts `base_url`, as for other configurable built-in providers |
| `GET /api/v1/providers/dummyplug` | Returns the effective configured or default URL |
| `GET /api/v1/providers` | Lists dummyplug, including its default URL |
| Agent create/update with `provider: "dummyplug"` | Accepted; the optional server is reached through the normal OpenAI Chat HTTP provider path |

The default server URL is `http://127.0.0.1:9998/v1`. `DUMMYPLUG_URL` overrides it. Vizier does not start the server or require it at startup; a request fails normally if the optional server is unavailable. See `specs/030-standalone-dummyplug-server/` for the standalone service and test harness contract.
