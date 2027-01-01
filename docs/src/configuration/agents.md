# Agents

Agents are created and managed entirely at runtime — through the WebUI or `/api/v1/agents`. They are never defined in `.vizier.yaml`, and the old `*.agent.md` file format is not read.

Each agent runs on its own inside Vizier, with its own provider, tools, MCP clients, shell, embedding model, memory bundles, and Core memory. Creating, updating, or deleting an agent restarts just that agent.

## Creating an agent

### WebUI

Choose **New agent** on the rail, then **Guided** (three short pages: who it is, which model, what it can do) or **Custom** (every setting on one page, the same page as the agent's Config; only a name and a model are required). Nothing is saved until **Create agent**, and its chat opens as soon as it is ready. See [Your First Agent](../getting-started/first-agent.md).

![New agent: Guided or Custom](../images/agent-new.png)

Afterwards, the agent's **Config** page (its identity card holds the agent's [face](./agent-profile.md)) has tabs for its identity and behaviour, models, system prompt, sharing and the danger zone.

![Agent Config](../images/agent-config.png)

### API

```http
POST /api/v1/agents
Authorization: Bearer <jwt>
Content-Type: application/json

{
  "agent_id": "assistant",
  "name": "Assistant",
  "description": "A helpful coding assistant",
  "provider": "anthropic",
  "model": "claude-sonnet-4-5",
  "system_prompt": "You are a helpful coding assistant specialized in Rust.",
  "tools": { "tts": false, "stt": false, "read_image": false, "image_gen": false }
}
```

Shell, HTTP and search are **addons**: install one for the agent with `POST /api/v1/agents/{id}/integrations` (the WebUI does this from the agent’s Addons page and when creating an agent).

`PUT /api/v1/agents/{agent_id}` takes the **same body** and replaces the config (omitted optional fields fall back to their defaults, not to the previous value — send the full config). The creating user becomes the agent's owner.

