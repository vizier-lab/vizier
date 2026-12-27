# Data Model

New tables come as PostgreSQL migrations from `0036` and SQLite steps from version 7. Times go through `time::stored`. No table has a column that holds a whole object; JSON is used only where noted.

## Policy

### `connection_policy`
| Column | Notes |
|---|---|
| `id` | key |
| `subject_kind`, `subject` | `addon` + kind id, or `server` + global server id |
| `scope` | `all` or `chosen`; unique with the subject |
| `availability` | `default` or `required`; `available` is the absence of a row unless settings are held, then it is stored |
| `updated_by`, `updated_at` | |

### `connection_policy_agent`
`policy_id`, `agent_id`. Rows for `chosen` only. Deleted with the agent.

### `connection_policy_setting`
`policy_id`, `field`, `hold` (`default` or `locked`), `value` (JSON, open-ended by nature). A field left to agents has no row.

### `policy_opt_out`
`subject_kind`, `subject`, `agent_id`, `by`, `at`. An owner turned a default off. Ignored while it is required.

**Rules**
- *Off* is `integration_kind_off`, or `enabled = false` on a server. It can't coexist with `required`.
- A secret field's value is a `${global:secret:NAME}` reference, never a value.
- A shared secret locks each field marked `sent_to`; if the kind marks none, every field.
- `required` needs every required field held, and for a server no agent with one of its own by that name.
- For one agent: chosen over all, field by field; `required` from either wins.
- A server policy has no settings.

## Plugins

### `plugin`
| Column | Notes |
|---|---|
| `id` | the manifest's id, `[a-z][a-z0-9_]{1,31}` |
| `source_kind`, `source`, `subfolder`, `secret` | `git`, `archive`, `folder` or `link`; the name of a global secret for sign-in |
| `current`, `previous` | fingerprints of `plugin_version` |
| `enabled` | |
| `daily_cost`, `daily_calls` | limits; null when it asks no models |
| `installed_by`, `installed_at` | |

A removed plugin's row goes; agents' integrations and policies of its kind stay until deleted.

### `plugin_version`
`plugin_id`, `fingerprint` (key together), `version`, `commit`, `package_file` (blob key), `manifest` (JSON: always read whole), `approved_by`, `approved_at`.

### `plugin_setting`
`plugin_id`, `field`, `value`. Settings for the whole install. Secret fields hold references only.

### `plugin_install`
One attempt to install or update: `id`, `plugin_id` (once read), `source…`, `fingerprint`, `state`, `error`, `for_install` (the attempt that needed it), `started_by`, `updated_at`. Its output is a blob, capped at 1 MB.

```text
fetching → review → building → checking → ready → (row removed when turned on)
    └────────┴─────────┴──────────┴→ failed | cancelled
```
Approval names the fingerprint; one that no longer matches is refused. After a restart, `fetching`, `building` and `checking` become `failed`; `review` stays.

### `plugin_node`
`node`, `plugin_id`, `fingerprint`, `state` (`preparing`, `ready`, `failed`), `detail`, `at`. One row for each node that runs it.

### Health (in memory, published like channel health)
`off`, `preparing`, `starting`, `ready`, `restarting {again_at, failures}`, `failed`, `unmet {requirements}`, `waiting {plugin}`, `limit_reached`.

### `plugin_need`
`plugin_id`, `needs`, `range`, `optional`. Taken from the current manifest, so that "what needs this" is one query.

## Hooks

### `plugin_hook_order`
`point`, `guard`, `position`, `plugin_id`, `hook`. A hook without a row runs last in its group, by plugin id.

### `plugin_event`
`seq`, `at`, `plugin_id`, `hook`, `agent_id`, `point`, `tool`, `outcome` (`changed`, `denied`, `failed`, `dropped`), `reason`, `bytes_before`, `bytes_after`, `duration_ms`. No content. Kept 30 days. Not written for conversations that leave no record.

### `plugin_mark`
`id`, `history_uid`, `agent_id`, `channel`, `topic`, `plugin_id`, `audience` (`person`, `agent`, `both`), `text` (≤ 80 characters for a label, ≤ 2,000 for a note), `detail`, `read_at`. Deleted with the conversation.

### `ToolInvocationRecord.changes`
A list on each recorded call: `plugin`, `input_as_run`, `original_file`. An original kept by a hook is a session file. Absent on old records.

### `plugin_day`
`plugin_id`, `day`, `calls`, `cost`.

### Usage
`usage_event.plugin` (nullable) and activity `plugin`.

## Channels
`ChannelPlatform::Plugin(id)`, stored `plugin:<id>`. `VizierChannelId::Plugin { platform, chat }`. No new table: connections are `integration` rows, links are `platform_link` rows.

## WebUI

### `plugin_widget`
`user_id`, `plugin_id`, `widget`, `corner`, `dx`, `dy`, `collapsed`, `hidden`. Position is a corner and a distance, so it survives another window size.

### `plugin_webui`
`plugin_id`, `item`, `mode` (`choice`, `default`, `locked` for a look; `optional`, `required` for a widget). At most one look is `default` or `locked`.

## Record
Every change above writes an `install_integration_event` row in its transaction, with subjects `policy` and `plugin` and new actions (`installed`, `updated`, `went_back`, `removed`, `required`, …). The newest `seq` stays the revision agents compare.
