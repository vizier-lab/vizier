# Feature Specification: App Assets

**Feature Branch**: `073-app-assets`

**Created**: 2026-12-05

**Status**: Draft

**Input**: User description: "Currently a subapp relies on a single generated HTML made by the agent, thus very limited. Can we make something called `app_assets` where the agent could upload additional assets that then can be used/imported by the subapp HTML?" Refined in discussion: assets belong to an app version and are separate from the app's files (its data); there are no size or count limits for now, since apps exist only in the desktop edition; an app may use any library or style (a React app, a three.js game); an asset comes in two ways, both through the driver's edit: a session file of the conversation promoted to an asset, or a text file the driver writes and patches; there is no download or build step on Vizier's side; on desktop the app's page and its assets load from an address of their own (a new `vizier-app://` scheme), and the desktop app's web access serves the same through an ordinary route; reply pages keep how they load today; export, building, package installs, limits and pages beyond the one entry page are out of scope.

## Context

Spec 072 (agent apps) gave a person apps on the rail: a sandboxed page with its own database, files, functions, schedules and versions, built and changed by a driver agent. Each version has exactly one page: one HTML document the driver writes and patches.

One document limits apps in two ways:

- **What an app can be.** Everything must be inlined into that page. A real library (a UI framework, a 3D engine, a physics engine), a 3D model, a texture, a font, a sound or a data file cannot be part of the app unless it is pasted in. Most libraries cannot be pasted at all: they load their own parts, workers and binary modules by address, and the page loads nothing by address today.
- **How the driver works.** Every read returns the whole page and every edit patches it. As an app grows, reads cost more context and edits break more often, so drivers end up rewriting the page.

This feature gives each app version **assets**: files the page loads by a relative address, as in an ordinary small web project. The driver can split its own code into modules and styles and edit one at a time, and can bring in any library or media by promoting a file it already has in the conversation.

No screen changes: assets are something the driver makes and the page loads. The person sees better apps, not new controls. No mockup is needed (constitution: design first applies to UI changes).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The driver builds an app from several files (Priority: P1)

A person asks the driver of their "Budget" app to add charts. Instead of growing the page, the driver writes `src/charts.js` and `styles/charts.css` as assets, and the page imports them by relative address. Later the person asks for a different chart colour. The driver reads only `styles/charts.css`, patches one line, and a new version is saved. The page, the other assets and the app's data are unchanged.

**Why this priority**: This is the change that makes apps maintainable: small reads, small edits, and fewer broken rewrites. It needs nothing beyond the driver's own tools.

**Independent Test**: In an app's chat, ask the driver to move the page's script into its own file and then to change one function in it. The first edit produces a version with a page and one script asset that runs as before; the second patches only that asset, and the app works.

**Acceptance Scenarios**:

1. **Given** an app, **When** the driver writes a new text asset at a path in one edit together with a page change that imports it, **Then** one new version is saved containing both, and the open app reloads and runs it.
2. **Given** a version with assets, **When** the driver reads one asset by its path, **Then** it gets that asset's content alone, not the page or the other assets.
3. **Given** a text asset, **When** the driver patches part of it, **Then** a new version is saved in which only that asset differs; every other asset is the same one, not a copy the driver had to send again.
4. **Given** an app, **When** the driver asks what assets the current version has, **Then** it gets each asset's path, type and size.
5. **Given** one edit that writes, patches, promotes and removes several assets and changes the page, **When** any one of those operations is refused, **Then** no version is saved and the driver is told which operation failed and why.
6. **Given** an app whose version has assets, **When** the driver checks the new version in the open tab, **Then** a script error or a failed load in any asset is reported to the driver as for a page error today.

---

### User Story 2 - Use any library or media (Priority: P1)

A person asks their driver for a small 3D game. The driver saves the 3D engine's module file and a ship model as session files of the conversation (for example by fetching them over HTTP), promotes them to `lib/three.module.js` and `models/ship.glb`, and writes `game.js`. The game loads the engine, fetches the model, decodes it, plays a sound, and runs. Another person's driver has the Shell addon, builds a React app with its usual tools, and promotes every file of the build output in one edit.

**Why this priority**: The point of the feature is that an app can be any small web project. Without promotion, binary files and large libraries cannot enter an app at all.

**Independent Test**: Put a library file and an image in a conversation's session files, have the driver promote both in one edit and write a page that imports the library and shows the image. The new version runs with no network access.

**Acceptance Scenarios**:

1. **Given** a session file in the conversation the driver is working in, **When** the driver promotes it to an asset path, **Then** the new version has an asset at that path with the file's bytes, and the session file is unchanged.
2. **Given** an asset promoted from a session file, **When** that session file is later deleted, or the conversation is gone, **Then** the asset still loads in every version that has it.
3. **Given** a page that imports a module asset which imports another module asset by a relative address, **When** the app opens, **Then** both load.
4. **Given** an app whose code fetches its own assets at run time (a model, a texture, a data file), loads binary modules, starts workers from asset files, or uses fonts and images referenced from its stylesheets, **When** the app runs, **Then** each of those loads succeeds.
5. **Given** audio or video assets, **When** the app plays them and the person seeks, **Then** playback and seeking work.
6. **Given** an app built entirely from promoted and written assets, **When** the computer has no network connection, **Then** the app works.
7. **Given** an app whose assets were added by a driver with HTTP and Shell tools, **When** the person switches to a driver without them, **Then** the app runs the same, and the requirement check does not list those tools.

