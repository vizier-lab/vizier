# Contract: build capabilities

## `GET /api/v1/utils/capabilities`

Public (no authentication): it holds nothing sensitive and the login page may read it. Same path as today; fields only added.

```json
{
  "status": 200,
  "message": "ok",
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

- `features`: sorted capability names of this build.
- `flavour`: `full` (every optional flag), `default` (the shipped default build), or `custom`.
- `apps`: unchanged meaning.
- The desktop app answers the same through its `api` IPC command, with the desktop build's features.

## Capability names

The first `-` of a Cargo flag becomes `/`.

| Cargo flag | Capability | Gates |
|---|---|---|
| `channel-discord` | `channel/discord` | Discord integration kind |
| `channel-telegram` | `channel/telegram` | Telegram integration kind |
| `channel-whatsapp` | `channel/whatsapp` | WhatsApp integration kind |
| `provider-media` | `provider/media` | TTS, STT, voice, live voice, media model settings |
| `addon-docker` | `addon/docker` | Docker shell option |
| `addon-documents` | `addon/documents` | document tools |
| `addon-searxng` | `addon/searxng` | SearXNG addon |
| `addon-metavizier` | `addon/metavizier` | Metavizier addon |
| `telemetry` | `telemetry` | telemetry settings |
| `gateway-grpc` | `gateway/grpc` | — (reported only) |
| `bus-nats` | `bus/nats` | — (reported only) |
| `role-*` | `role/*` | — (reported only) |

`utoipa`, `subapp` and `full` are not capabilities (`subapp` is reported through `apps`). A test fails when a flag in `vizier-core`'s or the binary's `[features]` has no row and is not on that exclusion list.

## Refusal

A create or update that needs a missing capability is refused in `core::service` (so REST, gRPC and the desktop IPC agree):

```json
{
  "status": 422,
  "message": "this build has no addon/docker; rebuild with the addon-docker feature",
  "code": "capability_unavailable",
  "data": { "capability": "addon/docker", "flag": "addon-docker" }
}
```

Requirements are declared next to what needs them (an integration kind declares its capability; agent config fields declare theirs through one table in the service), never by matching on kind ids.

## WebUI

- `stores/capabilities.ts`: `features: string[]`, `has(name)`, loaded once at startup through the transport seam; a server that does not send `features` counts as having everything (today's behaviour).
- `useCapability(name): boolean`.
- Hidden means not rendered: no disabled placeholder, no "not available" note.
- Gated areas (from the audit; final list recorded in tasks.md): agent form shell choice (Docker), voice/TTS/STT and live voice controls, document tools, integration kind picker and addon list (Discord, Telegram, WhatsApp, SearXNG, Metavizier), provider media settings, telemetry settings. Lists already driven by the server (integration kinds, tool categories, provider catalogue) are confirmed rather than changed.
