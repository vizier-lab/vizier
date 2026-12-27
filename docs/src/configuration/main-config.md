# Main Configuration

> **Server edition.** These settings do not apply to the desktop app, which is configured in **Settings → Desktop**. See [Choose an Edition](../getting-started/editions.md).

`.vizier.yaml` is optional. When present, all keys sit under a single top-level `vizier:` key.

## Full reference

```yaml
vizier:
  # ── Model catalogue (read every start) ──
  catalogue:
    refresh: true                     # default true; false = never contact models.dev
    ttl: 24h                          # default 24h

  # ── Subagents (read every start) ──
  subagents:
    max_depth: 1                      # default 1: only the main agent hires workers

  # ── Cleanup (read every start; off when missing) ──
  cleanup:
    conversations:
      after_days: 90                  # delete chats quiet this long; trim channels
    files:
      after_days: 30                  # remove files from chats quiet this long

  # ── Triggers (read every start) ──
  triggers:
    monitor_interval_secs: 60         # when a monitor names no interval
    monitor_min_interval_secs: 5      # the shortest a monitor may ask for
    monitor_max_failures: 10          # failed checks in a row before a monitor stops
    max_per_agent: 20                 # triggers an agent may have

  # ── Storage (read every start) ──
  storage:
    type: sqlite            # the only supported backend

  # ── Channels (read every start) ──
  channels:
    http:
      port: 9999
      jwt_secret: "${VIZIER_JWT_SECRET}"
      jwt_expiry_hours: 720           # default 720 (30 days)
      ws_idle_timeout_secs: 300       # default 300 (5 minutes)

  # ── Speech (read every start) ──
  local_speech: server                # default server; device = the desktop app runs whisper and kokoro

  # ── Runtime ──
  worker_threads: 4                   # tokio worker threads, default 4

  # ── Address ──
  base_url: https://vizier.example.com  # optional, the public URL of this server
```

### `catalogue`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `refresh` | bool | `true` | Let a person's visit to the provider pickers or Settings → Providers check [models.dev](https://models.dev) for an updated catalogue in the background. `false` keeps the snapshot built into the binary. |
| `ttl` | duration | `24h` | How often such a check may happen. |
| `url` | string | `https://models.dev/api.json` | Where the catalogue is fetched from. |

