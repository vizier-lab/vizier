# Feature Specification: App Assets and Staged Edits

**Feature Branch**: `073-app-assets`

**Created**: 2026-12-05

**Status**: Draft

**Input**: User description: "Currently a subapp relies on a single generated HTML made by the agent, thus very limited. Can we make something called `app_assets` where the agent could upload additional assets that then can be used/imported by the subapp HTML?" Refined in discussion: assets belong to an app version and are separate from the app's files (its data); there are no size or count limits for now, since apps exist only in the desktop edition; an app may use any library or style (a React app, a three.js game); an asset comes in two ways: a session file of the conversation promoted to an asset, or a text file the driver writes and patches; there is no download or build step on Vizier's side; on desktop the app's page and its assets load from an address of their own (a new `vizier-app://` scheme), and the desktop app's web access serves the same through an ordinary route; reply pages keep how they load today. Then: "we should break down app_edit into smaller tools", with changes **staged by the small tools and saved as one version by a save tool** (chosen over every call saving a version); the page becomes the file `index.html` of the app. Export, building, package installs, limits and pages beyond the one entry page are out of scope.

## Context

Spec 072 (agent apps) gave a person apps on the rail: a sandboxed page with its own database, files, functions, schedules and versions, built and changed by a driver agent. Each version has exactly one page, and the driver changes everything through one tool, `app_edit`: the page (whole or by find/replace edits), functions, page-callable functions, schedules, page tools, requirements, table migrations, name, icon and description, all in one call that saves one version.

That shape limits apps in three ways:

- **What an app can be.** Everything must be inlined into one page. A real library (a UI framework, a 3D engine, a physics engine), a 3D model, a texture, a font, a sound or a data file cannot be part of the app unless it is pasted in. Most libraries cannot be pasted at all: they load their own parts, workers and binary modules by address, and the page loads nothing by address today.
- **How the driver reads and edits.** Every read returns the whole page and every edit patches it. As an app grows, reads cost more context and edits break more often, so drivers end up rewriting the page.
- **One tool for everything.** `app_edit` has the largest input of any app tool, and adding files to it would make it larger. A model calls a small tool with one job more reliably, and a refusal from a small tool names exactly what to fix.

This feature gives each app version **assets**, files the page loads by relative address as in an ordinary small web project, and replaces `app_edit` with **small tools that stage changes**, plus **one save** that turns everything staged into one version. The page is simply the app file `index.html`, written and patched like any other. A change that spans the page, two modules and a table migration is staged step by step and still lands as one version, checked once.

No screen changes: assets and staging are things the driver does and the page loads. The person sees better apps and the same version history. No mockup is needed (constitution: design first applies to UI changes).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The driver stages a change in small steps and saves it once (Priority: P1)

A person asks the driver of their "Budget" app to add a chart of monthly spending. The driver adds a table migration, writes `src/charts.js` and `styles/charts.css`, patches `index.html` to import them, adds a function the chart calls, and then saves. One new version appears in the history, checked in the open app once. Later the person asks for a different chart colour: the driver reads only `styles/charts.css`, patches one line, saves, and the next version differs from the previous one in that file alone.

**Why this priority**: This is the new way every app change is made. It keeps changes atomic while each step stays small, and it is the foundation the other stories use.

**Independent Test**: In an app's chat, have the driver stage a migration, a new script file, a page patch that imports it and a new function, then save. Exactly one version is added, it runs, and the data has the new table. Then stage a one-line patch to one file and save: the new version differs only in that file.

**Acceptance Scenarios**:

