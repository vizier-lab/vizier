# Research: Home, Import and Export, and Better Apps

Decisions taken from reading the code on 2027-01-01. Paths are from the repository root.

## R1. Where the work lives

- **Decision**: `design/`, `webui/` and `app/src-tauri/` only. No change to `vizier-core`, `vizier-http`, the REST API or the agent file.
- **Rationale**: apps are desktop-only (`docs/architecture/apps.md`), `/apps…` requests are answered in the shell, and agent export and import already have every endpoint the new screens need. So there is no proto change and no migration.
- **Alternatives**: app files built by the engine (rejected: the engine knows nothing about apps).

## R2. Telling an app file from an agent file (FR-003)

- **Decision**: a small pure function in `webui/app/lib/importKind.ts` reads the bytes:
  - a zip whose central directory lists `vizier-app.json` is an **app file**;
  - a zip that lists `Vizierfile` is an **agent file** (`crates/vizier-core/src/agent_file/manifest.rs`);
  - UTF-8 text with no NUL byte goes to the agent import, which already judges a Vizierfile;
  - anything else is **neither**, and no page opens.
  A zip that needs zip64 to be listed is treated as an agent file and left to the server.
- **Rationale**: both kinds are zips, so the name cannot decide. Only the end of the file is read, and no zip library is added to the WebUI.
- **Alternatives**: trust the extension (rejected by FR-003); ask the shell (does not work in a browser).

## R3. The app file

- **Decision**: a zip named `<name>.vzapp`: `vizier-app.json`, `blobs/<sha256>` (page, app files, picture), and with data `data.sqlite` and `files/<id>`. Format in [contracts/app-file.md](contracts/app-file.md). Built and read by `app/src-tauri/src/apps/bundle.rs` with the `zip` crate, which is already in the tree through `vizier-core`.
- **Rationale**: the store is already content-addressed, and `AppDatabase::snapshot_to` (`VACUUM INTO`) gives a consistent copy while the app is open.
- **Alternatives**: a copy of the app folder (rejected: carries versions, staged change, driver and conversations, which FR-023 forbids).

## R4. Taking an untrusted database in (FR-026, SC-004, SC-005)

- **Decision**: when data is present, the importer runs the manifest's migrations into a fresh database under the existing migration rules, then requires the incoming `data.sqlite` to have **the same schema** (`type`, `name`, `tbl_name`, `sql` from `sqlite_master`, ignoring `sqlite_sequence` and `sqlite_stat*`) and to pass `PRAGMA quick_check`. Only then is the incoming file used in place of the fresh one.
- **Rationale**: every rule an app's tables are held to is enforced while a statement compiles. A copied file skips that, so it could bring a trigger or a view no migration made. Equal schema proves it did not. Rows stay byte for byte.
- **Alternatives**: copy rows table by table (fires triggers, needs `ATTACH`, and loses rowid detail); trust the file (rejected).

## R5. Sizes and atomic import (FR-027)

- **Decision**: every entry is read through a bounded reader against the app limits (`limits.rs`), and each blob's hash is checked. The whole file is capped at 2 GiB unpacked, a new limit, because app files have none of their own. The app is built in `<account>/.import-<uuid>/` and renamed into place last. Stale `.import-*` folders are removed when the store opens.
- **Rationale**: `AppStore::list` only reads folders named as app ids, so a half-built app is never shown.

## R6. Getting a large file from the window to the shell

- **Decision**: the window hands an app file over in parts (`app_file_begin`, `app_file_part`, `app_file_inspect`, `app_file_add`, `app_file_discard`) into a temporary file, as `uploads.rs` does for the backend.
- **Rationale**: with data a file can be hundreds of MB, and a webview gives one buffer per call. Nothing here needs the server (FR-028).
- **Alternatives**: `/apps` request with base64 body (rejected: size); a native open dialog that returns a path (rejected: drag and drop and `<input type=file>` give only a `File`).

## R7. Export saves through the existing save dialog, which must say what happened

