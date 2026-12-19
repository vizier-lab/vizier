# Contract: HTTP routes

Every route is under `/api/v1` and needs a session (`require_auth`). Handlers only parse and call `vizier_core::service::agent_file`, which does every check. Errors are the usual `ServiceError` JSON, `{ "error": code, "message": … }`, and an import error also carries `field` (see Validation in the data model).

The WebUI reaches these routes only through `webui/app/api/transport/`.

## `GET /agents/{id}/export/summary`

The Export dialog's figures.

- **Access**: `EditConfig` on the agent (owner, `agents:manage_all` or a system role). Otherwise 403, or 404 when the caller can't see the agent.
- **200**:

```json
{
  "parts": {
    "memories": { "count": 214, "bytes": 1832211 },
    "journal": { "count": 61, "bytes": 40211 },
    "artifacts": { "count": 12, "bytes": 3021933 },
    "history": { "count": 38, "bytes": 902113 }
  },
  "schedules": 2,
  "triggers": 1,
  "history_allowed": false,
  "history_reason": "role_share_conversations",
  "other_authors": 3
}
```

## `GET /agents/{id}/export`

Streams the file.

- **Query**:
  - `parts`: comma-separated `memories,journal,artifacts,history`. Empty means a Vizierfile.
  - `schedules=1`, `triggers=1`.
- **Access**: as the summary, and `history` also needs `agents:share_conversations` (403 `history_not_allowed`).
- **200**:
  - With parts: `Content-Type: application/zip` and `Content-Disposition: attachment; filename="pele.vz"`.
  - Without: `application/yaml` and `filename="Pele.Vizierfile"`.
- The response is streamed while it's written. The agent is neither paused nor restarted.

## `POST /agents/import/inspect`

- **Body**: `multipart/form-data`, a single `file` part holding the `.vz` or Vizierfile. The route's body limit is `MAX_IMPORT_BYTES` (8 GiB, the format's total), and the upload is spooled to a temp file.
- **Access**: `agents:create`. Otherwise 403.
- **200**: an `ImportPlan` (data model).
- **422** `file_unreadable`, with `reason`:
  - `not_vizier`: not a zip or Vizierfile.
  - `damaged`: a checksum, count or limit failed. `message` names the entry.
  - `newer_format`: `message` asks to update Vizier.
  - `unsafe_path`.
- Nothing is written in any case.

## `POST /agents/import`

- **Body**: `multipart/form-data`:
  - `file`: the same file again.
  - `choices`: JSON `ImportChoices`.
- **Access**: as inspect, plus each check in research R6.
- **200**: `AgentSaved`, the same body `POST /agents` answers, with `warnings`. The WebUI's `useCreate` treats it exactly as a create.
- **409** `id_taken`: the ID belongs to an agent, or another import is using it right now (`field: "agent.agent_id"`).
- **422**:
  - `requirement_unmet` (`field: "requirements.<name>[.<path>]"`)
  - `not_allowed` (`field` names the kept item the role can't give)
  - `file_unreadable` as above
  - `invalid` (any of `agents::create`'s validation errors, with their field)
- **500/502** `import_failed`: a step failed after staging began. `message` gives the reason ("the provider refused the key"). Nothing of the import remains.

## OpenAPI

All four routes are registered under the `utoipa` feature. The import routes declare their multipart bodies. `///` text on `ImportPlan`, `ImportChoices` and `ExportSummary` is user-facing and kept accurate.
