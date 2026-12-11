# Data Model: Metavizier Addon

## Permission

`metavizier` is added to `AVAILABLE_PERMISSIONS` (`storage/user.rs`) and to `access::perm`. No role gains it on upgrade; system roles pass every check already.

## RequestSender (on `VizierRequest`)

| Field | Type | Meaning |
|---|---|---|
| `user_id` | string | the authenticated Vizier user |
| `limited` | bool, default false | the message came with a scoped API key |

`VizierRequest.sender: Option<RequestSender>`, serde default, skipped when absent. Server-only: cleared in `stamp_on_receipt`, then set. Requests stored before this feature read as `None`, which is refused.

## Asker (on `ToolContext`, in memory)

| State | Set when | `person()` |
|---|---|---|
| Nobody (default) | unattended or handed-on work, or no sender | refused: nobody is asking |
| Person(id) | the opening request qualifies (research R2) | the id |
| Limited | the sender's key is scoped | refused: limited key |
| Several | a mid-turn message has a different sender, or none | refused: several people |

It also holds `answers: set_id → user_id` for question sets answered in this turn. Once refused, a turn stays refused.

## Integration kind

`IntegrationKind` gains `required_permission()` and `agents_may_install()` (research R4). `KindListing` gains `warning: Option<&'static str>`. The kinds response carries `required_permission` and `warning` when set.

The `metavizier` kind: family `addon`, no settings, one per agent (the existing addon rule).

## AgentPatch

Every field is optional; an absent one is left alone. For fields that may be empty, `null` clears.

`name`, `description`, `system_prompt`, `provider`, `model`, `thinking_depth`, `checkpoint_threshold`, `max_tokens`, `context_window`, `prompt_timeout`, `silent_read_initiative_chance`, `dream_enabled`, `dream_schedule`, `dream_provider`, `dream_model`, and `tools`: `fetch`, `http_client`, `tts`, `stt`, `read_image`, `image_gen` (on/off) with their settings, and `timeout`.

Not included: owner, sharing, face and picture, embedding and indexer (fixed after creation), and the legacy `shell` block (Shell is an addon).

Rules: the name is not blank; provider and model must be a pair that can be chosen; durations parse; numbers stay in the ranges the form allows.

## Deletion request (`StateStorage`)

Key `metavizier_deletion__{set_id}`:

| Field | Meaning |
|---|---|
| `asked_by` | user id |
| `via_agent_id` | the metavizier agent |
| `session` | the conversation |
| `agent_ids` | what may be deleted, 1 to 10 |

```text
requested ──yes, same person, same turn──> deleted agents, key removed
    ├──no / dismissed──────────────────> nothing deleted, key removed when the agent next reads it
    ├──answered by someone else────────> nothing deleted, refused
    └──never answered──────────────────> nothing deleted
```

## agent_change (new table, both backends)

| Column | Type | Meaning |
|---|---|---|
| `id` | text, key | uuid |
| `agent_id` | text | the agent changed |
| `agent_name` | text | its name at the time |
| `owner_id` | text, null | its owner at the time |
| `asked_by` | text | user id of the person asking |
| `asked_by_name` | text | their username at the time |
| `via_agent_id` | text | the metavizier agent |
| `via_agent_name` | text | its name at the time |
| `session` | text | conversation slug |
| `action` | text | `created`, `edited`, `deleted`, `integration_added`, `integration_edited`, `integration_removed` |
| `target` | text, null | the integration's name, for the last three |
| `fields` | text (JSON list) | names of the settings changed, never values |
| `at` | stored time | written through `time::stored` |

Indexes: `(owner_id, at)`, `(asked_by, at)`, `(agent_id, at)`. SQLite: `init_agent_change_schema`. PostgreSQL: `0023_agent_change.sql`. Rows outlive the agent. It is new, so there is nothing to migrate and no entry for #82. It does not advance in-flight work, so it needs no fence.

**Visible to**: `owner_id`, `asked_by`, and holders of `agents:manage_all`. Nobody else.

## Notification

Category `agent_changed`: one per change, `audience_user_id` = the owner, only when `asked_by` is someone else. Summary is built from names only. It links to `/settings/agent-changes?agent={id}`. Exempt, like `app_driver_lost`, from the visible-agents filter and the orphan purge.