1. **Given** an app, **When** the driver stages several changes (files, functions, schedules, page tools, requirements, migrations, name, icon, description) and then saves, **Then** exactly one version is saved containing all of them, migrations run once at the save, and the open app reloads and is checked once.
2. **Given** staged changes not yet saved, **When** the person uses the app, **Then** they see the saved version as before; nothing staged is visible or running.
3. **Given** a staging step that is invalid on its own (a bad path, an edit that matches nothing, a file that does not exist in the conversation, a function that fails its checks), **When** the driver calls it, **Then** that step is refused at once with the reason, and what was staged before stays staged.
4. **Given** staged changes, **When** the driver reads a file or the manifest, **Then** it sees the app as it would be saved, staged changes included; **When** it asks for a saved version by number, **Then** it sees that version.
5. **Given** staged changes, **When** the driver asks what is staged, **Then** it gets a summary: which files are added, changed or removed, and which manifest parts and details change.
6. **Given** staged changes, **When** the driver discards them, **Then** nothing is staged and no version is saved.
7. **Given** staged changes that together are invalid (a page-callable name that no staged function has, a schedule that calls a removed function), **When** the driver saves, **Then** nothing is saved, every problem is listed, and everything stays staged for the driver to fix.
8. **Given** a staged migration that fails when run at the save, **When** the driver saves, **Then** nothing is saved, the database is unchanged, and the staged changes remain.
9. **Given** a save with nothing staged, **When** the driver calls it, **Then** it is refused as "nothing to save".
10. **Given** an app with a staged change in one of its conversations, **When** the driver works in another conversation of the same app, **Then** it sees the same staged change.

---

### User Story 2 - The driver builds an app from several files (Priority: P1)

The driver splits a growing app into `index.html`, `src/main.js`, `src/store.js` and `styles/app.css`, and from then on reads and patches one file at a time.

**Why this priority**: Small reads and small edits are what make apps maintainable as they grow.

**Independent Test**: Have the driver move the page's script into its own file and save; then change one function in that file and save. The first version runs as before; the second differs only in that file.

**Acceptance Scenarios**:

1. **Given** an app, **When** the driver writes a new text file and patches `index.html` to import it, then saves, **Then** the new version runs the file from its relative address.
2. **Given** a version with several files, **When** the driver reads one file by its path, **Then** it gets that file alone.
3. **Given** a saved version, **When** the driver patches one file and saves, **Then** every other file of the new version is the same one, not a copy the driver had to send again.
4. **Given** an app, **When** the driver lists its files, **Then** it gets each file's path, type and size.
5. **Given** a new version whose page or files fail to load or throw, **When** it is checked in the open tab at the save, **Then** the problems are reported to the driver, naming the file that failed to load.

---

### User Story 3 - Use any library or media (Priority: P1)

A person asks their driver for a small 3D game. The driver saves the 3D engine's module file and a ship model as session files of the conversation (for example by fetching them over HTTP), promotes them to `lib/three.module.js` and `models/ship.glb`, writes `game.js` and patches `index.html`, then saves. The game loads the engine, fetches the model, decodes it, plays a sound, and runs. Another person's driver has the Shell addon, builds a React app with its usual tools, promotes every file of the build output, and saves once.

**Why this priority**: The point of assets is that an app can be any small web project. Without promotion, binary files and large libraries cannot enter an app at all.

**Independent Test**: Put a library file and an image in a conversation's session files, have the driver promote both, write a page that imports the library and shows the image, and save. The new version runs with no network access.

**Acceptance Scenarios**:

1. **Given** a session file in the conversation the driver is working in, **When** the driver promotes it to a path and saves, **Then** the new version has a file at that path with the session file's bytes, and the session file is unchanged.
2. **Given** a file promoted from a session file, **When** that session file is later deleted, or the conversation is gone, **Then** the file still loads in every version that has it, and a staged promotion still saves.
3. **Given** a page that imports a module which imports another module by a relative address, **When** the app opens, **Then** both load.
4. **Given** an app whose code fetches its own files at run time (a model, a texture, a data file), loads binary modules, starts workers from its files, or uses fonts and images referenced from its stylesheets, **When** the app runs, **Then** each of those loads succeeds.
5. **Given** audio or video files, **When** the app plays them and the person seeks, **Then** playback and seeking work.
6. **Given** an app built entirely from promoted and written files, **When** the computer has no network connection, **Then** the app works.
7. **Given** an app whose files were added by a driver with HTTP and Shell tools, **When** the person switches to a driver without them, **Then** the app runs the same, and the requirement check does not list those tools.

---

### User Story 4 - Versions and rollback carry the files (Priority: P2)

