# Implementation Plan: Home, Import and Export, and Better Apps

**Branch**: `106-home-import-and-apps` | **Date**: 2027-01-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/106-home-import-and-apps/spec.md`, mockup `design/mockups/export-import-refine.html`

## Summary

Redo the way into and out of Vizier (rail Import, one-press agent export, two-step agent import, a chat-like Home), and give desktop apps a file of their own, a description-first start, icons and pictures, version lines, duplicate, and a sidebar drawn by Vizier. All of it is UI and desktop-shell work: the engine, the REST API and the agent file do not change ([research R1](research.md)).

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript with React and react-router

**Primary Dependencies**: existing only. `zip` is added to `app/src-tauri/Cargo.toml`; it is already built for `vizier-core`

**Storage**: the app folders on the person's computer (JSON records, blobs, SQLite per app); browser local storage for the sidebar

**Testing**: `cargo test` in `app/` (`just app-test`, with `dummyplug`), vitest in `webui/` and `design/`, `node --test scripts/*.test.mjs`

**Target Platform**: desktop app (macOS, Windows, Linux); web and server editions for Home, the rail and agent export and import; phone widths

**Project Type**: desktop app and web UI

**Performance Goals**: sidebar changes shown within 1 s for up to 200 rows (SC-009)

**Constraints**: app export and import work with the server unreachable; an app file is untrusted input

**Scale/Scope**: 10 user stories, 54 requirements

## Constitution Check

| Principle or gate | Result |
|---|---|
| I. Lean | Pass. No new dependency in the tree, no new crate or flag |
| II. Trait-based extensibility | Pass. New driver behavior stays in `AppTool` implementations; the file kind check is one function with two outcomes, not dispatch over a growing set |
| III. Self-contained | Pass. Nothing external; app files work offline |
| IV. Portability | Pass. Paths through `std::path`; entry names are checked, never used as paths |
| V. Errors and logging | Pass. The apps code uses `anyhow` as it does today; no `println!` |
| Design before UI code | Pass. Mockup approved 2027-01-01. New components go into `design/` with stories first |
| API change carries proto | Not applicable: no REST change |
| Dummyplug e2e | Required for the driver tools and the first message: [quickstart.md](quickstart.md) |
| Lint hygiene | Both Cargo workspaces at zero warnings; `just web-check` |

Re-checked after design: no violations.

## Project Structure

### Documentation

```text
specs/106-home-import-and-apps/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md
├── contracts/   app-file.md  app-sidebar.md  desktop-app.md
└── tasks.md     (by /speckit-tasks)
```

### Source

```text
design/src/
├── components/Shell/Rail.tsx        Import tile; the create dialog usable on phones
├── components/{AgentFaces,IconPicker,AppRow,AppHeader}
├── components/AppSidebar/           new
└── icons/                           more icons and the app icon catalogue

webui/app/
├── routes/       home, agent-export, agent-import; new-app and import-app (new)
├── screens/      home/, agents/{export,import}/, apps/, shell/ (ShellRail, MobileNavDrawer)
├── layouts/AppShell.tsx             app sidebar slot
├── lib/          importKind.ts (new), importDrop.ts, apps/sidebar.ts (new)
├── stores/       appImport.ts, appSidebar.ts (new)
├── api/          transport (saveFile result, app file parts), endpoints/apps.ts
└── kit/          runtime.ts: the sidebar ability

app/src-tauri/
├── src/apps/     bundle.rs (new: export, inspect, add, duplicate), store, routes, frame, staged, tools/
├── src/          shell.rs (save result and cancel, app file commands)
└── assets/       app-guide.md, app-icons.txt (new)

scripts/          app-icons.test.mjs (new), ui-kit-reference.test.mjs
docs/             feature-map.md, architecture/apps.md, src/configuration/apps.md and the import and export pages
DESIGN.md         Home, rail, drop target, arrow direction, app sidebar
```

**Structure Decision**: extend the existing modules. The one new Rust module is `apps/bundle.rs`, because writing, checking and copying an app share their rules.

## Delivery order

Each step leaves the app working and matches the spec's priorities.

| # | Stories | Holds | Depends on |
|---|---|---|---|
| 0 | — | `just install`; `design/` pieces and stories for steps 1–4 | — |
| 1 | US1 | Import tile, kind check, drop rules, arrow directions | 0 |
| 2 | US2 | one-screen export, save result and cancel | 0 |
| 3 | US3 | two-step import, Review summary | 0 |
| 4 | US4 | Home and first run | 1 |
| 5 | US5 | `bundle.rs`, export dialog, import page | 1, 2 |
| 6 | US6, US7 | new app page, names by person, icons and pictures | 5 for pictures in app files |
| 7 | US8, US9 | version lines, duplicate, Export first | 5 |
| 8 | US10 | sidebar | — |

Docs and the feature map change in the step that changes the behavior.

## Risks

- **An imported app is someone else's code.** The checks in [contracts/app-file.md](contracts/app-file.md) need a test per refusal (SC-005), including a database with an added trigger.
- **The sidebar is the largest step** and has its own limit: a press in it cannot open a file picker in the page (research R12).
- **Changing `Transport.saveFile`** touches every caller that saves a file; they must treat `cancelled` as nothing having happened.

## Complexity Tracking

None.
