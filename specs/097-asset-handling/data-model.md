# Data Model: Safe and Fast Asset Handling

No database schema change.

## Blob keys

| Key | Content | Removed when |
|---|---|---|
| `uploads/<file_id>/<name>` | an upload, never changed | nothing references it |
| `artifacts/<agent>/<artifact>/content.v<n>` | one artifact version | replaced or deleted |
| `previews/uploads/<file_id>/<size>` | preview of an upload | with the upload |
| `previews/artifacts/<agent>/<artifact>/content.v<n>/<size>` | preview of a version | with the version, artifact or agent |
| `staging/…` | retired | swept at startup (#82) |

Previews sit outside `uploads/<file_id>/` because the one object there is the file. `vizier storage migrate` skips them; they are made again.

## PreviewSize

| Value | Long edge | Used by |
|---|---|---|
| `card` | 480 px | cards, lists, message strips, upload tiles of stored files |
| `screen` | 2560 px | preview window, chat pictures, models |
| `model` | 2560 px, lower quality | models, only when `screen` is still over 3.75 MB; not offered over HTTP |

## Preview outcome

| Outcome | Meaning |
|---|---|
| `Made` | bytes plus type (`image/jpeg` or `image/png`) |
| `Original` | the source already fits, or is animated and `screen` was asked for |
| `None` | not a supported raster image, damaged, or over 128 megapixels |

## Upload limit

`uploads.max_mb: u64`, default 25, `0` for none. In code: `Option<u64>` bytes.

## A file in the composer

```text
attached ──send──▶ sending ──all bytes──▶ saving ──stored──▶ uploaded
   ▲                 │  │                   │
   │◀── cancel all ──┘  └──── error ────────┴──▶ failed ──send again──▶ sending
over limit: refused (never sent, removable)
```

- × removes one file in any state and calls off its upload.
- Cancel puts files that are not stored back to `attached`; stored ones stay `uploaded`.

## The message being sent

| State | Leaves when |
|---|---|
| `idle` | Send: every `attached` or `failed` file starts |
| `sending` | all files `uploaded`: the message goes. Any `failed`: `held`. Cancel: `idle` |
| `held` | Send retries failed files. Removing the last failed file: `idle` |

Text and files are kept in every state until the message goes. Refused files never hold it.
