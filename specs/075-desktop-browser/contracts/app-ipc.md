# Contract: The desktop app's browser commands

Between the desktop WebUI and `app/src-tauri`. Only `webui/app/api/transport/tauri.ts` calls these (the transport seam). Over HTTP (the server, or web access) `transport.desktop.browser` is absent.

All commands are refused unless they come from the `main` window. The invoke guard refuses every command from a `browser-*` webview (research R5).

## Commands

| Command | Arguments | Returns |
|---|---|---|
| `browser_call` | `{ agentId, topicId, tool, args }` | `{ ok: <result> }` or `{ error: "<code>: <message>" }`. `tool` is one of the nine in `browser-tools.md`, without the category. A result that carries a picture or a finished download also carries `blobs: [{ name, mime, base64, see }]` for the WebUI to upload (`client-tool-files.md`). |
| `browser_watch` | `{ agentId, topicId, frames: Channel }` | `{ watching: bool, watch: number or null }`: `watching` is false if this conversation has no open browser. Frames arrive on the channel until `browser_unwatch` names the watch, another watch replaces it, or the browser closes. |
| `browser_unwatch` | `{ agentId, topicId, watch }` | — |
| `browser_status` | `{ agentId, topicId }` | `{ open, state, page, tabs }`, or `{ open: false }` |
| `browser_take_over` | `{ agentId, topicId }` | `{ shown: true }`: the person drives. Where the app docks (Windows), nothing is shown until `browser_dock`; elsewhere the current tab's window is shown and focused. |
| `browser_dock` | `{ agentId, topicId, area: { x, y, width, height, radius } }` | — : lays the current tab's window over `area`, in physical pixels of the main window's content, its bottom corners rounded by `radius`. Called again when the area changes. Ignored unless the person drives. |
| `browser_undock` | `{ agentId, topicId }` | — : hides the docked window; the person still drives. |
| `browser_hand_back` | `{ agentId, topicId }` | `{ page }`: hides the window |
| `browser_close` | `{ agentId, topicId }` | — |
| `browser_forget_signins` | `{ agentId }` | `{ closed: <count> }`: closes the agent's browsers, deletes its profile folder (FR-019a) |

## Frames on the watch channel

```json
{ "kind": "frame", "jpeg": "<base64>", "w": 1000, "h": 640, "at": "2026-12-07T14:06:12.120+07:00" }
{ "kind": "action", "call_id": "6f1c…", "action": "type", "target": { "x": 412, "y": 118, "w": 196, "h": 34 } }
{ "kind": "state", "state": "working" | "waiting" | "driving" | "idle" | "closed", "page": { "url": "…", "title": "…", "tab": "t1" }, "tabs": 2, "docks": true }
```

- `action` frames draw the cursor or highlight on the Working card (FR-025). The WebUI writes the caption itself from the call's arguments (looked up by `call_id`), in the trail's wording.
- `state` frames drive the card's state and header (FR-026).
- `docks` (also in `browser_status`) says take over shows the browser inside the app.
- A window of its own that the person closes by hand while driving counts as hand back.
