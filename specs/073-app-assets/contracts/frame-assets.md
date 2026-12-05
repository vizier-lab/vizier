# Contract: loading assets in the app frame

## Frame ticket (changed)

`GET /api/v1/apps/{app_id}/frame-ticket[?version=N]` → `{ "path": "/ui-frames/{ticket}/", "expires_at": … }`

The path now ends in `/`, so relative URLs in the page resolve under it. `GET /ui-frames/{ticket}` (no slash) still serves the same document; reply-page tickets are unchanged.

## Asset route (new)

`GET /api/v1/ui-frames/{ticket}/{*path}`, public (the ticket is the proof), mounted with the frame route.

| Case | Response |
|---|---|
| ticket of an app version, `path` in that version's assets | `200` (or `206` for a `Range`), streamed |
| ticket expired but signature, app and version valid | same as above (research R9) |
| `Range` not satisfiable | `416` with `Content-Range: bytes */{len}` |
| unknown path, forged ticket, ticket of another key (restart), version gone, a reply-page ticket | `404` |
| any method but `GET`/`HEAD` | `405` |

Headers on `200`/`206`:

```text
Content-Type: <media type>[; charset=utf-8 for text]
Content-Length, Accept-Ranges: bytes, Content-Range (206)
X-Content-Type-Options: nosniff
Access-Control-Allow-Origin: *
Cross-Origin-Resource-Policy: cross-origin
Cache-Control: private, max-age=31536000, immutable
Referrer-Policy: no-referrer
```

Dispatch: `ui_pages::frame_asset(s, ticket, path)` asks each `FrameSource` in turn (`open_asset`, default `None`), as `ui_pages::frame` does for documents.

## App frame document (changed policy)

`GET /api/v1/ui-frames/{ticket}/` for an **app** ticket answers as today (kit inlined, `no-store`, `Referrer-Policy: no-referrer`), with the app policy instead of `FRAME_CSP`:

```text
default-src 'none';
script-src 'unsafe-inline' 'wasm-unsafe-eval' blob: P;
style-src 'unsafe-inline' P;
img-src data: blob: https: P;
media-src data: blob: https: P;
font-src data: P;
connect-src P;
worker-src blob: P;
frame-src 'none'; form-action 'none'; base-uri 'none';
sandbox allow-scripts
```

`P` is the frame's public prefix:

- the request's `X-Vizier-Frame-Base` header when present (sent by the desktop scheme, e.g. `http://vizier-app.localhost/{ticket}/`);
- otherwise `{scheme}://{Host}/api/v1/ui-frames/{ticket}/`.

`Frame` gains a flag (or the source a policy choice) so the handler picks the app policy for app frames and `FRAME_CSP` for reply pages without branching on a kind id: `FrameSource::open_frame` returns `Frame { html, boot, assets: bool }`, and `assets: true` selects the prefix-scoped policy.

**Fallback** (if the research R11 spike fails in a webview): on the `vizier-app` scheme, `P` is replaced by `'self'`.

## Desktop scheme `vizier-app` (new)

Registered in `app/src-tauri/src/shell.rs` beside `vizier-asset`.

| Request | Handling |
|---|---|
| `GET /{ticket}/` | dispatched in-process to `GET /api/v1/ui-frames/{ticket}/` with `X-Vizier-Frame-Base: <scheme origin>/{ticket}/` |
| `GET /{ticket}/{path}` | dispatched to `GET /api/v1/ui-frames/{ticket}/{path}`, `Range` forwarded |
| anything else (another path shape, another method) | `404` / `405`, never dispatched |

Response headers forwarded: those listed above plus `Content-Security-Policy` (the `ipc::ASSET_HEADERS` list grows by the CORS, CORP, Referrer-Policy and CSP headers as needed).

Platform forms (Tauri `convertFileSrc`): `http://vizier-app.localhost/{ticket}/…` on Windows, `vizier-app://localhost/{ticket}/…` on macOS and Linux.

`tauri.conf.json` `app.security.csp`: `frame-src` gains `vizier-app: http://vizier-app.localhost`.

## Transport (WebUI)

`webui/app/api/transport/common.ts`:

```ts
/** A URL for an app frame: the ticket path from `/apps/{id}/frame-ticket`. It carries no credential. */
appFrameUrl(path: string): string
```

- HTTP: `${API_BASE}${relativeToApi(path)}` (same as `frameUrl`).
- Tauri: `${convertFileSrc('', 'vizier-app').replace(/\/$/, '')}${path.replace(/^\/ui-frames/, '')}`.

The app screen's frame uses `appFrameUrl`; reply pages keep `frameUrl`. Only the transport builds these URLs (`boundary.test.ts`). When the runtime restarts or the transport reconnects, the app screen fetches a new ticket and reloads the frame.

## Kit runtime

`webui/app/kit/runtime.ts` adds, beside the existing hooks:

```ts
addEventListener('error', (event) => {
    const el = event.target as HTMLElement | null
    if (!el || el === (window as unknown)) return
    const url = (el as HTMLScriptElement).src || (el as HTMLLinkElement).href
    if (url) report({ kind: 'load', message: `Could not load ${url}`, source: 'page' })
}, true)
```

reported through the same `problem` message, so verification in the open tab lists it.
