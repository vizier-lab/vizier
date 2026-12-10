# Contract: browser tools on CDP

The nine client tools (`webui/app/lib/clientTools/browser.ts`) keep their **names, input schemas and result shapes** (FR-017). Only how the app carries them out changes. A tool description changes only where behavior does: "can read inside frames" and "typing is real keyboard input".

| Tool | 075 (script) | 076 (CDP) |
|---|---|---|
| `browser_open` | Tauri window + navigate, script waits | Tauri window (with its `Cdp`) + `Page.navigate`; settle (R6) |
| `browser_go` | `history`/`location` via script | `Page.navigateToHistoryEntry` / `Page.reload` / `Page.navigate`; settle |
| `browser_read` | Script outline + refs | `Accessibility.getFullAXTree` per session + `DOM.describeNode`; same text format; password values omitted |
| `browser_act` | Synthetic events | `click`/`type`/`press`/`scroll`/`select` through `Input.*` (R5); refused on password nodes with the same `refused` result |
| `browser_wait` | Script polling for text or element | `settle` plus an AX query for the text or ref, polled on `DOM.documentUpdated` and lifecycle events, up to the limit |
| `browser_screenshot` | `picture/<os>.rs` | `Page.captureScreenshot` (png; `captureBeyondViewport` for full page); handed back as a file, as today |
| `browser_tabs` | Manager list | Unchanged (manager); tab titles and URLs from `Page.getNavigationHistory` |
| `browser_ask_person` | Hand-off state | Unchanged |
| `browser_close` | Close window | Unchanged; `Cdp::close` fails pending calls |

## Result additions (optional, so no shape breaks)

- `settled: bool` is kept as it is today.
- `frame: "<origin>"` may appear on outline entries inside another origin's frame, so the agent can tell where a field is. It is additive and optional.