---

### User Story 3 - Versions and rollback carry the assets (Priority: P2)

The person dislikes a redesign that changed the page and three assets. They pick the previous version in the version history and run it. The app runs exactly as before, with the earlier page and the earlier assets; their data is untouched. The next edit the driver makes builds on the latest version, as today.

**Why this priority**: Assets are part of what the app *is*. If a rollback restored only the page, an app split into files could not be rolled back at all.

**Independent Test**: Make two versions that differ only in one asset; run the earlier version and observe the earlier behaviour; run the later one and observe the later behaviour.

**Acceptance Scenarios**:

1. **Given** versions 3 and 4 that differ in assets, **When** the person runs version 3, **Then** the page loads version 3's assets and none of version 4's.
2. **Given** an asset that is the same in many versions, **When** those versions are saved, **Then** its bytes are stored once for the app, not once per version.
3. **Given** an app is removed, **When** the removal completes, **Then** its assets are removed with it.

---

### User Story 4 - Assets stay inside the app's sandbox (Priority: P2)

A person installs an app built with a third-party library they never read. Whatever that code does, it can load the assets of the version it runs in and nothing else of Vizier: not other apps, not other versions' content it was not given, not the person's conversations or settings, not Vizier's own interface.

**Why this priority**: Opening loading by address to any library must not open the person's data to it. The sandbox from spec 072 has to hold with assets as it does without.

**Independent Test**: In an app page, try to load another app's asset, a Vizier API address, and an address outside the app; each is refused, while the app's own assets load.

**Acceptance Scenarios**:

1. **Given** an open app, **When** its page requests a path that is not one of its version's assets, **Then** the request fails as not found.
2. **Given** an open app, **When** its page requests any Vizier API or interface address, or another app's assets, **Then** the request is refused.
3. **Given** an open app, **When** its page tries to read cookies or browser storage, reach the window that embeds it, or submit a form, **Then** it cannot, as today.
4. **Given** the app's own `window.vizier` abilities (data, functions, chat, files), **When** asset scripts use them, **Then** they work exactly as from the page.

---

### User Story 5 - Same apps over web access (Priority: P3)

The person opens the desktop app's web access from a browser on their laptop. Their apps load and run there with all their assets, exactly as in the desktop window.

**Why this priority**: Apps already work over web access. Assets must not make them desktop-window only, but most use is in the desktop window.

**Independent Test**: Open an app with module, stylesheet, model and font assets over web access; it behaves as in the desktop window, and the sandbox checks of User Story 4 hold.

**Acceptance Scenarios**:

1. **Given** web access is on, **When** the person opens an app with assets in a browser, **Then** every asset loads and the app runs as in the desktop window.
2. **Given** web access, **When** the app's page requests anything outside its version's assets, **Then** it is refused as in User Story 4.

---

### Edge Cases

- **Apps from before this feature.** A version with no assets loads and behaves exactly as today.
- **A page referencing an asset that does not exist** (a typo, or an asset removed in this edit): the load fails as not found, the check in the open tab reports it to the driver, and the version is still saved, as a page with an error is today.
- **An app open for hours.** Assets the app loads late (the next game level, a lazily imported module) still load while the app stays open, even after the address the app was opened with would no longer open a new tab.
- **The same path twice in one edit** (two writes, or a write and a promote): the edit is refused.
- **Patching or reading as text a binary asset**: refused with a reason; reading it reports its path, type and size.
- **Promoting a session file that does not exist** in the conversation: refused, naming what was asked for.
- **Paths that try to escape** (`..`, a leading `/`, a backslash, an empty segment, a drive letter, control characters): refused. Paths are compared case-sensitively and must be unique within a version.
- **An HTML asset**: refused; the version's one page stays its entry (more pages are out of scope).
- **A rename** is a write or promote at the new path and a removal of the old one in the same edit.
- **A locked app**: the driver cannot change its assets, as it cannot change its page; it can still read and list them.
- **A type the path does not say** (no extension, or an unknown one): served as a generic binary type; the driver is told the type each asset will be served with.
- **Very large assets**: no limit is applied; promoting a large file copies it without holding it all in the driver's context.

## Requirements *(mandatory)*

### Functional Requirements

**Assets and versions**

- **FR-001**: Each app version MUST be able to hold any number of assets besides its page. An asset has a path, a type, a size and content.
- **FR-002**: Assets MUST be part of the version: running any version MUST load exactly that version's assets, and a rollback MUST restore them with the page.
- **FR-003**: Content that is the same across versions of an app MUST be stored once for the app.
- **FR-004**: An app's assets MUST be kept separate from the app's files (its data): neither appears among the other, and changing one never changes the other.
- **FR-005**: Removing an app MUST remove its assets.
- **FR-006**: No size or count limit is applied to assets in this feature.

