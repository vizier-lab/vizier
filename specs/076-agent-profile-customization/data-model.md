# Data Model: Agent Profile Customization

## AgentProfile

Stored on the agent's config as `profile`; absent means "all defaults". Each member is optional so an agent can set one thing and leave the rest.

| Field | Type | Values | Default when absent |
|---|---|---|---|
| `style` | enum | `sigil`, `beam`, `bauhaus`, `ring`, `pixel` | `sigil` |
| `color` | enum | `plain`, `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `purple`, `magenta` | `plain` |
| `seed` | string | 1 to 64 characters, any text | the agent's id |

Rules (service-side, `ServiceError::invalid` on refusal):

- `seed`, when present, is not empty after trimming and at most 64 characters. It is stored as given after trimming.
- Unknown `style` or `color` values are refused by deserialization (400), never stored.
- Nothing links the profile to the agent's id beyond the default seed: the id cannot change, so the default pattern is stable for the life of the agent.

The picture is not a member. It stays the existing `avatar_url` on the config (a file reference or empty); when set, it is what is drawn and the profile underneath is kept (spec: removing the picture restores the profile).

## What an agent's face is, resolved

A face is a pure function of four inputs; nothing about it is stored resolved.

```
face(profile, avatar_url, agent_id, viewer_theme, size) →
  if avatar_url                       → the picture
  else style  = profile.style  ?? sigil
       color  = profile.color  ?? plain
       seed   = profile.seed   ?? agent_id
       shade  = viewer_theme.agent[color]           (plain → none)
       dots   = lightest(theme) unless contrast(lightest, shade) < 3:1, then darkest(theme)
       sigil  → shade background, dots in `dots`, pattern = cells(seed)        (plain: ground background, ink dots)
       other  → boring-avatars(style, seed, tones(shade, theme))               (plain: grey tones from ink)
```

`cells(seed)` is the existing 8×8 mirrored rule on 32-bit FNV-1a, unchanged; with no seed it is `cells(agent_id)`.

## Where the profile appears on the wire

| Shape | Field | Notes |
|---|---|---|
| `AgentConfig` (stored) | `profile` | skipped when absent |
| `AgentSummary` (list and single) | `profile` | skipped when absent; everyone who may see the agent sees it |
| `AgentDetail` | `profile` | for Config |
| `CreateAgentRequest` | `profile` | optional; used by the creation dialog |
| `UpdateProfileRequest` (new) | `style`, `color`, `seed`, `avatar_url` | replaces all four (see the contract) |

## State and transitions

The profile has no lifecycle of its own and no states beyond "set" and "absent".

| Event | Effect |
|---|---|
| Agent created without a profile | `profile` absent: Plain sigil from the id |
| Agent created with a profile (dialog) | stored as sent |
| `PUT …/profile` | `profile` and `avatar_url` replaced; storage written; the agent is **not** rebuilt |
| Config form saved (`update`) | stored `profile` kept; stored `avatar_url` kept when the body omits it |
| Agent deleted | goes with its config |
| Picture removed | `avatar_url` cleared; `profile` unchanged, so the generated face returns as it was |

## The eight slots

`red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `purple`, `magenta`: the base16 accent hues in order. Each is a theme role (`agent/<slot>`, token `--vz-agent-<slot>`); the stored value is the slot name only. `plain` has no role: it is the existing ink-on-ground look.

## Not part of the model

People's faces, the agent id rules, the picture cropper, and any cross-client push of a profile change.
