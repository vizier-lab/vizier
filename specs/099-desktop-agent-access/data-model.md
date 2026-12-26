# Data Model

## Agent access (`desktop.json`, `agent_access`)

| Field | Type | Missing means |
|---|---|---|
| `browser` | bool | `true` |
| `companion` | bool | `true` |
| `level` | `point` \| `click` \| `borrow` | not decided yet: see R8 |

- One per install, for every account.
- File missing, or without this object: the defaults above. File damaged: both `false`.
- An older app keeps the object it doesn't know, through `DesktopSettings::extra`.

| Level | `click_and_type` | `borrow_input` |
|---|---|---|
| `point` | no | no |
| `click` | yes | no |
| `borrow` | yes | yes |

Reading an old addon: `click_and_type: false` is `point`, whatever `borrow_input` says; `borrow_input: false` alone is `click`; otherwise `borrow`.

| Change | Effect |
|---|---|
| `browser` off | every agent browser closes; a call in progress ends with `not_allowed`; profiles stay |
| `companion` off | the session ends, as with Escape |
| `level` lowered | applies to the open session at once; from `borrow`, the step in progress stops and the mouse is given back |
| anything on or raised | from the next message; consents are asked as before |

## Saved browser (not stored; read from the profile folders)

| Field | Meaning |
|---|---|
| `agent_id` | an existing agent of the active account |
| `last_used` | newest change time found (R10) |

Listed newest first. Gone after Forget, or when the agent is deleted.

## Sentence extras (on `live_voice_utterance_end`)

| Field | Same as on a typed message | Kept for later sentences |
|---|---|---|
| `client_tools`, `client_categories`, `client_context` | yes | yes, as a fallback (R2) |
| `model_override`, `effort_override` | yes | no |
| `attachments` | yes, uploads only | no |
| `metadata` | yes, `replying_to` | no |

For a key limited to live voice, only `client_context` is read, as today.