## Fields

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `agent_id` | string | required (create) | Stable identifier, used in URLs and the workspace path `agents/<agent_id>/` |
| `name` | string | required | Display name; injected into the boot prompt |
| `description` | string | `null` | Short purpose statement; injected into the boot prompt (defaults to "a Digital Steward") |
| `avatar_url` | string | `null` | Uploaded picture shown instead of the generated face. Saving the config leaves it as it is; change it with the [profile call](./agent-profile.md) |
| `profile` | object | `null` | The agent's generated face: `style`, `color` and `seed`. Accepted on create; change it afterwards with `PUT /agents/{id}/profile`, which never restarts the agent. See [An Agent's Face](./agent-profile.md) |
| `provider` | string | required | A [provider id](./providers.md): catalogue, built-in or custom (old names like `gemini` are accepted) |
| `model` | string | required | Model id for that provider (for `ollama`, the model is pulled automatically on start) |
| `effort` | string | `null` (model default) | How hard the model thinks before it answers in chat: `off`, `on`, `minimal`, `low`, `medium`, `high`, `xhigh` or `max`. See [Thinking effort](#thinking-effort) |
| `activities` | object | `{}` (same as chat) | A model and effort of their own for `learning`, `scheduled` and `triggers`. See [A model for each kind of work](#a-model-for-each-kind-of-work) |
| `system_prompt` | string | `null` | Free-form system prompt. Sits between the built-in boot prompt and the Core memory |
| `thinking_depth` | number | `100` | **Max tool-call turns** per request. When exceeded the request fails with a `prompt_timeout` error. Not how hard the model thinks: that is `effort` |
| `prompt_timeout` | duration | `"60m"` | Wall-clock limit for one request (all turns included) |
| `max_tokens` | number | `null` | Cap on output tokens per completion; unset uses the model's own limit |
| `context_window` | number | `null` (catalogue) | Override the context window the catalogue gives for the model. Used for checkpoints |
| `checkpoint_threshold` | float 0–1 | `0.8` | Auto-checkpoint when `input_tokens / context_window` reaches this ratio |
| `silent_read_initiative_chance` | float 0–1 | `0.0` | Probability of replying to a `silent_read` (un-mentioned group message) |
| `tools` | object | all off | Media tools and timeouts. Shell, HTTP, search, Office and MCP are addons. See [Voice, Images & Embeddings](./tools-embedding.md) |
| `embedding` | object | local `all_mini_lml6_v2` | Per-agent embedding model |
| `indexer` | object | `{ "kind": "sqlite" }` | Vector index |
| `reflection_enabled` | bool | `true` for a new agent | [Learn from each chat](#learning-from-chats) once it goes quiet. An agent from before this setting has it on if it dreamed |
| `dream_enabled` | bool | `false` | Enable [dreams](#dreams) |
| `dream_schedule` | cron string | `null` | When to dream, e.g. `"0 3 * * *"` (required for a dream to run) |
| `dream_provider` / `dream_model` | string | `null` | **Deprecated**, use `activities.learning`. Still accepted, and ignored when `activities.learning` is given; a response mirrors the learning model here |
| `auto_context` | object | `chat_passages` 5, `silent_read_passages` 0, `threshold` 0.45 | Memory passages shown to the model automatically before each reply, with a size cap and a per-document limit. Group messages the agent only reads silently use none by default, because their cost scales with channel traffic. See [Memory](./memory.md) |
| `chunking` | object | `target_size` 1200, `min_size` 400, `max_size` 2400 (bytes) | How memory documents are split into searchable passages |
| `limits` | object | 8 KiB ceiling, 4 KiB soft limit | Size limits for one memory document. See [Memory](./memory.md#size-limits) |
| `completion_retry` | object | 4 attempts, 1s base, 30s max delay, 300s per attempt | How a failed or rate-limited model call is retried |

Duration strings use `duration_string` syntax: `30s`, `5m`, `2h`, `1d`.

### Thinking effort

`effort` is how hard a model thinks before it answers. More effort is slower and costs more, and helps most with hard, many-step work. Left empty, nothing is sent and the model uses its own default.

Each model offers its own levels, listed in the model catalogue; the settings page shows only those, and says so when a model has none. When a model lacks the chosen level, the nearest lower one it has is used, else its lowest. If a provider refuses the setting, Vizier sends the request again without it, and leaves it out for that model until the next restart.

In the WebUI, the ring in the message box changes the model and the effort for one conversation. That needs the same permission as choosing another model there (`agents:model_override`).

### A model for each kind of work

An agent does five kinds of work, and each can have a model and an effort of its own (**Config → Model**):

| Key | Used for |
|-----|----------|
| `provider`, `model`, `effort` | Chat, on every channel |
| `activities.learning` | [Reflections](#learning-from-chats) and [dreams](#dreams) |
| `activities.scheduled` | Every scheduled task run, and replies inside it |
| `activities.triggers` | Every run a [trigger](./triggers.md) starts, and replies inside it |
| `activities.review` | Checking what the agent is about to do in a [project set to Auto](./projects.md#auto). Without an `effort` it thinks little, whatever chat uses |

```json
"activities": {
  "learning": { "provider": "openrouter", "model": "google/gemini-2.5-flash" },
  "scheduled": { "effort": "low" }
}
```

- What is left out follows chat. `provider` and `model` go together. An activity with a model of its own and no `effort` uses that model's default, not chat's effort.
- A subagent uses what the run that hired it used.
- The agent's `max_tokens` and `context_window` describe the chat model, so they apply only where that model runs.
- If an activity's model can't be used, its run fails and says which model is missing. It never falls back to another one. An action that can't be reviewed is put to you instead.
- **Learning on a different model or effort costs more to read.** A reflection reads the chat it learns from. With chat's own model and effort most of that is already cached by the provider; with another, each chat is read again at full price. A much cheaper model can still come out ahead.

On update, leaving `effort` or `activities` out keeps what is saved, and `null` clears a value inside an activity.

### Response shape

`GET /api/v1/agents` returns summaries (`agent_id`, `name`, `description`, `avatar_url`, `profile`, `owner_id`, `owner_username`, `shared_to`). `GET /api/v1/agents/{id}` returns the full config; secrets are included only for users who can edit the agent.

## System prompt stack

Each request is prefixed with these system messages, in order:

1. **Boot**: the built-in operating instructions, filled in with the agent's `name` and `description`, and how it uses its tools
2. **`system_prompt`**: yours, or a one-line default
3. **Owner profile**: the owner's profile (display name, Discord/Telegram ids, aliases), if set
4. **Core**: the agent's identity, from its `core/soul` memory

## Core

Every agent has a **reserved memory bundle** called `core` holding one document, `soul`: its identity, operating rules and what it has learned about itself and its people. It is ordinary memory in every mechanical respect — read it with `memory_read`, write it with `memory_write`, at `bundle="core"`, `path="soul"` — and it is the only memory injected into every turn, because an agent must always know who it is. A new agent's soul is seeded from the built-in template; an existing agent's is copied from its previous identity document on upgrade.

Because it is paid for on every turn, it has tighter [size limits](./memory.md#size-limits) than other memories. The `core` bundle accepts nothing but `soul` and cannot be deleted, but the soul itself can be deleted and rewritten freely; a deleted soul falls back to the template so the agent never sees an empty identity.

- **WebUI**: agent → Memory → `core` → `soul`
- **API**: `GET|PUT /api/v1/agents/{id}/memory/doc/core/soul`. The older `GET|PUT /api/v1/agents/{id}/core` still works — it is a **deprecated** projection over the same document — but new clients should use the memory routes.

## Secrets

An agent can keep named credentials in its own store and use them in its work without ever showing them to the model. You manage the store in the WebUI under **Secrets** (or `GET|PUT|DELETE /api/v1/agents/{id}/secrets[/{name}]`); no screen or route returns a value. A [connection can use one by name](./secrets.md#using-a-secret-in-a-connection) as well. See [Secrets](./secrets.md) for the limits and the redaction boundary.

## Sessions, topics, and checkpoints

A session is `(agent, channel, topic)`. History is stored per session and replayed in full into the model context on each request.

### Checkpoints

When the last completion's `input_tokens` reach `checkpoint_threshold × context_window`, the agent:

1. Generates a **handover summary** of the conversation so far
2. Saves a checkpoint to the session
3. Clears the model context, rebuilds the system prompts, and injects the handover as `# Conversation Context (Previous Checkpoint)`

Clients see a `checkpoint` response event with the handover text. Manual variants exist as channel commands:

- `/checkpoint` — same as above, on demand
- `/lobotomy` — checkpoint **without** a handover (clean break, history retained but not summarized)
- `/abort` — cancel the in-flight response, and stop any script [**Send now**](./channels.md#messages-sent-while-the-agent-works) moved to the background

## Ownership and sharing

![Settings → Roles](../images/roles.png)

Three things decide what a person may do on an agent: their **role**, whether they **own** the agent, and what it is **shared** with them.

- **Owner.** The creating user owns the agent and may do everything on it: chat, memory, artifacts, tasks, config, sharing, delete. Creating an agent needs the `agents:create` role permission.
- **Role.** Roles hold only install-wide permissions:
  - Admin: `users:manage`, `roles:manage`, `settings:providers`, `agents:view_all` (read every agent), `agents:manage_all` (act as the owner of every agent).
  - Basics: `agents:create`, `settings:api_keys`, `settings:password`.
  - `settings:integrations`: decide what every agent may use and set up global MCP servers, including ones that run commands on the machine running Vizier. See [Integrations for Everyone](./install-integrations.md).
  - `settings:secrets`: manage the secrets that global MCP servers use. See [Global secrets](./secrets.md#global-secrets).
  - `metavizier`: have an agent with the [Metavizier addon](./metavizier-addon.md) create and manage agents for you, with your own rights on them.
  - Feature limits, which apply to owners too: `agents:secrets`, `agents:integrations`, `agents:functions`, `agents:public_webhooks`, `agents:shell`, `agents:model_override`, `agents:share_conversations`. Without one, nobody holding that role uses the feature, on any agent. The server checks `agents:shell` itself: adding the Shell addon or turning it on without it is refused for every client, while turning it off or removing it is not.
- **Share.** The owner shares an agent with a person at a preset:

  | Preset | Grants |
  |---|---|
  | Chat | `chat` |
  | Collaborator | `chat`, `memory:read`, `artifacts:read`, `tasks:read` |
  | Full | everything above plus `memory:write`, `artifacts:manage`, `tasks:manage`, `platform_chats`, `share_conversations`, `model_override` |

  `share_conversations` and `model_override` also need the matching role limit; the sharing page marks a grant the sharee's role makes ineffective. Editing config, deleting, sharing, secrets, integrations, functions, public webhooks and the shell are **never** shared. Nobody, owners included, reads another person's WebUI conversations.
- `GET /api/v1/agents/{id}/sharing` lists the shares with their preset. `PATCH` takes `{ "add": [user_id…], "set": [{ "user_id", "preset" }…], "remove": [user_id…] }`, applied in that order; `add` makes a Chat share.
- Upgrading from an older version turns every existing share into Chat and rewrites roles to the new names; the `superadmin` system role has everything.
- Deleting an agent (`DELETE /api/v1/agents/{id}`) also removes its memory from the database and `agents/<id>/` (skills and other files) from disk. The `delete_workspace` query parameter is still accepted and changes nothing.

## Background work

An agent can run slow work in the background (a test suite, several page fetches) and keep talking to you meanwhile. When the work ends, its result reaches the agent once, in its next step or as a new turn that wakes it, and the files it produced become files of the conversation.

- Each background script has a time limit (up to an hour, ten minutes by default).
- The chat's message box says how many things are **running** and keeps the count until the agent has the results. Press it to see what each script did. A finished script is in the conversation, where its result arrived, and the agent's reply to it raises a notification.
- Cancelling from the WebUI is not available yet; ask the agent to cancel. A script that **Send now** moved to the background also ends when you press Stop.
- Updating or restarting the agent, or restarting the server, interrupts running scripts, and the agent is told. Deleting the agent or the conversation removes them.

## Subagents

For work with independent parts, an agent can hire **workers**: temporary copies of itself that each take one task, using the agent's tools, memory and permissions. A worker that needs a decision asks the agent (never you), and its answer goes back to the agent, not to a person.

- Workers live as long as the conversation that started them. They keep running if the agent's turn ends or you send `/abort`, and resume after an update or restart.
- Workers are in the same **running** list as background work. A still ring in place of the spinner means one waits for an answer. Open a worker to read it as a short chat: its task, its steps and what it said. A finished worker is opened from its row in the conversation's activity trail. It is read-only.
- The agent can give a worker files from the conversation, and gets back the files the worker attaches to its answer or question, up to ten per message. A worker sees only the files it was given.
- Only the main agent hires workers by default. The [`subagents.max_depth`](./main-config.md#subagents) server setting raises the limit.

## Learning from chats

An agent learns in three steps.

**In the chat.** When you correct it, state a lasting preference ("always", "never", "from now on") or ask it to remember something, it saves that before it answers.

**After the chat.** With `reflection_enabled`, the agent looks back at a chat three minutes after its last turn there, and also when the chat is checkpointed. It reads only what is new since the last time, saves what it learned to its memory, fixes a skill or function it used if that was wrong, and writes a **learning journal** entry: what it learned, what it noticed and did not act on, and what it changed. When there is nothing to learn it writes no entry. Nothing is added to the chat, and a message you send meanwhile does not wait. This uses the agent's [learning model](#a-model-for-each-kind-of-work), which is the chat model unless you choose another. An agent that had a dream model keeps it here, so its reflections use that model as well.

A chat from while the setting was off is not read later. Messages the agent only reads silently in a group are not learned from unless it took part.

<a id="dreams"></a>

## Dreams

With `dream_enabled` and a valid `dream_schedule`, the agent (on its [learning model](#a-model-for-each-kind-of-work)) reviews the journal entries no dream has reviewed yet. It opens the memories they changed, merges what overlaps, settles contradictions, corrects what is out of date, and turns a workflow noticed several times into a function or a skill. With nothing new to review, no dream runs.

What a reflection or a dream may change is the same: memory, skills, functions and scheduled tasks. Neither can message anyone, ask a question, or use the shell, addons or MCP servers.

The WebUI shows both on the agent's **Learning** page, newest first, to people who may edit the agent. From there you can open what was changed, and from a memory's or function's history you can return to the entry that explains it.

Endpoints (all under `/api/v1/agents/{id}`):

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/learning` | Reflections and dreams together. Query: `before`, `limit` |
| `GET` | `/learning/{entry_id}` | One journal entry |
| `POST` | `/dream/trigger` | Dream now. `400` when there is nothing to review |
| `GET` | `/dream/status` | Whether a dream is running, and how many entries wait |
| `GET` | `/dream/journal`, `/dream/journal/{entry_id}`, `/dream/cycles`, `/dream/nights` | Dreams only, including those from before the learning journal |

How many reflections run at once is a [server setting](./main-config.md#reflection).

## Tasks

The scheduler runs cron and one-time tasks that the agent creates for itself (`schedule_cron_task`, `schedule_one_time_task`) or that you create via the API:

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/v1/agents/{id}/tasks` | List |
| `POST` | `/api/v1/agents/{id}/tasks` | Create |
| `GET|PUT|DELETE` | `/api/v1/agents/{id}/tasks/{slug}` | Read / update / delete |

The WebUI shows them on the agent's **Schedule** page, as a calendar (a month, or one day) or as a table. The calendar places each task on the days its schedule names, in the [instance's timezone](./time.md), whatever your browser's is; cron expressions are evaluated in that same zone, as the scheduler does. The past shows only each task's latest run, since that is what the task list carries. The filter tabs (Active, Last run failed, All) open on Active and apply to both views.

A task's prompt runs as the agent in a dedicated `Task` session; the agent can report results into a WebUI conversation or into Discord/Telegram.

## Usage

Every model call an agent makes is recorded as it is answered, whether or not a reply is delivered: chat turns (each tool round on its own), scheduled runs, sub-agent work (inline or in a detached script), reflections, dreams, checkpoint summaries, and image reads on a vision model. Rounds of a turn that failed, timed out or was aborted still count, and are marked as spent on a failed turn. Each call records its provider, the model requested and the model version the provider says it served.

Each call has one **activity**:

| Activity | What it covers |
|---|---|
| Chat | Turns answering a person on Discord, Telegram, the WebUI or the HTTP API, including the turn a finished detached script wakes |
| Subagents | Worker turns (`spawn_subagents`), counted for the agent that hired them |
| Scheduled | Scheduled task runs |
| Reflection | Learning from a chat once it is quiet or checkpointed |
| Dreams | Reviewing the learning journal |
| Compaction | Checkpoint summaries, automatic and `/checkpoint` |
| Vision | `read_image_file` on the configured vision model |
| Action review | Checking an action in a project set to [Auto](./projects.md#auto) |
| Other | Anything else (none today) |

Not counted: speech-to-text, text-to-speech, image generation, embeddings, and the provider **Test connection** check.

Cost is estimated from the provider catalogue's prices. Models without a known price (custom providers, for now) are counted in tokens and reported as unpriced, never as `$0`.

The WebUI **Usage** page shows the period's cost with its change against the previous period, an activity filter, a daily chart you can switch between estimated cost and tokens spent, a breakdown by activity, model or channel, the cache hit rate, what was spent on failed turns, and the ten costliest conversations with their calls one by one.

When upgrading, the usage each saved reply already carried is copied over once, so totals from before the upgrade don't change. Dreams, checkpoints, failed rounds and vision reads were never recorded before then, so the page marks days before the upgrade as incomplete.

| Method | Path | Description |
|---|---|---|
| `GET` | `/api/v1/agents/{id}/usage?start_date&end_date&activity` | The usage report (RFC 3339 dates, default the last 30 days, at most 366 days) |
| `GET` | `/api/v1/agents/{id}/usage/conversation?channel&topic&start_date&end_date&activity&limit` | One conversation's calls, most expensive first, and a link to it in the WebUI |

## Health

- `GET /api/v1/agents/health` — all agent processes with alive/dead status (same data as `vizier agent ps`)
- `GET /api/v1/agents/{id}/ping` — one agent

## Addons

![Connections → Addons](../images/addons.png)

Tools beyond the always-on set are **addons**, attached to one agent and installed like small apps:

- **Shell** — `shell_exec` on the Vizier host, starting in its home directory.
- **HTTP** — `fetch` and `http_client` together.
- **Brave Search** — web and news search.
- **Office** — read and write Word and Excel files.

Install or remove one from the agent's **Addons** page, or with `POST /api/v1/agents/{id}/integrations`:

```json
{ "kind": "http", "name": "HTTP", "settings": {} }
```

Each addon runs under its own category in code mode (`shell`, `http`, `brave_search`, `office`). An administrator can [turn an addon off for every agent](./install-integrations.md); it then shows as **Turned off by an admin**.

## Complete example

```json
{
  "agent_id": "steward",
  "name": "Steward",
  "description": "Personal assistant and project manager",
  "avatar_url": null,
  "provider": "openrouter",
  "model": "anthropic/claude-sonnet-4.5",
  "system_prompt": "Be concise. Prefer bullet points.",
  "thinking_depth": 60,
  "prompt_timeout": "30m",
  "max_tokens": 8192,
  "checkpoint_threshold": 0.75,
  "silent_read_initiative_chance": 0.05,
  "tools": {
    "timeout": "10m",
    "tts": true,
    "tts_settings": { "provider": "openai", "voice": "nova" },
    "stt": true,
    "stt_settings": { "provider": "whisper" },
    "read_image": true,
    "read_image_settings": { "provider": "openrouter", "model": "google/gemini-2.5-flash" },
    "image_gen": false
  },
  "embedding": { "provider": "local", "model": "bge_small_env15" },
  "indexer": { "kind": "sqlite" },
  "reflection_enabled": true,
  "dream_enabled": true,
  "dream_schedule": "0 4 * * *",
  "effort": "medium",
  "activities": {
    "learning": { "provider": "openrouter", "model": "google/gemini-2.5-flash" }
  }
}
```