The person dislikes a redesign that changed `index.html` and three other files. They pick the previous version in the version history and run it. The app runs exactly as before, with the earlier page and files; their data is untouched. The driver's next save builds on the latest version, as today.

**Why this priority**: Files are part of what the app *is*. If a rollback restored only the page, an app split into files could not be rolled back at all.

**Independent Test**: Make two versions that differ only in one file; run the earlier version and observe the earlier behaviour; run the later one and observe the later behaviour.

**Acceptance Scenarios**:

1. **Given** versions 3 and 4 that differ in files, **When** the person runs version 3, **Then** the page loads version 3's files and none of version 4's.
2. **Given** a file that is the same in many versions, **When** those versions are saved, **Then** its bytes are stored once for the app, not once per version.
3. **Given** an app is removed, **When** the removal completes, **Then** its files and anything staged are removed with it.

---

### User Story 5 - Files stay inside the app's sandbox (Priority: P2)

A person uses an app built with a third-party library they never read. Whatever that code does, it can load the files of the version it runs in and nothing else of Vizier: not other apps, not other versions, not the person's conversations or settings, not Vizier's own interface.

**Why this priority**: Opening loading by address to any library must not open the person's data to it. The sandbox from spec 072 has to hold with files as it does without.

**Independent Test**: In an app page, try to load another app's file, a Vizier API address, and an address outside the app; each is refused, while the app's own files load.

**Acceptance Scenarios**:

1. **Given** an open app, **When** its page requests a path that is not one of its version's files, **Then** the request fails as not found.
2. **Given** an open app, **When** its page requests any Vizier API or interface address, or another app's files, **Then** the request is refused.
3. **Given** an open app, **When** its page tries to read cookies or browser storage, reach the window that embeds it, or submit a form, **Then** it cannot, as today.
4. **Given** the app's own `window.vizier` abilities (data, functions, chat, files), **When** scripts in its files use them, **Then** they work exactly as from the page.
5. **Given** staged changes, **When** the open app loads files, **Then** it gets the saved version's files only.

---

### User Story 6 - Same apps over web access (Priority: P3)

The person opens the desktop app's web access from a browser on their laptop. Their apps load and run there with all their files, exactly as in the desktop window.

**Why this priority**: Apps already work over web access. Files must not make them desktop-window only, but most use is in the desktop window.

**Independent Test**: Open an app with module, stylesheet, model and font files over web access; it behaves as in the desktop window, and the sandbox checks of User Story 5 hold.

**Acceptance Scenarios**:

1. **Given** web access is on, **When** the person opens an app with files in a browser, **Then** every file loads and the app runs as in the desktop window.
2. **Given** web access, **When** the app's page requests anything outside its version's files, **Then** it is refused as in User Story 5.

---

### Edge Cases

- **Apps from before this feature.** A version saved with only a page reads as a version whose only file is `index.html`, and loads and behaves exactly as today.
- **A draft.** Its first save needs a staged `index.html`; any other staged change without one is refused at the save.
- **The page.** `index.html` cannot be removed or promoted over with a non-HTML file; any other HTML path is refused.
- **Staged work left at the end of a turn.** It stays staged, is shown to the driver at the start of its next turn in that app, and is neither saved nor discarded automatically.
- **Staged work and a restart.** Staged changes survive a restart of the desktop app.
- **The latest version moved** after staging began (another conversation of the driver saved): the save is refused as stale; the driver discards and stages again on the new latest version.
- **A driver switch** with changes staged: the staged changes stay with the app; the new driver sees them and may save or discard them.
- **A locked app**: staging and saving are refused; reading, listing and discarding still work.
- **Functions, schedules and the page** cannot stage, save or discard; only the driver in the app's chat can.
- **A page referencing a file that does not exist**: the load fails as not found, the check at the save reports it, and the version is still saved, as a page with an error is today.
- **An app open for hours.** Files the app loads late (the next game level, a lazily imported module) still load while the app stays open, even after the address the app was opened with would no longer open a new tab.
- **Staging the same path twice** (write then patch, or two writes): later steps apply to the staged content, as successive edits to a file do.
- **Patching or reading as text a binary file**: refused with a reason; reading it reports its path, type and size.
- **Promoting a session file that does not exist** in the conversation: refused, naming what was asked for.
- **Paths that try to escape** (`..`, a leading `/`, a backslash, an empty segment, a drive letter, control characters): refused. Paths are compared case-sensitively.
- **A rename** is staging the new path and removing the old one.
- **A type the path does not say** (no extension, or an unknown one): served as a generic binary type; the driver is told the type each file will be served with.
- **Very large files**: no limit is applied; promoting a large file copies it without holding it all in the driver's context.
- **Workers**: a classic worker script among the app's files starts with `new Worker('./worker.js')` as in any page; module workers (`type: 'module'`) are not supported in the sandbox, and the guide says to build workers as classic scripts.

