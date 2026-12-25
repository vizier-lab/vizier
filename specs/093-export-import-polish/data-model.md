# Data model: Export and import, item by item

No table, column or migration. The file format stays at version 1.

## ExportChoice (core)

| Field | Type | Default | Meaning |
|---|---|---|---|
| `parts` | list of Part | none | memories, journal, artifacts, history |
| `settings` | yes, no, or not said | not said | Ordinary settings of the connections. Not said: yes in a `.vz` that has parts, no in a Vizierfile |
| `integrations` | Pick | everything | by connection id |
| `schedules` | Pick | nothing | by slug |
| `triggers` | Pick | nothing | by slug |

**Pick**: everything · nothing · only these. Reads and writes as `true`, `false` or a list. An empty list is nothing.

**File type**

| Parts | Settings | Connections in the file | File |
|---|---|---|---|
| any | any | any | `.vz` |
| none | yes | one or more | `.vz` |
| none | yes | none | Vizierfile |
| none | no, or not said | any | Vizierfile |

**Rules**

- Every id in an "only these" must exist when the file is built, or the export is refused (`export_items_gone`).
- A repeated id counts once.
- `history` keeps its own permission check.

## ExportSummary (added fields)

| Field | Type | Notes |
|---|---|---|
| `integration_items` | list of ExportItem | ordered by family, then name |
| `schedule_items` | list of ExportItem | ordered by title |
| `trigger_items` | list of ExportItem | ordered by title |
| `definition_bytes` | number | the Vizierfile's size with everything in it: an upper estimate |

**ExportItem**

| Field | Notes |
|---|---|
| `id` | connection id, or slug |
| `name` | connection name, or title |
| `kind` | connections and triggers only: the kind's id, which the page names |
| `schedule` | schedules only: `{"cron": …}` or `{"at": …}`, which the page puts in words |
| `family` | connections only: `channel`, `addon`, `mcp` |
| `enabled` | on or off |

## IntegrationRequirement (in the file, same shape)

| | `.vz` with settings | `.vz` without settings, or a Vizierfile |
|---|---|---|
| `name`, `kind`, `family`, `enabled` | written | written |
| `settings` | ordinary settings, secrets removed | `{}` |
| `needs` | secret paths that held a value | the kind's required field names |

## Import, on the page

```text
        pick a file
 (none) ───────────▶ sending ──▶ checking ──▶ ready ──▶ creating ──▶ done
                        │            │          ▲          │
                        ▼            ▼          └──────────┘ refused: choices kept
                      failed ◀───────┘
                        │  try again (same file) or pick another
                        └──────────────▶ sending
```

- `sending` carries bytes sent, or nothing when unknown.
- `creating` starts with its own `sending` stage.
- Cancel in `sending` or `checking` forgets the file and leaves the page.

**Choices held until Create**: parts, connections, schedules and triggers kept (all, to start); keys and settings per connection; secret values; the agent's settings. They map to `ImportChoices` unchanged: a connection left out is `removed`, a schedule or trigger left out is absent, and one kept is sent with the on or off it has in the file.

**Set up lists**: the model if its provider isn't connected; each kept connection that misses something (research R8); each kept secret without a value. A secret used only by something left out isn't listed. Empty means the step is skipped.
