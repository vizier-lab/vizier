# Data Model: Export and Import Agents

Nothing new is stored in the database except one channel kind (`Imported`) for imported conversations. The entities below are the file's contents and the values that pass between the WebUI, the CLI and core. The file format itself is in [contracts/file-format.md](contracts/file-format.md).

## Vizierfile (`agent_file::Vizierfile`)

The readable definition of one agent. Serialized as YAML.

| Field | Type | Notes |
|---|---|---|
| `format` | u32 | `1`. A higher value is refused. |
| `vizier_version` | string | The writing install's version, e.g. `"0.18.3"`. |
| `agent` | `AgentDefinition` | See below. |
| `skills` | list of `SkillDefinition` | Name, description, body and resource files (text), as the agent's skill folder holds them. |
| `functions` | list of `FunctionDefinition` | Each custom tool's key, name, description, category, enabled flag and current source. No versions or log. |
| `requires` | `Requirements` | See below. |
| `schedules` | list of `ScheduleDefinition`, optional | Present only when chosen at export. |
| `triggers` | list of `TriggerDefinition`, optional | Present only when chosen at export. |

Unknown keys at any level are collected while reading, never an error (R12). They become the "settings this version doesn't know" note.

### AgentDefinition

These are the `AgentConfig` fields that describe the agent and not the install:

- `id` (suggested ID), `name`, `description`
- `profile` (face), with the avatar inlined as a data URL when it is an uploaded file
- `system_prompt`, `model` (provider id + model), `thinking_depth`
- `checkpoint_threshold`, `tools` (`AgentToolsConfig`), `reflection_enabled`, `dream_*`
- `embedding`, `indexer`, `chunking`, `limits`, `auto_context`, `completion_retry`

**Never written**: `owner_id`, `shared_to`, `avatar_url` pointing at this install, the legacy `core`, or any field holding a credential. A provider's key lives in the provider settings, not the agent, so it can't appear here either.

### Requirements

| Field | Type | Notes |
|---|---|---|
| `model` | `{ provider, model, purpose }` | Always present. Met if that provider is connected here. |
| `integrations` | list of `IntegrationRequirement` | |
| `secrets` | list of `SecretRequirement` | |

**IntegrationRequirement**

| Field | Notes |
|---|---|
| `name` | Unique within the file, e.g. `brave`, `discord`, `github`. Requirements are referred to by this name. |
| `kind` | The integration kind id, e.g. `addon/brave-search`, `channel/discord`, `mcp/stdio`. |
| `family` | `addon`, `channel` or `mcp`. Decides which page section lists it. |
| `purpose` | Optional text. |
| `needed` | bool, default `true`. Optional ones may be left unset (FR-020). |
| `settings` | The stored settings minus every `FieldType::Secret` path of the kind (R3). |
| `needs` | The secret paths removed, e.g. `["api_key"]`. What the set-up form asks for. |
| `used_by` | Optional: names of functions or triggers that use it, so a role limit that leaves those out also drops this (FR-021). |

**SecretRequirement**: `name` (as `SecretRecord.name`), `purpose` (its description), `needed`, `used_by`.

### ScheduleDefinition

`slug`, `title`, `instruction`, `schedule` (cron or one-time), `active` (bool). A one-time schedule in the past is imported off.

### TriggerDefinition

`slug`, `kind` (webhook or monitor), `instruction`, `settings` minus secret fields, `active`, `overlap`, `hourly_limit`, `cooldown`, `triage`, `summary_hours`, and `uses` (integration requirement names).

**Never written**: `delivers_to`, `awaiting_approval`, the webhook's address or secret, its events and runs.

## Manifest (`agent_file::Manifest`), `.vz` only

| Field | Type |
|---|---|
| `format` | u32 |
| `vizier_version` | string |
| `written_at` | RFC 3339 with offset, written through `time::stored` |
| `agent_name` | string, for the import page's facts before parsing the Vizierfile |
| `parts` | map of `Part` to `{ count, bytes }` |
| `files` | map of path to SHA-256 (hex), every file but `manifest.json` itself |

## Part (`agent_file::Part`)

`memories | journal | artifacts | history`, written lowercase. Schedules and triggers aren't parts: they live in the Vizierfile (spec: the Vizierfile holds them "when chosen").

| Part | Files | Count means |
|---|---|---|
| `memories` | `memory/<bundle>/<path>.md` | documents, `core/soul` included |
| `journal` | `journal/entries.jsonl` | learning entries |
| `artifacts` | `artifacts/<name>/{artifact.json,content}` | artifacts, latest version each |
| `history` | `history/<n>.jsonl`, `chat-files/<n>` | conversations |