## Requirements *(mandatory)*

### Functional Requirements

**Files and versions**

- **FR-001**: Each app version MUST hold one or more files: the page as `index.html`, and any number of other files (assets). A file has a path, a type, a size and content.
- **FR-002**: Files MUST be part of the version: running any version MUST load exactly that version's files, and a rollback MUST restore all of them.
- **FR-003**: Content that is the same across versions of an app MUST be stored once for the app.
- **FR-004**: An app's version files MUST be kept separate from the app's data files (spec 072): neither appears among the other, and changing one never changes the other.
- **FR-005**: Removing an app MUST remove its version files and anything staged.
- **FR-006**: No size or count limit is applied to files in this feature.

**Staging and saving**

- **FR-007**: `app_edit` MUST be replaced by small tools, each staging one kind of change: write a text file, patch a text file with find/replace edits, promote a session file of the conversation to a file, remove a file, change manifest parts (functions, page-callable functions, schedules, page tools, requirements), append a table migration, and change the name, icon and description.
- **FR-008**: A save tool MUST turn everything staged into exactly one new version, built on the latest version, running staged migrations once and checking the version in the open tab once, as `app_edit` does today. A save MUST be all or nothing: if it is refused or fails, nothing is saved, the database is unchanged and everything stays staged.
- **FR-009**: Each staging tool MUST validate its own change when called, against the app as it would be saved, and refuse it with a reason without disturbing what is already staged. Checks that span several changes MUST run at the save and list every problem.
- **FR-010**: Each app MUST have at most one set of staged changes, shared by all of the app's conversations with its driver, kept across turns, restarts and driver switches until saved or discarded. Staged changes MUST never be visible to the running app.
- **FR-011**: The driver MUST be able to see what is staged and to discard it.
- **FR-012**: A save MUST be refused as stale when the latest version changed after staging began; the turn's context MUST say when changes are staged and on which version.
- **FR-013**: Reads MUST show the app as it would be saved when changes are staged, and any saved version when asked for one by number.
- **FR-014**: Promoting MUST copy a session file of the conversation the driver is working in; the copy MUST stay valid whatever later happens to that session file or conversation.
- **FR-015**: Patching MUST use the same find/replace edits the driver uses for the page today and MUST apply only to text files.
- **FR-016**: The driver MUST be able to read a single file by path and list a version's files with path, type and size.
- **FR-017**: Paths MUST be relative and normalized; paths that escape, are empty or contain control characters MUST be refused. `index.html` MUST be the page and cannot be removed; any other HTML path MUST be refused.
- **FR-018**: A file's type MUST follow from its path's extension, defaulting to a generic binary type.
- **FR-019**: A locked app MUST refuse staging and saving, and still allow reading, listing and discarding.
- **FR-020**: Only the driver in the app's chat may stage, save or discard; functions, schedules and the page MUST NOT.
- **FR-021**: Tools a driver used to obtain a file (HTTP, shell, image generation, and so on) MUST NOT become requirements of the app.
- **FR-022**: Vizier MUST NOT download, build, transpile or install anything for a file; files are exactly the bytes the driver wrote or promoted.
- **FR-023**: `app_edit` MUST be retired as a tool name.

**Loading in the app**