**How the driver changes assets**

- **FR-007**: The driver's existing edit MUST accept asset operations alongside its page and manifest changes: write a text asset, patch a text asset, promote a session file to an asset, and remove an asset. One edit MUST produce at most one version, and it is saved only if every operation in it succeeds.
- **FR-008**: Promoting MUST copy a session file of the conversation the driver is working in to an asset path; the asset MUST stay valid whatever later happens to that session file or conversation.
- **FR-009**: Patching MUST use the same kind of partial edit the driver already uses for the page, and MUST apply only to text assets.
- **FR-010**: The driver MUST be able to read a single asset of the current version by path and to list the current version's assets with path, type and size.
- **FR-011**: Asset paths MUST be relative and normalized; paths that escape, are empty, contain control characters, or duplicate another path in the version MUST be refused. HTML assets MUST be refused.
- **FR-012**: An asset's type MUST follow from its path's extension, defaulting to a generic binary type.
- **FR-013**: A locked app MUST refuse asset changes and still allow reading and listing.
- **FR-014**: Tools a driver used to obtain an asset (HTTP, shell, image generation, and so on) MUST NOT become requirements of the app.
- **FR-015**: Vizier MUST NOT download, build, transpile or install anything for an asset; assets are exactly the bytes the driver wrote or promoted.

**Loading in the app**

- **FR-016**: The app's page MUST be able to reference its assets by relative address, and assets MUST be able to reference each other the same way (module imports, stylesheet references, worker scripts, run-time fetches).
- **FR-017**: The page and its assets MUST be able to run module scripts, binary (WebAssembly) modules and workers from assets, apply stylesheets and fonts from assets, show images and play audio and video from assets with seeking, and fetch assets at run time.
- **FR-018**: Each asset MUST be served with the type of FR-012 and in a form the sandboxed page accepts from its own address.
- **FR-019**: Assets MUST keep loading for as long as the app stays open, even if the address it was opened with has since stopped opening new tabs.
- **FR-020**: In the desktop window, an app's page and its assets MUST load from an address space that serves nothing but that open app version.
- **FR-021**: Over the desktop app's web access, apps with assets MUST load and run as in the desktop window.
- **FR-022**: In every host, the app's page MUST be able to load its version's assets and nothing else of Vizier: no API, no interface, no other app, no other version. The rest of the sandbox (no cookies, no browser storage, no reach into the embedding window, no forms, no frames) MUST stay as it is.
- **FR-023**: The kit and the app's `window.vizier` abilities MUST be available to the page as today and usable from asset scripts.
- **FR-024**: Pages drawn in a reply (spec 063) MUST keep loading as they do today.

**Guidance**

- **FR-025**: The app kit guide the driver reads MUST explain how to split an app into assets, how to bring in a library or media by promoting a session file, how to use a library without a build step, and that a driver with a shell can build and promote the output.

### Key Entities

- **Asset**: one file of an app version, other than its page: a path unique within the version, a type, a size, and a reference to content stored once per app.
- **Asset content**: the bytes of one or more assets, shared by every version and path of the app that holds the same bytes; removed with the app.
- **App version** (spec 072, extended): now holds its page, its manifest and its assets; a rollback restores all three.
- **Session file** (existing): a file in a conversation; the source an asset is promoted from, copied rather than linked.
- **App file** (spec 072, unchanged): the app's data, separate from assets.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A driver can build a working app made of at least one third-party library, one module of its own, one stylesheet, one image and one binary data file it fetches at run time, and it runs with the computer offline.
- **SC-002**: Changing one asset of an app with ten assets requires the driver to read and send only that asset; the saved version shares the other nine unchanged.
- **SC-003**: Running any earlier version reproduces that version's behaviour in 100% of tested rollbacks, page and assets alike.
- **SC-004**: Every app made before this feature opens and behaves as before, with no migration step the person sees.
- **SC-005**: In the sandbox test set, 100% of attempts by an app page to reach anything other than its own version's assets fail, in both the desktop window and web access.
- **SC-006**: An app opened and left running for at least 8 hours can still load assets it had not loaded yet.
- **SC-007**: After switching an app's driver to one with no HTTP or shell tools, the app runs unchanged and its requirement check stays satisfied.

## Assumptions

- Apps remain desktop edition only (spec 072), so no size or count limits are needed now; limits can be added later without changing the model.
- Asset content is stored per app (shared across that app's versions, not across apps), so removing an app removes its content without checking other apps.
- The extension decides an asset's type; promoting does not trust the session file's recorded type.
- Drivers obtain libraries and media with tools they already have (HTTP fetches saved as session files, files loaded from disk, generated images, uploads). Vizier adds no download path.
- A version still has exactly one page, its entry; several pages, a manifest-declared entry other than the page, and HTML assets are out of scope.
- No screen changes: the version history and the app's data view do not show assets in this feature.
- Out of scope: exporting or importing apps, any build, transpile or package install on Vizier's side, size or count limits, and pages beyond the entry page.
