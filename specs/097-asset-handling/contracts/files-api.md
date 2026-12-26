# Contract: Files API

All paths are under `/api/v1`. No operation is added.

## `POST /files/upload`

Signed in. Two bodies:

- `multipart/form-data` with one `file` part that has a file name. Streamed.
- `application/json` `{ "file": "<base64>", "filename": "a.png" }`. Kept for existing clients.

| Status | When |
|---|---|
| 201 | `{ file_id, filename, url }`, sent only after the bytes are durable |
| 400 | no file, no name, empty file, bad base64 |
| 413 | over the limit: `code: "file_too_large"`, message names the limit |

`Content-Length` over the limit is refused before reading. Otherwise the count is enforced while streaming. After a refusal, an error or a dropped connection, nothing is stored.

## `GET /files/{file_id}` and `GET /agents/{agent_id}/artifacts/{artifact_id}/content`

New optional query fields:

| Field | On | Meaning |
|---|---|---|
| `size` | both | `card` or `screen`: a preview, or the original when it already fits |
| `v` | artifacts | the version the caller expects; only affects caching |

With `size`, `415` and `code: "no_preview"` when none can be made. The client then falls back to what it shows today. Any other `size` is `400`. `Range` works on either form. Access rules are those of the original.

### Headers on every 200 and 206

| Header | Value |
|---|---|
| `X-Content-Type-Options` | `nosniff` |
| `Referrer-Policy` | `no-referrer` |
| `Content-Security-Policy` | `sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:; media-src 'self'`; PDF omits `sandbox` |
| `Content-Disposition` | `inline` for raster images, audio, video, PDF, `text/plain`; otherwise `attachment`. With the file name |
| `Cache-Control` | uploads, and artifacts whose `v` is current: `private, max-age=31536000, immutable`. Other artifact replies: `private, no-cache` |
| `ETag` | identifies the exact bytes, size included |
| `Vary` | `Authorization`, artifacts only |

A matching `If-None-Match` answers `304` with the same caching headers. Errors are `no-store`.

## `GET /utils/capabilities`

Adds `max_upload_bytes`: a number, or null for no limit. The API minor version rises.

## gRPC

`DownloadFile` and `GetAgentArtifactContent` gain the same fields. `UploadFile` enforces the limit. The proto is regenerated, never edited.

## Removed from the bus

Subject `files.cmd`, its request and reply kinds, and its entries in the `worker`, `gateway-http` and `gateway-grpc` role contracts.
