# Contract: HTTP

Under `/api/v1`, with a session. Handlers parse; `service::agent_file` decides. Additions only, so `API_VERSION` goes up one minor and the lock, the web client's types and the proto are regenerated. The gRPC service gets the same operation.

## `POST /agents/{agent_id}/export` (new, `agent_export_selected`)

```json
{
  "parts": ["memories", "artifacts"],
  "settings": true,
  "integrations": ["0b0c…"],
  "schedules": ["morning-brief"],
  "triggers": []
}
```

- Every field may be left out and then adds nothing: `{}` saves a Vizierfile with the definition only.
- **200**: the file, with the headers the `GET` sends.
- **400**: an unknown part.
- **403**, **404**: as the `GET`.
- **409** `export_items_gone`: `data.items` is `[{ "what": "integration" | "schedule" | "trigger", "id": "…" }]`. No file is made.

## `GET /agents/{agent_id}/export` (same parameters)

Every connection, all or none of the schedules and triggers. **Changed**: without parts, the Vizierfile no longer holds connection settings.

## `GET /agents/{agent_id}/export/summary` (added fields)

```json
{
  "definition_bytes": 18211,
  "integration_items": [
    { "id": "0b0c…", "name": "Brave Search", "detail": "Brave Search", "family": "addon", "enabled": true }
  ],
  "schedule_items": [
    { "id": "morning-brief", "name": "Morning brief", "detail": "0 8 * * * · morning-brief", "enabled": true }
  ],
  "trigger_items": [
    { "id": "new-booking", "name": "New booking", "detail": "Webhook · new-booking", "enabled": false }
  ]
}
```

## `POST /agents/import/inspect` and `POST /agents/import` (same shapes)

- `state: "needs_key"` with `missing` now also names required fields that aren't secret.
- `Keep.settings` satisfies those; `Keep.keys` still satisfies secrets, and any missing plain text field.
- **422** `requirement_unmet` names `requirements.<name>.<field>`. **422** `invalid` on `requirements.<name>` when the kind refuses the settings, where this was a 502.
