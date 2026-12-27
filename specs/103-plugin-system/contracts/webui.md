# Contract: plugin frames in the WebUI

A frame is `sandbox="allow-scripts"`, served from a ticket address with a policy that lets it load files of its own folder and nothing else. It has no cookies, no storage and no way to Vizier's page but messages. It gets the current colors as `--vz-*` variables, and again when they change.

## Messages from a frame

`{ vz: 1, id, type, … }`, answered with `{ vz: 1, id, ok, value | error }`. At most 60 a minute, 1 MB each. An ability that wasn't declared answers `not_declared`.

| `type` | Ability | |
|---|---|---|
| `context` | `read_context` | the agent and conversation open now; also pushed on change |
| `conversation` | `read_conversation` | its messages, in pages, as the person sees them |
| `call` | `call_plugin` | → `vizier/page.call` |
| `open` | `open_screen` | a route name and parameters, never an address |
| `notice` | `notice` | a toast with the plugin's name |
| `suggest` | `suggest_message` | puts text in the message box. The person sends it |
| `size` | | the height it wants, within its limits |

## The layer

From the bottom: the app, overlays, widgets, then everything that opens (menus, dialogs, notices, approvals). Overlays have `pointer-events: none` and `aria-hidden`.

Around each widget Vizier draws a bar with the name, collapse, and hide if it is optional. The bar takes focus: arrow keys move it 16 px, with Shift 64 px. On a phone a widget is a button that opens it, unless its manifest says to leave it out.

The layer isn't mounted on sign-in, connect, roles and permissions, approvals, or a plugin's review.

The frame's runtime sends the same heartbeat as an agent page. When it stops for 5 seconds, the frame is replaced by "This page stopped answering" and a button to reload it.

## A look

```json
{ "name": "Harbour", "light": { "bg/ground": "#fffdf9" }, "dark": { … },
  "radius": "small", "density": "roomy", "font": "webui/brand.woff2",
  "app_name": "Harbour", "logo": "logo.svg", "sign_in": { "title": "Welcome to Harbour", "background": "waves.svg" } }
```

Keys are the roles in `lib/themes/roles.ts`; those left out are derived, as for a person's own scheme. Status colors can't be set. Pictures are shown as images, so a script in an SVG doesn't run. Text under 4.5:1 is a warning in the review. Appearance, approvals, permissions and reviews are drawn in Vizier's own colors.
