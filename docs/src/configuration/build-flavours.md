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
| `role-all` | The five above: **the default**, and today's single node |

With `bus-nats` (the NATS bus) and `gateway-grpc` (the gRPC gateway's server), these are reported as
capabilities too: `role/gateway-http`, `role/gateway-grpc`, `role/worker`, `role/channels`,
`role/control`, `bus/nats` and `gateway/grpc`. `role-all` is an umbrella and is not reported itself.

They decide which roles a build *carries*. `vizier run --role <role>` refuses a role the binary does
not have, naming the flag to rebuild with. They do not remove any code yet: the role crates land with
[#166](https://github.com/vizier-lab/vizier/issues/166)–[#170](https://github.com/vizier-lab/vizier/issues/170),
and until then **`--role all` is the only role that runs** — every other one is refused with the
sub-issue that wires it in.

## What a client reads

`GET /api/v1/utils/capabilities` needs no sign-in: it holds nothing sensitive, and the sign-in page
may read it. The desktop app answers the same through its API command, with the desktop build's
features.

```json
{
  "status": 200,
  "message": null,
  "data": {
    "apps": false,
    "features": ["addon/docker", "addon/documents", "addon/metavizier", "addon/searxng",
                 "bus/nats", "channel/discord", "channel/telegram", "channel/whatsapp",
                 "gateway/grpc", "provider/media", "role/channels", "role/control",
                 "role/gateway-grpc", "role/gateway-http", "role/worker", "telemetry"],
    "version": "0.18.0",
    "flavour": "full"
  }
}
```

- `features`: the sorted capability names this build has.
- `flavour`: `full` (every optional flag), `default` (exactly the shipped default build) or `custom`.
- `apps`: whether this host runs agent apps.

The WebUI hides what the build cannot do, rendering nothing in its place:

| Capability | Hidden without it |
|---|---|
| `channel/discord`, `channel/telegram`, `channel/whatsapp` | The platform in a channel's **Add connection**, and the platform's row in **Connected accounts** (one that still holds an account stays, so it can be unlinked) |
| `provider/media` | Kokoro and Whisper in **Listen and speak**, and **Listen and speak** in Guided creation (Guided's voice is local) |
| `addon/documents`, `addon/searxng`, `addon/metavizier` | Their addons, which the server leaves out of `/integrations/kinds` |

A server that sends no `features` (one from before them) counts as having everything.

### Refusals

The server refuses what the build cannot run, whatever the client shows, over REST, gRPC and the
desktop app alike:

- creating or changing an integration whose kind the build left out (Discord without
  `channel-discord`, the Office addon without `addon-documents`, …);
- saving an agent with a Docker shell without `addon-docker`, or with Kokoro or Whisper switched on
  without `provider-media`. A setting the agent already had is not refused, so an agent moved to a
  leaner build can still be edited.

```json
{
  "status": 422,
  "message": "this build has no addon/docker; rebuild with the addon-docker feature",
  "code": "capability_unavailable",
  "data": { "capability": "addon/docker", "flag": "addon-docker" }
}
```

## What the default build includes

All of the flags above (`full`).

## Building a lean binary

`vizier` always enables `full` on the engine, so for a leaner server depend on `vizier-core`
directly and pick flags:

```sh
cargo build -p vizier-core --no-default-features --features channel-discord,addon-documents
```

The binary's roles are flags of their own, and each one must build alone (CI checks every one):

```sh
cargo build -p vizier --no-default-features --features role-worker
```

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
