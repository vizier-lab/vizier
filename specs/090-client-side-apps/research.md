# Research

## R1. Where the app code lives
**Decision**: `app/src-tauri/src/apps/`. Each app is a folder: `<app data>/apps/<account key>/<app id>/` with `app.json`, `versions/<n>.json`, `blobs/<sha256>`, `staged.json`, `data.sqlite`. The account key is `Backend::browser_profile_key()`, already distinct per workspace and per server user.
**Rationale**: one person, one machine, few apps: an index database adds nothing. Removing an account or an app is removing a folder.
**Rejected**: reusing core's `AppStorage` (needs the engine's storage, which a client-only install does not run, and keeps app code in core).

## R2. How the window reaches apps
**Decision**: the IPC `api` path answers `/apps…` itself, before the active backend, with a router in the app crate. Events the server topic and inbox used to carry (`app_*`) become a Tauri event through the transport seam.
**Rationale**: `webui/app/api/endpoints/apps.ts` and the screens keep their shape.
**Consequence**: the WebUI decides whether apps exist from "am I in the desktop app", not from server capabilities.

## R3. The rail
The rail's `apps` section is saved per person on the server today (`/auth/users/me/rail`). **Decision**: the desktop keeps the apps arrangement beside the apps; the `apps` field leaves the API and the stored column is left alone (#82).

## R4. How the driver gets tools
**Decision**: client tools. Rust owns names, schemas and execution (`app_tool_declarations`, `app_tool_call`); TypeScript only declares them on requests of an app's conversation and forwards calls, as for the browser. App tools are category `app`; page tools move to category `app_page` so a page cannot shadow `app_read`.
**Count**: about 14 app tools, 7 test tools, 32 page tools, 9 browser, a few interface: under 70. Limit 32 → 128.

## R5. What the driver is told
**Decision**: stable rules in the `app` category description (512 bytes); state (name, version, lock, tables, staged change) in `client_context` notes, clipped, within the 8-note limit that the client's own notes share; the guide is a tool, `app_guide`, which also returns the element reference.
**Rationale**: no new engine feature. The element reference stays one source: core exposes its text as constants (generic).

## R6. Conversations and page-sent messages
**Decision**: ordinary conversations on the person's usual channel; the app record lists their topic ids. A message the page sends is a `client_event` whose `data` names the app; the chat marks it from that.
**To check while building**: `client_event` with neither `source_call_id` nor `page` (read as allowed by `check_client_event`).

## R7. Frames
**Decision**: the app crate serves `vizier-app` itself. `vizier-http` makes `ui_frame::document` and the kit reader public; the folder-reaching frame policy for app files moves to the app crate.
**Rationale**: one kit and one document builder for reply pages and apps.
**As built**: `vizier_http::frame_document` is the only new public function. The app serves bytes from its folders (`apps/frame.rs`) rather than implementing `FrameSource`, which hands back blob-store references.

## R8. Removing the API
**Finding**: the versioned API arrived with #266, which no tag contains (latest `v0.19.0`).
**Decision**: remove app routes, schemas, the `apps` capability and the rail `apps` field; bump to 1.1 for the raised tool limit; delete and regenerate `api.lock.json` once. No compatibility stubs.
**Condition**: merge before the next release. This replaces the spec's assumption of keeping a "no apps" answer: no released client reads a versioned server.

## R9. Test runs
**Decision**: in the open app, no hidden window. The app panel reloads the frame with the staged or saved version over a copy of the data and files, under a "Testing" bar with a Stop button, and restores the person's view afterwards. The driver's actions are messages the host sends into the frame; the kit runtime outlines the page with refs, clicks, types, presses keys, scrolls and reports console errors. `chat.send` and the badge are recorded, not performed.
**Why**: the person sees what is being built. The runtime lives inside the sandboxed frame, so it cannot act on anything outside it, and no input is injected into Vizier's own window.
**Pictures**: a capture of the main window clipped to the frame, read only.
**Limits**: events made by script are not trusted input, so native hover, drag and drop, file pickers and some keyboard defaults will not behave as for a person. A page could report falsely about itself; it is the driver's own code.
**Not yet checked**: the clipped capture of the main window. It needs the desktop app running, so it is verified when test runs are built. The browser already takes pictures with `Page.captureScreenshot`, which accepts a clip rectangle.
**Spike result (drive)**: `webui/app/kit/drive.ts` outlines, clicks, types, presses and scrolls by ref; kit elements draw in the light DOM, so one walk sees them. Checked in happy-dom, not yet in a real frame. Not possible: hover styles, native drag and drop, file pickers, and keyboard defaults other than Enter and Space on forms, buttons and links.
**Rejected**: a hidden window (the person sees nothing, and it needs a second host bridge); injected input on the main window (it could leave the frame).

## R9a. The gRPC gateway
`crates/vizier-grpc` has an `Apps` service generated from the OpenAPI document into `crates/vizier-schema/proto/`, with a field-number lock. **Decision**: remove it with the routes and regenerate. Its calls could never succeed, since no gRPC host turns apps on.

## R10. Old data
**Decision**: keep only what stored records need to load: `VizierChannelId::App`, the app usage activity, app notification kinds, `AppScheduled` content, `app_origin`. Remove `ToolCategory::Apps` if nothing stored names it (nothing found in storage or schema). App tables are left untouched. Each leftover gets a #82 entry. `app_edit` leaves `RETIRED_TOOL_NAMES` with the other app tools, since the names are client tools now.

## R11. Files and pages from the server
`app_promote` and "Add to rail" fetch the session file or page source through the active backend and store it in the app's folder.

## R12. Elements
**Decision**: variants or new components in `design/`, used by the kit; defaults other screens use do not change. Side-by-side cards are mocked up first.
