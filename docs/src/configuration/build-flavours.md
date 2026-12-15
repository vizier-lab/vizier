# Build Flavours

> **Server edition.** These settings do not apply to the desktop app, which is configured in **Settings → Desktop**. See [Choose an Edition](../getting-started/editions.md).

Vizier ships one opinionated default build: the release binaries, the Docker image and the desktop
app turn every optional piece on. If you build from source you can leave pieces out and get a
smaller, faster-to-compile binary. Every optional piece is a Cargo feature of `vizier-core`; a flag
never changes the API shape, it only adds or removes a capability.

## Flags

| Flag | Adds | Optional dependencies pulled in | Runtime capability name |
|---|---|---|---|
| `channel-discord` | The Discord reader and its tools | `twilight-gateway`, `twilight-http`, `twilight-model`, `twilight-util` | `channel/discord` |
| `channel-telegram` | The Telegram reader and its tools | `teloxide` | `channel/telegram` |
| `channel-whatsapp` | The WhatsApp reader (unofficial, as a linked device) | `whatsapp-rust`, `wacore` | `channel/whatsapp` |
| `provider-media` | Local speech-to-text (Whisper) and text-to-speech (Kokoro); hosted speech providers work without it | `whisper-rs`, `any-tts`, `symphonia`, `symphonia-adapter-opus-rs`, `hound` | `provider/media` |
| `addon-docker` | The Docker shell backend | `bollard`, `indicatif` | `addon/docker` |
| `addon-documents` | The Office addon (PDF, Word, Excel) | `pdf-extract`, `docx-rs`, `calamine`, `rust_xlsxwriter`, `ironcalc` | `addon/documents` |
| `addon-searxng` | The SearXNG addon | none | `addon/searxng` |
| `addon-metavizier` | The Metavizier addon (an agent that manages other agents) | none | `addon/metavizier` |
| `utoipa` | OpenAPI schemas on the API types | `utoipa` | none |
| `telemetry` | OpenTelemetry trace export | `opentelemetry`, `tracing-opentelemetry` | `telemetry` |
| `subapp` | Agent apps, in the desktop app only | none | none (reported as `apps`) |
| `full` | Every flag above | | |

Cargo does not allow `/` in a feature name, so the flag is `addon-docker` and the runtime
capability name is `addon/docker`: the first `-` of the flag becomes `/`. `telemetry` has no `-` and
keeps its name. `utoipa`, `subapp` and `full` are not capabilities.

`default = []` for `vizier-core`, so an app that embeds the engine pays only for what it asks for.
The `vizier` binary and the desktop app depend on `vizier-core` with `full`.

### Live voice has no flag (since 2026-11-16)

Live voice is **compiled into every build** of the engine and the gateway. There is no
`provider-live-voice` in `vizier-core` and no `live-voice` in `vizier-http`: the flags were removed,
not renamed, because the capability pulled in **no dependency of its own** (`cargo tree -p vizier-core
--no-default-features -e normal --prefix none | sort -u` gives the same 625 crates with and without
it). A flag that buys no build saving only invites the question "why is this gated", which is the
question the project owner asked.

What turns live voice on for a person is the **per-agent `live_voice.enabled` setting**, off unless
it is configured. With it off, a `live_voice_start` is ignored **without closing the socket**, no
`live_voice` frame is ever emitted, and every existing chat and speech capability works exactly as
before (FR-041). The capability itself — what the row shows, what is stored — is
[Live Voice](./live-voice.md).

Because the tests are no longer behind a file-level `#![cfg]`, they run on every `cargo test`:

```sh
cargo test -p vizier-http          # the four live_voice_* binaries report 7 / 8 / 11 / 6
```

### The binary's role flags

The `vizier` binary carries one flag per Fleet role ([#161](https://github.com/vizier-lab/vizier/issues/161)):

| Flag | Adds |
|---|---|
| `role-gateway-http` | The HTTP gateway (REST, WebSocket, the WebUI) |
| `role-gateway-grpc` | The gRPC gateway |
| `role-worker` | The workers that run agents |
| `role-channels` | The chat channel readers |
| `role-control` | The scheduler and the other housekeeping |
| `role-bus` | Serving the vizier bus (`--role bus`, and the bus half of `--role master`) |
| `role-all` | The six above: **the default**, and today's single node |

With `bus-nats` (the NATS bus client), `bus-vizier` (the vizier bus client) and `gateway-grpc` (the
gRPC gateway's server), these are reported as capabilities too: `role/gateway-http`,
`role/gateway-grpc`, `role/worker`, `role/channels`, `role/control`, `role/bus`, `bus/nats`,
`bus/vizier` and `gateway/grpc`. `role-all` is an umbrella and is not reported itself. The default
build has them all.

They decide which roles a build *carries*. `vizier run --role <role>` refuses a role the binary does
not have, naming the flag to rebuild with. Every role runs as a cluster node (see
[Running a Cluster](../fleet/guide.md)); `master` needs `role-gateway-http`, `role-gateway-grpc`,
`role-channels`, `role-control` and `role-bus`.

## Building a lean binary

`vizier` always enables `full` on the engine, so for a leaner server depend on `vizier-core`
directly and pick flags:

```sh
cargo build -p vizier-core --no-default-features --features channel-discord,addon-documents
```

The binary's roles are flags of their own, and each one must build alone (CI checks every one).
A node that runs one role needs only that role and the bus it talks over:

| Node | Build |
|---|---|
| HTTP gateway | `--no-default-features --features role-gateway-http,bus-nats` |
| Worker | `--no-default-features --features role-worker,bus-nats` |
| Channels | `--no-default-features --features role-channels,bus-nats` |
| Control | `--no-default-features --features role-control,bus-nats` |
| Bus only | `--no-default-features --features role-bus` |
| Worker on the vizier bus | `--no-default-features --features role-worker,bus-vizier` |

```sh
cargo build -p vizier --release --no-default-features --features role-worker,bus-nats
```

The nodes of one cluster may differ in these binary flags, but every node must carry the same
engine flags (the table at the top): a worker without `addon-docker` could not run an agent that
uses it, so a node whose engine flags differ from the cluster's is refused at start.

Check one flag on its own the way CI does:

```sh
cargo test -p vizier-core --no-default-features --features addon-docker
```

## Renamed flags

Builds from source that name a flag directly (`--features`, or `features = [...]` in a
`Cargo.toml`) must use the new names:

| Old | New |
|---|---|
| `discord` | `channel-discord` |
| `telegram` | `channel-telegram` |
| `media` | `provider-media` |
| `docker-shell` | `addon-docker` |
| `documents` | `addon-documents` |
| `utoipa`, `telemetry`, `full` | unchanged |