- **Decision**: app export is a path the shell answers itself, `/apps/{id}/export?data=0|1`, handled where `AppsHost::download` already handles the database download. `Transport.saveFile` returns `{ status: 'saved', folder?: string } | { status: 'cancelled' }` and takes an `AbortSignal`; the shell gets `save_cancel`.
- **Rationale**: FR-008 needs saved, failed and cancelled to differ and to name the place. Today both a save and a closed dialog answer `null` (`app/src-tauri/src/shell.rs`, `save_file`). A browser cannot name the folder, so it says "your downloads".
- **Note**: the export's progress stays indeterminate; the size of the file is not known before it is made.

## R8. Making a draft and sending the description (FR-030)

- **Decision**: `POST /apps` accepts an empty name ("Untitled app"). The page at `/new-app` creates the draft, keeps the description, and `AppView` sends it **after** the app's client tools are registered. If it cannot be sent, the text is left in the chat's box.
- **Rationale**: the Home handoff (`stores/handoff.ts`) sends as soon as the socket opens, which is before `desktop.appTools` has answered; the agent would start with no `app_*` tools.
- **Alternatives**: delay every handoff (rejected: slows Home).

## R9. A suggested name, and one the person set (FR-031)

- **Decision**: `AppRecord` gains `name_by_person` and `icon_by_person`, both **true when absent** so existing apps are protected. `app_details` gains `asked_by_person`; without it a name or icon the person set is kept and the result says so. On a draft with no version, name and icon are written at once instead of staged.
- **Rationale**: the spec's a6 shows the name while the first version is still being built. Only the model can know whether the person asked, so it states it.

## R10. Icons and pictures (FR-033 to FR-036)

- **Decision**: one catalogue in `design/` (`appIcons`: group, `IconName`, search words) with at least 100 icons and every one offered today. A generated `app/src-tauri/assets/app-icons.txt` gives agents the names, kept in step by `scripts/app-icons.test.mjs`. A picture is cropped with `ImageCropper` (`outputSize` 256), sent as PNG base64 (at most 1 MiB), stored as a blob, and returned in app summaries as a `data:` URL.
- **Rationale**: the rail, menu, app list and export all read summaries, and the app CSP already allows `data:` images. `ImageCropper` always writes PNG, so one type is stored.
- **Alternatives**: serve the picture over the `vizier-app` scheme (needs tickets for every rail tile).

## R11. Version summaries (FR-038)

- **Decision**: `app_save` takes an optional `summary` (one line, cut at 120 characters), kept on `AppVersion` with `#[serde(default)]`. The guide and the tool's description ask for it.

## R12. The sidebar (FR-043 to FR-051)

- **Decision**: a new app ability `sidebar`: `vizier.sidebar.set(description)` and `vizier.sidebar.onEvent(fn)` ([contracts/app-sidebar.md](contracts/app-sidebar.md)). The window validates with zod, keeps the description per app in a store, and `AppShell` draws it in the shell's sidebar slot with `design`'s new `AppSidebar`. On a phone it sits in `MobileNavDrawer`.
- **Press**: a sidebar event calls `SendGate.interacted`, so a `chat.send` that follows is allowed.
- **Limit found**: a browser's own user activation cannot be passed into a frame, so a file picker (`vizier.files.pick`) still needs a press inside the page. The guide says so.
- **Test runs**: the driver reads and presses only the frame today. `app_test_read` also returns the sidebar, and `app_test_act` gains a `sidebar` action, or the driver could not try an app that has one.
- **Telling the driver (edge cases)**: invalid or over-limit descriptions are reported as page problems, the same path as a file that fails to load.
- **Alternatives**: sidebar declared in the manifest (rejected: rows and counts follow data, FR-043).

## R13. Dragging and dropping

- **Decision**: extend `lib/importDrop.ts`: `.vzapp` joins the named files, and **several files are refused** instead of taking the first. The rail's Import tile replaces the plus as what lights up.
- Dropped beside other files on a message box, they stay attachments, as today.

## R14. Not included

- Opening a `.vzapp` by double-clicking it (a file association). The spec does not ask for it.
- Progress percentages for exports.
