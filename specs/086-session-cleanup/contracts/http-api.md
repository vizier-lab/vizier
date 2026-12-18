# HTTP contract: cleanup settings

Routes under `/api/v1/cleanup`, in `vizier-http/src/api/v1/cleanup.rs`, thin over `vizier_core::service::cleanup`. Every route needs `settings:cleanup`; without it: `403` with `{ "permission": "settings:cleanup" }`, the shape `install_integrations` uses. Served the same through the network router and the desktop dispatcher (conformance group `cleanup`).

## GET /api/v1/cleanup

```json
{
  "source": "config_file" | "settings",
  "settings": { "conversations": 90 | null, "files": 30 | null },
  "next_runs": { "conversations": "2027-03-18T10:00:00+07:00" | null, "files": null },
  "running": false,
  "last_run": { ...CleanupRun... } | null
}
```

## PUT /api/v1/cleanup

Body: `{ "conversations": 90 | null, "files": 30 | null }`.

- `200`: the same body as GET, with the new countdown.
- `409 managed_by_config`: the source is `config_file`.
- `400`: a value outside 1–3650.

## POST /api/v1/cleanup/preview

Body: `{ "conversations": 90 | null, "files": 30 | null }` (optional; defaults to the current settings, so the page can preview unsaved values).

`200`: a CleanupPreview. Read-only.

## POST /api/v1/cleanup/run

Body: optional settings as for preview (defaults to current).

- `200`: the CleanupRun when it finishes. A run stops within its time budget, so the reply always comes.
- `409 in_progress`: a run is already going.
- `400 nothing_to_clean`: both values are null.

A run started here records `trigger: "webui"` and `started_by`. It does not change `next_runs`.

## Errors

These are new `ServiceError` kinds, mapped one to one in `vizier-http/src/error.rs`:

- `ManagedByConfig` → 409
- `CleanupInProgress` → 409
