# Data Model: Chromium Desktop Engine

No database tables change. Everything below lives in the desktop app's memory or in files under the OS cache or the workspace's `.runtime/`.

## CdpSession (in memory, one per agent webview)

| Field | Meaning |
|---|---|
| `webview` | The Tauri webview it talks to (`browser-<n>`) |
| `pending` | `message id → oneshot` for calls awaiting a `MethodResult`. Ids come only from `allocate_devtools_message_id` |
| `events` | A broadcast of `{session_id?, method, params}` |
| `frames` | `session id → frame id`, for out-of-process frames attached by `Target.setAutoAttach` |
| `inflight` | Requests in flight for settling (R6), keyed by request id; long-lived requests (WebSocket, event streams) excluded |

**Lifecycle**: created when the window is built, before its first navigation. All pending calls fail with `closed` when the window closes. A call that outlives its limit fails with `timeout`, and its late result is dropped.

## ElementRef (in memory, per browser)

| Field | Meaning |
|---|---|
| `ref` | What the model sees (`e12`); counter only rises within a browser (075 rule) |
| `session` | The frame session the node belongs to, or the page |
| `backend_node_id` | Chromium's stable node id |
| `password` | True if the node is a password field: no value read, no typing |

**Rules**: a ref whose node is gone answers `stale`, as today. Refs are dropped with the browser, never reused.

## ScreencastWatch (in memory, per watched browser; replaces 075's `Watch` frame fields)

| Field | Meaning |
|---|---|
| `channel` | The Tauri channel to the card |
| `generation` | As today: a late stop never ends a newer watch |
| `size` | Requested max width × height (card size × device pixel ratio) |
| `awaiting_ack` | A frame is out. The next one comes only after the ack is sent to Chromium |

**State**: `idle → streaming` on the first watcher (`Page.startScreencast`), `streaming → idle` when the last one leaves or the window closes (`Page.stopScreencast`).

## Agent browser profile (files)

`<OS app cache>/rs.vizier.app/cef/agents/<workspace key>/<agent id>/`

- **`workspace key`**: a stable hash of the canonical workspace path.
- **Removed by** Forget sign-ins, removing the addon, deleting the agent, or the periodic sweep, as in 075.

## Notices (file)

`<workspace>/.runtime/notices.json`, for example `{"engine-chromium-signins": true, "unsandboxed": true}`

- **A key is written** once its notice has been shown.
- **Missing or unreadable file**: every notice not yet shown is shown again, which is harmless.

## Legacy profiles (removed once)

- `<workspace>/.runtime/browser/` (WebKit and WebView2 profiles).
- On macOS, the per-agent WebKit data stores.
- Deleted in the background on the first start. A failure is logged and retried at the next start (#82).
