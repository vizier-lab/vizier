# Verification record: 071 Agent Apps

**Date**: 2026-11-29, Windows 11. Run on the working tree before it was committed.

Everything ran on the offline `dummyplug` provider. No real provider, secret or integration was used.

## Automated checks

| Check | Result |
|---|---|
| `cargo clippy --workspace --exclude vizier --all-targets` | pass: no errors; 149 warnings, none left on a line this branch changed |
| `cargo test --workspace --exclude vizier` | 2511 pass, the 2 Windows failures below |
| `cargo test -p vizier-core --no-default-features` | 2279 pass, the 2 Windows failures below |
| the same with `--features subapp` | 2305 pass, the 2 Windows failures below |
| `cd app && cargo check` | pass |
| `node --test scripts/*.test.mjs` | pass (12) |
| design and WebUI typecheck | pass |
| `webui/openapi.json` and `schema.d.ts` against the code | current |
| WebUI vitest | pass (154 files) |
| design vitest | 26 failures, the same 26 on the unchanged base (`Sigil`, `Dialog`, `NotificationItem`, `Picker`, `SetupItem`) |
| token lint (design and WebUI) | fails on findings older than this branch; the one value the branch added is fixed |
| `scripts/apps-e2e.mjs` against a local server | pass (4 checks) |

**Not covered**: the server binary crate `vizier` does not compile on Windows (`daemonize` is Unix
only), so it was left out. This branch does not change that crate; CI on Linux checks it.

**Windows failures that predate this branch** (files unchanged): `projects::path::tests::absolute_escaping_and_missing_paths_are_refused`
and `skill::scopes::tests::a_slug_in_both_project_roots_appears_once_and_agents_wins`.

## Found and fixed during verification

1. Listing an agent's conversations failed in a build without `subapp` ("no such table: app"), and
   would have failed on a PostgreSQL server. App tables are now read only where apps are on
   (`apps::enabled`); without apps their conversations are neither listed nor woken.
2. A file the page added and then sent was stored twice in the conversation (`name (2)`).
3. On a phone, Escape in the driver picker also closed the chat sheet.
4. The error for a badly named schedule did not say what a valid name is, and the contract's example
   used one that is refused.

## Quickstart

"Test" means an automated test covers it. "Browser" means it was checked in the built-in browser
against `dev_serve` with apps on (the HTTP server that desktop web access uses, not the desktop app). "MVP run" is the browser pass made when user stories 1 to 3 were built.

| Section | Result |
|---|---|
| §0 edition and startup | Test: no app routes with apps off; PostgreSQL refused. **Not run**: `just app-dev` on a fresh and an existing workspace, and `just run` in a browser |
| §1 create | Test. Browser (MVP run): New app from the +, discarding an unused draft, Add to rail |
| §2 use | Test. Browser (MVP run): data kept after a reload, resizing the chat. Browser: a write from the page. **Not run**: restarting the desktop app |
| §3 change | Test. Browser (MVP run): version history and rollback. **Not run**: `/btw` and steering inside an app chat |
| §3a reading and the guide | Test |
| §3b conversations and waking | Test. Browser: several conversations (MVP run), the schedule's own conversation |
| §3c notifications | Test (link and title). Browser: toast and rail count for a reply in a conversation not on screen. **Not run**: opening a notification from Home |
| §3d locking | Test. Browser (MVP run): lock and unlock |
| §4 switch the driver | Test. Browser: picker, switching, a former conversation, the phone picker |
| §5 no driver | Test, including the skipped schedule run. Browser: the no-driver screen and its notification |
| §6 functions and schedules | Test. Browser: a listed function called from the page, the scheduled card. **Not checked**: a tile badge set from a function |
| §7 rail | Browser: moving a tile with Alt+Up, kept after reload (when the server held the order; it is in the browser again now). **Not run**: dragging |
| §8 files and messages | Test. Browser: a send on load refused, a message and a file sent from the page with the "from" mark. **Not run**: the OS file picker (`vizier.files.pick`) |
| §9 page tools | Test, `apps-e2e.mjs`, and Browser: a typed message calls the page's tool |

## Success criteria not measured

SC-002 (a save appears within 200 ms) and SC-004 (a new driver changes the app first time, 9 of 10
trials) were not measured. SC-007 (a later chat feature works with no app code) can only be checked
after this ships.

## Differences from the documents, for review

- A page-sent message's page tools are answered by the tab that opened the conversation last, which
  with two tabs on it may not be the one that sent the message.
- Per-function page approval (the Page access dialog) was removed after the runs above: a page calls
  any function its app lists for it, without asking the person, with the driver's tools and secrets.
- The "missing N" text in the chat header, the former-driver note, the schedule card and the phone
  layout were built without a drawing.

## Changed after these runs (2026-11-29)

At the owner's request: no per-function page approval; page-sent messages carry the page tools; the
rail order stays in the browser; a new app is named by the person and nothing removes a draft by
itself; changes build on the latest version.

Checks after those changes: clippy has no errors; 2509 workspace tests, 2278 with no optional
features and 2304 with `subapp` pass, apart from the 2 Windows failures; app `cargo check`, script
tests, WebUI typecheck and tests, and the touched design stories pass; the design suite and token
lint fail only on the older findings.

Browser after those changes: a listed function runs from the page without asking; a button's message
calls the page's tool; New app asks a name and icon, and the draft stays after leaving it and
reloading; a draft shows its chosen icon; Add to rail asks the same with the page's title filled in;
Alt+Up moves a rail tile and the order is kept in the browser.