**Journal line**: `{ id, at, kind, title, body, reviewed }`. The id is re-made on import and links from memory history to the entry are not kept.

**Artifact `artifact.json`**: `{ name, title, mime_type, description, created_at, updated_at }`. No artifact ids, session ids or references.

**History file**: a first line `{ title, started_at, channel_label, files? }`, then one line per message: `{ at, role, author, content, files? }`. `author` is a display name or `null` for the agent. Tool calls and thinking are left out. A voice message is its transcript, with the recording as its file.

**Chat files**: always go with the history. A message's `files` are `{ name, file }`; the first line's are every file the conversation holds, `{ name, mime_type, added_at, sender, message, file }`, `message` being the index of the message it came with. `file` is a path under `chat-files/`, outside `history/` so an older Vizier still imports the words. A file whose bytes were already cleaned up is left out.

## Export request (`agent_file::ExportRequest`)

`agent_id`, `parts: Set<Part>`, `schedules: bool`, `triggers: bool`, `form: Archive | Vizierfile | Unpacked(dir)`. `Vizierfile` is allowed only when `parts` is empty. `Unpacked` is CLI-only.

## Export summary (`agent_file::ExportSummary`)

What the dialog shows (story 1):

- for each `Part`, and for schedules and triggers: `{ count, bytes }`
- `history_allowed: bool`, false without `agents:share_conversations`, with its `history_reason`
- `other_authors: u32`, the number of people other than the caller who wrote in the agent's chats
- `file_name` for the current choice

## Import plan (`agent_file::ImportPlan`)

The answer to `inspect`, and what the CLI's dry run prints.

| Field | Notes |
|---|---|
| `file` | `{ name, bytes, form (archive/vizierfile/folder), vizier_version, written_at? }` |
| `agent` | A `CreateAgentRequest` prefilled from the Vizierfile, with the ID suggested free (`pele`, `pele-2`, …). |
| `parts` | list of `{ part, count, bytes }` the file holds. |
| `requirements` | Each requirement with `state`: `met`, `needs_key` (with `needs` paths), `needs_value`, `provider_not_connected`. Integrations carry their prefilled settings. |
| `schedules`, `triggers` | As in the Vizierfile, each with its `active`. |
| `left_out` | list of `{ what, name, reason }`. `reason` is one of: `role_shell`, `role_functions`, `role_secrets`, `role_integrations`, `role_public_webhooks`, `kind_unavailable`, `kind_turned_off`. Requirements whose every `used_by` is left out are dropped from `requirements`. |
| `notes` | `newer_vizier { version, unknown_keys }` when needed. |

## Import choices (`agent_file::ImportChoices`)

Sent with `create`, together with the file.

| Field | Notes |
|---|---|
| `agent` | The page's edited `CreateAgentRequest`. The same validation as Custom. |
| `parts` | Parts to keep. |
| `schedules`, `triggers` | `slug → active` for each one kept. A slug left out isn't imported. |
| `integrations` | `name → { keys: map<path,string>, settings?: overrides }` or `name → removed`. |
| `secrets` | `name → value` or `name → removed` (optional only). |

### Validation (create)

1. The file passes the same check as `inspect`.
2. `agent` passes `agents::create`'s checks (embedding, profile, capabilities, `agents:create`, shell). The ID must be free and not reserved.
3. Every requirement with `needed: true` that isn't left out has a value: each `needs` path is filled, each secret has a value, and the model is connected.
4. Nothing kept is something `inspect` would leave out (FR-031).
5. A failure answers a `ServiceError` naming the first problem with a field path (`requirements.github.api_key`), so the page can scroll to it the way Custom does.

## State transitions: one import

```text
picked ──inspect──▶ checked (WebUI holds file + plan; server holds nothing)
   │                    │
   └─ refused           ├─ person leaves ──▶ forgotten
                        └─ Create ──▶ reserving ──▶ staging ──▶ creating ──▶ activating ──▶ created
                                         │             │           │             │
                                         └─────────────┴───────────┴─────────────┴──▶ purged (nothing left) ──▶ page back with reason
```

## Imported channel kind

`VizierChannelId::Imported { n }`: a conversation brought in from a file. Its `retention()` is `Whole`. Reflection never picks it up, because its `learning_progress` row is written as read to the end. Its session belongs to the importer. No channel reader or sender exists for it, so it can be read but not continued.