- **FR-024**: The page MUST be able to reference its files by relative address, and files MUST be able to reference each other the same way (module imports, stylesheet references, worker scripts, run-time fetches).
- **FR-025**: The page and its files MUST be able to run module scripts, binary (WebAssembly) modules and workers from files, apply stylesheets and fonts from files, show images and play audio and video from files with seeking, and fetch files at run time.
- **FR-026**: Each file MUST be served with the type of FR-018 and in a form the sandboxed page accepts from its own address.
- **FR-027**: Files MUST keep loading for as long as the app stays open, even if the address it was opened with has since stopped opening new tabs.
- **FR-028**: In the desktop window, an app's page and its files MUST load from an address space that serves nothing but that open app version.
- **FR-029**: Over the desktop app's web access, apps with files MUST load and run as in the desktop window.
- **FR-030**: In every host, the app's page MUST be able to load its version's files and nothing else of Vizier: no API, no interface, no other app, no other version, nothing staged. The rest of the sandbox (no cookies, no browser storage, no reach into the embedding window, no forms, no frames) MUST stay as it is.
- **FR-031**: The kit and the app's `window.vizier` abilities MUST be available to the page as today and usable from scripts in its files.
- **FR-032**: Pages drawn in a reply (spec 063) MUST keep loading as they do today.

**Guidance**

- **FR-033**: The guide the driver reads MUST be rewritten around the new tools: staging and saving, splitting an app into files, bringing in a library or media by promoting a session file, using a library without a build step, and building with a shell and promoting the output.

### Key Entities

- **App file**: one file of an app version: a path unique within the version (`index.html` is the page), a type, a size, and a reference to content stored once per app.
- **File content**: the bytes of one or more files, shared by every version and path of the app that holds the same bytes; removed with the app.
- **Staged change**: the app's one pending change: the version it builds on, the file map and manifest as they would be saved, and the migrations to run; kept until saved or discarded; never served to the running app.
- **App version** (spec 072, extended): now holds its files (the page among them) and its manifest; a rollback restores both.
- **Session file** (existing): a file in a conversation; the source a file is promoted from, copied rather than linked.
- **App data file** (spec 072's app files, unchanged): the app's data, separate from version files.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A driver can build a working app made of at least one third-party library, one module of its own, one stylesheet, one image and one binary data file it fetches at run time, and it runs with the computer offline.
- **SC-002**: Changing one file of an app with ten files requires the driver to read and send only that file; the saved version shares the other nine unchanged.
- **SC-003**: A change touching the page, two other files, a function and a migration produces exactly one version and one check in the open app.
- **SC-004**: Running any earlier version reproduces that version's behaviour in 100% of tested rollbacks, page and files alike.
- **SC-005**: Every app made before this feature opens and behaves as before, with no migration step the person sees.
- **SC-006**: In the sandbox test set, 100% of attempts by an app page to reach anything other than its own version's files fail, in both the desktop window and web access.
- **SC-007**: An app opened and left running for at least 8 hours can still load files it had not loaded yet.
- **SC-008**: After switching an app's driver to one with no HTTP or shell tools, the app runs unchanged and its requirement check stays satisfied.
- **SC-009**: Staged changes survive a restart and a driver switch in 100% of tested cases, and are never visible in the running app before a save.

## Assumptions

- Apps remain desktop edition only (spec 072), so no size or count limits are needed now; limits can be added later without changing the model.
- File content is stored per app (shared across that app's versions, not across apps), so removing an app removes its content without checking other apps.
- The extension decides a file's type; promoting does not trust the session file's recorded type.
- Drivers obtain libraries and media with tools they already have (HTTP fetches saved as session files, files loaded from disk, generated images, uploads). Vizier adds no download path.
- A version still has exactly one page, `index.html`; several pages and other HTML files are out of scope.
- One driver drives an app at a time (spec 072), so one staged change per app is enough; there is no merging of staged work.
- The person does not see staged changes; showing them (or a preview) is a possible later addition.
- No screen changes: the version history and the app's data view do not show files in this feature.
- Out of scope: exporting or importing apps, any build, transpile or package install on Vizier's side, size or count limits, pages beyond `index.html`, and previewing staged changes in the open app.
