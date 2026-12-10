# Contract: live frames to the card

Between `app/src-tauri/src/browser/live.rs` and `webui/app/lib/browser/live.ts`. The `browser_watch` command and its Tauri `Channel` stay. Only the frame message changes.

## Command

`browser_watch { conversation, agent, width, height }`

- `width` and `height` are the card's size in CSS pixels. The app multiplies them by the device pixel ratio for `maxWidth`/`maxHeight`.
- **Size changes**: a new `browser_watch` with a new size restarts the screencast. The generation rule keeps the old watch's stop from ending the new one.

## Messages on the channel

| `type` | Fields | When |
|---|---|---|
| `frame` | `jpeg` (base64), `width`, `height`, `scroll: {x, y}`, `at` (ms) | Each `Page.screencastFrame`. The app acks Chromium after the channel send returns, so frames never pile up |
| `action` | as in 075 | The agent's last action, with its quad (R5) |
| `state` | as in 075 | Browser and hand-off state changes |
| `closed` | as in 075 | The browser closed |

The 075 `frame` message carried a PNG/JPEG picture on a timer. The new one has the same `type`, plus `scroll` and `at`. `live.ts` ignores fields it does not know, so the card works with either during development.

## Guarantees

- No `frame` while the page is still.
- A frame reflects a paint within 200 ms (SC-004).
- Frames are never written to disk or to the database.