Agents, tasks, reflections and dreams never trigger a check, and startup never does. See [Providers](./providers.md#the-model-catalogue).

> **No `providers` section.** Provider credentials are no longer set here: use **Settings → Providers** or the provider's environment variable (e.g. `ANTHROPIC_API_KEY`). A leftover `providers:` section is ignored, with a warning at startup naming the variable to set. See [Providers](./providers.md).

### `reflection`

How many [reflections](./agents.md#learning-from-chats), the passes that learn from a chat, run at once. Raise them when a busy server falls behind and the model provider has room. Read on every start.

| Field | Type | Default | Environment variable | Description |
|-------|------|---------|----------------------|-------------|
| `max_per_agent` | number, at least 1 | `1` | `VIZIER_REFLECTION_MAX_PER_AGENT` | For one agent. |
| `max_per_node` | number, at least 1 | `10` | `VIZIER_REFLECTION_MAX_PER_NODE` | On one node, over all its agents. |

```yaml
vizier:
  reflection:
    max_per_agent: 1
    max_per_node: 10
```

An environment variable wins over the file. A value that is not a whole number of at least 1 stops the server at start. The desktop app keeps the defaults. In a [cluster](../fleet/guide.md) each node has its own limits.

### `uploads`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `max_mb` | number | `25` | The largest file, in MB, that a person or a chat channel may send in. `0` removes the limit. |

```yaml
vizier:
  uploads:
    max_mb: 100
```

Also `--max-upload-mb` or `VIZIER_MAX_UPLOAD_MB`, which win over the file. A file over the limit is refused; one sent through Discord, Telegram or WhatsApp is left out, and the message says so. A proxy in front of Vizier may have a lower limit of its own, such as nginx's `client_max_body_size`. In a [cluster](../fleet/guide.md), give every node the same value.

The desktop app has no limit on this computer. To set one, add `"max_upload_mb": 100` to its `desktop.json` and start the app again.

### `local_speech`

Where Vizier's own speech models, `whisper` and `kokoro`, run.

| Value | Description |
|-------|-------------|
| `server` (default) | On the server; in a [cluster](../fleet/guide.md), on the agent's worker. |
| `device` | In the desktop app of whoever is talking to the agent. The server never downloads or loads them. |

```yaml
vizier:
  local_speech: device
```

With `device`, agents on these models can't hear or speak in browsers, chat channels, API clients or unattended work: see [On-device speech](./live-voice.md#on-device-speech). Hosted speech providers work the same either way. Any other value stops the server at start. In a cluster, set the same value on every node. The desktop app's own agents ignore it.

### `subagents`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `max_depth` | number | `1` | How deep workers may hire workers. At `1` only the main agent can hire workers. Raise it to let workers hire their own. |

See [Agents](./agents.md#subagents).

### `cleanup`

Deletes old conversations and files on a schedule. Off unless this section is present; each kind is on when it has an `after_days`.

| Field | Type | Description |
|-------|------|-------------|
| `conversations.after_days` | number, 1 to 3650 | Deletes a conversation once nobody has written in it for this many days, with its files, reactions and task runs. A Discord, Telegram or WhatsApp channel, or a conversation between agents, is never deleted: it loses its messages older than this instead. A worker's conversation goes with its parent's. |
| `files.after_days` | number, 1 to 3650 | Removes the files of a conversation quiet this long, keeping its messages. In a channel, only files older than this go. |

```yaml
vizier:
  cleanup:
    conversations:
      after_days: 90
```

- **When it runs.** Each kind runs every `after_days`, the first time one full period after it is turned on, never at once. Changing a period starts its countdown again; restarting does not.
- **What it leaves.** A chat with a reply running, or one whose learning hasn't run yet, is skipped and tried again next run. A channel is never trimmed past what learning has read. Uploads nothing uses are removed after a day.
- **Errors.** A period out of range, or a kind with no `after_days`, stops the server at start, naming the field.
- **Running it now.** `vizier cleanup` runs it once with these periods, and **Settings › Cleanup** shows the next runs and the last one. See [CLI](./cli.md#vizier-cleanup).
- **The desktop app** ignores this section: it is set in **Settings › Cleanup**.

Who may open Settings › Cleanup, or run it from there, is the `settings:cleanup` permission: only the built-in administrator role has it.

### `triggers`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `monitor_interval_secs` | number | `60` | Seconds between a monitor's checks when it names no interval. |
| `monitor_min_interval_secs` | number | `5` | The shortest interval a monitor may ask for. |
| `monitor_max_failures` | number | `10` | Failed checks in a row before a monitor stops and its setter is told. |
| `max_per_agent` | number | `20` | Triggers one agent may have. |

See [Triggers](./triggers.md).

### `storage`

| Field | Values | Default |
|-------|--------|---------|
| `type` | `sqlite` | `sqlite` |

`filesystem` still *parses* (so old files keep loading) but is no longer a runtime backend: on startup the data is migrated into SQLite with a warning. See [Storage & Shell](./storage-shell.md).

### `channels.http`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `port` | number | `9999` | Port the REST API, WebSocket, Swagger UI, and WebUI listen on (binds `0.0.0.0`) |
| `jwt_secret` | string | `"${VIZIER_JWT_SECRET}"` | HMAC secret for signing JWTs. **Set a strong value.** |
| `jwt_expiry_hours` | number | `720` | JWT lifetime |
| `ws_idle_timeout_secs` | number | `300` | A WebSocket chat connection with no traffic for this long is closed |

`channels.http` is an `Option` — omitting it disables the HTTP channel entirely (no WebUI, no API). Passing `--port` or `--ws-idle-timeout` on the CLI re-enables it with defaults.

> Discord and Telegram are **not** configured here. Each agent has its own Discord and Telegram connections, added on its **Channels** (agent menu → Connections) page; see [Channels](./channels.md).

### `worker_threads`

Number of Tokio worker threads for the whole process. Override with `--workers`.

### `base_url`

The public address people reach this server at, such as `https://vizier.example.com`. Optional, unset by default. **Nothing uses it yet**: it is kept for sign-in redirects and push notifications, which need to link back to this instance.

It must be an absolute `http://` or `https://` URL with a host and no query (`?`), fragment (`#`) or user name. A trailing `/` is removed. A value that breaks these rules stops vizier at startup with a message naming it. Override with `--base-url` or `VIZIER_BASE_URL`. In the desktop app it is set on **Settings → Desktop → Address** instead.

## Environment variable expansion

Every string in the file goes through `${VAR}` expansion before parsing, so secrets can live in the environment:

```yaml
vizier:
  channels:
    http:
      jwt_secret: "${VIZIER_JWT_SECRET}"
```

An unset variable is an error at load time.

## Overrides

CLI flags win over the file (`VizierConfig::apply_overrides`):

| Flag | Overrides |
|------|-----------|
| `--port <PORT>` | `channels.http.port` |
| `--workspace <PATH>` / `--data-dir <PATH>` | workspace directory (`--data-dir` wins if both given) |
| `--storage sqlite` | `storage.type` |
| `--workers <N>` | `worker_threads` |
| `--ws-idle-timeout <SECS>` | `channels.http.ws_idle_timeout_secs` |
| `--catalogue-refresh <true\|false>` | `catalogue.refresh` |
| `--catalogue-ttl <DURATION>` | `catalogue.ttl` |
| `--base-url <URL>` / `VIZIER_BASE_URL` | `base_url` |
| `--max-upload-mb <MB>` / `VIZIER_MAX_UPLOAD_MB` | `uploads.max_mb` |

## Ignored legacy keys

Older versions accepted `embedding`, `shell`, `tools.brave_search`, `tools.mcp_servers`, `channels.discord`, and `channels.telegram` at this level. The parser ignores unknown keys, so an old file still loads — but those values have **no effect**. Their replacements:

| Legacy key | Now |
|------------|-----|
| `embedding` | per-agent `embedding` (WebUI agent settings) |
| `shell` | the per-agent **Shell** addon |
| `tools.mcp_servers` | per-agent [MCP integrations](./mcp.md) |
| `tools.brave_search` | the per-agent **Brave Search** addon |
| `channels.discord.<agent>.token` | a per-agent Discord connection |
| `channels.telegram.<agent>.token` | a per-agent Telegram connection |
| `providers` | Settings → Providers, or the provider's env var |

## Minimal examples

**Local only** (Ollama on its default address needs no configuration)

```yaml
vizier:
  storage:
    type: sqlite
  channels:
    http:
      port: 9999
      jwt_secret: "change-me"
```

**Cloud provider, key from env** (run with `ANTHROPIC_API_KEY` set)

```yaml
vizier:
  storage:
    type: sqlite
  channels:
    http:
      port: 8080
      jwt_secret: "${VIZIER_JWT_SECRET}"
      jwt_expiry_hours: 168
  worker_threads: 8
```
