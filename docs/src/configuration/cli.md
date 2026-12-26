# CLI

> **Server edition.** These settings do not apply to the desktop app, which is configured in **Settings → Desktop**. See [Choose an Edition](../getting-started/editions.md).

```
vizier <COMMAND>

Commands:
  run       Run vizier agents, servers and channels
  shutdown  Stop a running instance
  onboard   Interactive wizard that writes a seed .vizier.yaml
  storage   Move an embedded workspace to managed storage
  skill     Manage skills (install, list, uninstall, update)
  agent     Manage and inspect agents

```

`vizier --version` and `vizier <cmd> --help` work as usual.

## `vizier run`

Start the whole system: storage + migrations, every persisted agent, the scheduler (tasks + dreams), the HTTP channel (REST/WS/WebUI), per-agent Discord/Telegram bots, and the command socket.

```sh
vizier run                                  # ./.vizier.yaml, $VIZIER_CONFIG, or defaults
vizier run -c /etc/vizier/.vizier.yaml
vizier run -d                               # in the background
vizier run --port 8080 --data-dir /srv/vizier --workers 8
```

| Flag | Description |
|------|-------------|
| `-c, --config <PATH>` | Path to `.vizier.yaml`. Optional; see resolution order below |
| `-d, --detached` | Run in the background: starts a detached copy of the same command and returns, printing its pid. Its stdout/stderr go to `<workspace>/.runtime/logs/<timestamp>.out|.err`. Stop it with `vizier shutdown` |
| `--port <PORT>` | HTTP port (overrides config) |
| `--workspace <PATH>` | Workspace directory (overrides config and `VIZIER_DATA_DIR`) |
| `--data-dir <PATH>` | Alias of `--workspace`; wins if both are given |
| `--storage <STORAGE>` | Database: `sqlite` (default) or `postgres` (URL from `VIZIER_DATABASE_URL`); `filesystem` is rejected. See [Storage](./storage-shell.md#storage) |
| `--objects <OBJECTS>` | Files: `local` (default) or `s3` (`VIZIER_S3_*` variables) |
| `--workers <N>` | Tokio worker threads |
| `--ws-idle-timeout <SECS>` | WebSocket idle timeout |
| `--max-upload-mb <MB>` | The largest file that may be uploaded (default `25`, `0` for no limit; env `VIZIER_MAX_UPLOAD_MB`). See [`uploads`](./main-config.md#uploads) |
| `--shutdown-grace <SECS>` | Maximum graceful HTTP/runtime drain time after SIGTERM or Ctrl-C (default `30`) |
| `--catalogue-refresh <true\|false>` | Allow the lazy models.dev catalogue check (default `true`) |
| `--catalogue-ttl <DURATION>` | How often that check may run (default `24h`) |
| `--base-url <URL>` | The public address of this server (overrides `base_url` in the config; env `VIZIER_BASE_URL`). Not used yet; see [`base_url`](./main-config.md#base_url) |
| `--role <ROLE[,ROLE]>` | Which server roles this process runs: `all` (default), `master`, `bus`, or a comma list of `gateway-http`, `gateway-grpc`, `worker`, `channels`, `control`, `bus`. `VIZIER_ROLE` does the same for containers. See [Roles](#roles) |

### Roles

> [!WARNING]
> **Experimental.** Roles are part of [Fleet](../fleet/bus-contract.md), which is still in progress. Use the default (`all`) for anything real.

Fleet runs the same binary as a cluster by splitting it into roles.

| Role | Does | Singleton? |
|------|------|------------|
| `gateway-http` | REST, WebSocket, the WebUI, authentication and authorization | no, scale out |
| `gateway-grpc` | The same operations over gRPC, for other software | no, scale out |
| `worker` | Runs agents (supervisors and instances) | no; one owner worker per agent |
| `channels` | The Discord and Telegram readers | one reader per integration |
| `control` | The scheduler (cron, one-shot, dreams), retention purge, migrations, catalogue refresh | one leader plus standbys |
| `bus` | Serves the vizier bus to the other nodes, so a cluster needs no NATS | yes, exactly one |
| `master` | `gateway-http`, `gateway-grpc`, `channels`, `control` and `bus`: every role but the worker | yes |
| `all` | Every role in one process on its own in-process bus (**default**) | |

`--role all` is exactly the single-node server described on this page, and takes no other role. Any other set runs a cluster node, which needs PostgreSQL, an S3-compatible store and a bus (see [Running a Cluster](../fleet/guide.md)). A role the binary was not built with is refused with the flag to rebuild with.

```sh
vizier run --role all            # one node doing everything: today's server
vizier run --role master         # the cluster's master, serving the vizier bus
vizier run --role worker         # a worker joining it
vizier run --role master,worker  # every role and the bus on one node
```

The process's roles show in `vizier agent ps` (`Roles  all`) and in `VizierRuntime::health`.

**Config resolution:** `-c` → `$VIZIER_CONFIG` → `./.vizier.yaml` → built-in defaults. With a file, the workspace is `<config dir>/.vizier/`; without one it's `$VIZIER_DATA_DIR` or `$HOME/.vizier`. See [Overview](./index.md#config-less-mode) — note `VIZIER_JWT_SECRET` must be set in config-less mode.

**Logging:** `tracing` with `RUST_LOG` (e.g. `RUST_LOG=vizier=debug`). Noisy dependencies (twilight, hyper, reqwest, bollard, rmcp, sqlite…) are quieted by default unless you name them explicitly.

**Tracing:** set `OTEL_EXPORTER_OTLP_ENDPOINT` to export OpenTelemetry traces and metrics. See [Observability](./observability.md).

## `vizier shutdown`

```sh
vizier shutdown [-c <PATH>]
```

Loads the same config to find the workspace, then sends `Exit` over the command socket: the Unix socket `<workspace>/.runtime/.vizier.sock`, or on Windows a named pipe `\\.\pipe\vizier-<hash of the workspace path>`. Errors if no instance is running there. Works for both foreground and detached instances.

## `vizier cleanup`

```sh
vizier cleanup [--dry-run] [-c <PATH>]
```

| Flag | Description |
|------|-------------|
| `--dry-run` | Says what would be removed, and removes nothing. |
| `-c, --config <PATH>` | The config of the running instance, to find its command socket. |

Asks the running instance to clean up once, straight away, with the periods under [`vizier.cleanup`](./main-config.md#cleanup). The automatic schedule doesn't move. It prints what was removed:

```text
conversations deleted: 12
messages trimmed: 3,402
conversations with files cleared: 40
files removed: 118 (2.3 GB)
```

With `--dry-run` the same counts follow `Would remove (nothing was deleted):`. Chats skipped, and why, are listed after the counts; errors go to stderr and make the command fail.

It fails when no instance is running, when `vizier.cleanup` is not set, or when a cleanup is already running. A run stops after five minutes; what is left carries on at the next run.

## `vizier onboard`

```sh
vizier onboard [-p <PATH>]
```

| Flag | Description |
|------|-------------|
| `-p, --path <PATH>` | Workspace directory (prompted if omitted; `~` is expanded). `.vizier.yaml` is written there. |

Prompts for: HTTP port, JWT secret (random default), worker threads, WebSocket idle timeout. Shows a preview and asks to confirm before writing. Storage is always SQLite; providers are connected in the WebUI (Settings › Providers) or through their environment variables.

It does **not** create users, providers or agents — do that in the WebUI after `vizier run`. Embedding is configured per agent, not here.

## `vizier storage`

```sh
vizier storage migrate --workspace <SOURCE> [-c <DEST_CONFIG>] \
  [--storage postgres] [--objects local|s3] [--reset-destination]
```

Copies a stopped SQLite/local workspace into PostgreSQL and the configured file backend. The PostgreSQL URL and S3 credentials come from environment variables, never arguments. Progress and errors go to stderr; success prints one JSON report to stdout. Exit `0` means complete, `1` means failed but resumable, and `2` means refused without changing the destination. A completed source fingerprint is refused unless `--reset-destination` is passed. See [Moving an existing workspace](./storage-shell.md#moving-an-existing-workspace).

## `vizier agent`

```sh
vizier agent [-c <PATH>] ps
```

| Subcommand | Description |
|------------|-------------|
| `ps` | Lists every agent process with `online`/`offline` status, via the command socket of the running instance |

There is no `agent create`/`delete` — agents are managed in the WebUI or via `/api/v1/agents`.

## `vizier skill`

Manages skill packages on disk. Uses the config resolution above to find the workspace (`<workspace>/skills/` or `<workspace>/agents/<id>/skills/`). Requires `git` for registry and git sources. See [Skills](./skills.md).

```sh
vizier skill install <SOURCE> [-a <AGENT_ID>]
vizier skill list
vizier skill uninstall <SLUG> [-a <AGENT_ID>]
vizier skill update <SLUG>
```

| Command | Description |
|---------|-------------|
| `install <SOURCE>` | `SOURCE` detection: `http(s)://…` or `*.git` → git clone; `owner/repo` → `https://github.com/owner/repo.git`; `./path` or `/path` → local copy; bare `slug` → sparse-checkout of `skills/<slug>` from the registry `https://github.com/vizier-lab/vizier.git`. `-a` installs into an agent's private skills dir instead of the global one. |
| `list` | Global skills: name, description, version |
| `uninstall <SLUG>` | Remove the skill directory (`-a` for an agent-scoped skill) |
| `update <SLUG>` | Re-install from the registry. Only works for skills whose `.meta.json` says `source: registry` |

## Docker

The image (`blinfoldking/vizier`, also `ghcr.io/vizier-lab/vizier`) runs `vizier run` config-less by default. `docker-entrypoint.sh` translates env vars to flags and `exec`s the binary so signals propagate.

| Env var | Maps to | Default |
|---------|---------|---------|
| `VIZIER_CONFIG` | `-c` | unset (config-less) |
| `VIZIER_DATA_DIR` / `VIZIER_WORKSPACE` | `--data-dir` | `/data` (`$HOME/.vizier` links to it): mount a volume there |
| `VIZIER_PORT` | `--port` | `9999` |
| `VIZIER_STORAGE` | `--storage` | `sqlite` |
| `VIZIER_OBJECTS` | `--objects` | `local` |
| `VIZIER_ROLE` | `--role` | `all` |
| `VIZIER_BUS_TOKEN` / `VIZIER_BUS_TOKEN_FILE` | the vizier bus's shared secret (no flag: never on the command line) | unset |
| `VIZIER_WORKERS` | `--workers` | `4` |
| `VIZIER_WS_IDLE_TIMEOUT` | `--ws-idle-timeout` | `300` |
| `VIZIER_MAX_UPLOAD_MB` | `--max-upload-mb` | `25` |
| `VIZIER_SHUTDOWN_GRACE` | `--shutdown-grace` | `30` (a cluster worker waits at least `fleet.drain_deadline` plus 5 s) |
| `VIZIER_CATALOGUE_REFRESH` | `--catalogue-refresh` | `true` |
| `VIZIER_CATALOGUE_TTL` | `--catalogue-ttl` | `24h` |
| `VIZIER_BASE_URL` | `--base-url` | unset |
| `VIZIER_JWT_SECRET` | env read by the default config | generated on the first start and kept in `<workspace>/.runtime/jwt.key`. In a cluster, set the same value on every node |
| `VIZIER_EXTRA_ARGS` | appended verbatim | unset |
| `RUST_LOG` | logging filter | unset |
| `OTEL_EXPORTER_OTLP_ENDPOINT` (and other `OTEL_*`) | read directly, see [Observability](./observability.md) | unset (export off) |

Any extra arguments after `run` are appended last (they win). Any other first argument (`shutdown`, `agent ps`, `skill …`) is passed straight through with no env translation.

```sh
# config-less, persisted
docker run -p 9999:9999 -v vizier-data:/data blinfoldking/vizier

# with a config file
docker run -p 9999:9999 -v $PWD/.vizier.yaml:/cfg.yaml -e VIZIER_CONFIG=/cfg.yaml blinfoldking/vizier

# passthrough
docker exec vizier vizier agent ps
```

A sample `docker-compose.yaml` ships in the repository.
