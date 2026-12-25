# Quickstart: checking it end to end

Offline, with `dummyplug` agents. Install **A** is `just run`; **B** is a second config with its own workspace and port. The automated versions are listed at the end.

## Setup on A

1. Agent `pele` on `dummyplug`. In chat send `tools`, `memory_write`, then `{"bundle":"notes","path":"places/lisbon","title":"Lisbon","content":"Trams."}`.
2. Addons: Brave Search with key `KEY-MARKER-1`. MCP: `github`, command `npx`, argument `SETTING-MARKER`, env `GITHUB_TOKEN=KEY-MARKER-2`. Another MCP server, `files`.
3. Schedules `morning-brief` (on) and `weekly` (off), a webhook `new-booking`, and 64 more schedules made through the API.

## 1. Pick (stories 1, 5, 7)

1. Open the agent card's menu. **Expect** Export directly above Config. Press it.
2. **Expect** the defaults of FR-006, and a bar naming `pele.vz` with a size.
3. Connections: leave out `files`. Automation: **expect** one row for schedules. Open it, search `morning`, include it, go back. **Expect** "1 included".
4. Review: press the Connections row. **Expect** that step, with `files` still off. Return and export.
5. `unzip -p pele.vz Vizierfile`. **Expect** `github` and Brave, no `files`, one schedule, no triggers, and `SETTING-MARKER` but neither `KEY-MARKER`.
6. As a user the agent is shared with: **expect** no Export in the menu, and a refusal at the address.

## 2. File type and settings (stories 3, 4)

1. Everything in Memory and files off. **Expect** still `pele.vz`.
2. "Include their settings" off. **Expect** `Pele.Vizierfile`. Export it. **Expect** no `MARKER` and no `GITHUB_TOKEN`.
3. Settings on, every connection left out. **Expect** a Vizierfile, and the switch off and fixed.

## 3. A picked item is gone

Open Export, delete `weekly` in another tab after including it, press Export. **Expect** no download, a message naming it, and the other choices kept.

## 4. Progress (story 2)

1. Make a large `.vz`: attach a 90 MB file and keep it as an artifact.
2. On B, with the browser's network slowed, import it. **Expect** the page at once, a moving bar, "x MB of y MB", "Checking the file…", then Choose.
3. Again, and cancel halfway. **Expect** nothing kept. Again, and stop B halfway. **Expect** the reason and Try again.
4. A copy with one byte changed: **expect** the reason on the page and a button to pick another.
5. In the desktop app: **expect** a moving bar with the size and no percentage.

## 5. Set up and create (story 6)

1. `pele.vz`: **expect** Set up to ask only for the keys.
2. `Pele.Vizierfile`: **expect** `github` to ask for its transport, command and environment too. Continue without them. **Expect** it to be refused on those rows.
3. Leave out both connections in Choose. **Expect** Set up skipped.
4. Create. **Expect** progress, then "Creating…", then the chat. Send `tools`, `memory_read`, `{"bundle":"notes","path":"places/lisbon"}`. **Expect** "Trams."
5. A Vizierfile exported by 0.20.0-rc.1 from before this feature: **expect** its settings filled in.

## Automated

| Where | What |
|---|---|
| `agent_file` unit tests | file type table; Pick as boolean and list; required fields only in `needs` |
| `tests/agent_file_secrets.rs` | every kind, with a marker in each ordinary and secret field: neither is in a Vizierfile, no secret in a `.vz` |
| `tests/agent_file_import.rs` | settings satisfy a requirement; HTTP MCP server from a bare requirement; an older file; a bad setting is a 422 and stages nothing |
| `vizier-http/tests/agent_file.rs`, conformance | the `POST`, `export_items_gone`, permissions, both transports |
| `tests/dummyplug_e2e.rs` | an agent exported by picks answers on another install with only those |
| `app/src-tauri/tests` | saving a `POST` answer from the engine and from a server account |
| vitest | upload progress, cancel and errors; step gating; choices to request; replacing an open import; boundary |

## What was checked, 2026-12-25

In Chromium, with two servers built from this branch (A and B), dummyplug agents, and 66 schedules:

- **1, 2, 3**: picks, the file's type, and an item deleted meanwhile, as expected. The archive had only the picks and no `KEY-MARKER`; the Vizierfile had no `MARKER` at all. Export's place in the menu was checked against a mocked API.
- **4**: a 60 MB archive with the upload slowed. The percentage climbed from 2 to 100. Cancel, a server killed halfway, Try again and a damaged file, as expected.
- **5**: from the `.vz`, only the keys were asked for, and the agent arrived with its memory, one schedule and both connections. From the Vizierfile, all three connections asked for their settings and Continue was refused on their rows. A file from before this feature is imported by a test.
- **Accessibility**: Export from start to end by keyboard; both themes; both pages at 390 px wide, against a mocked API.

**Not checked**: a real screen reader, and the pages inside the desktop app's window. Saving a posted file there is covered by tests against the engine and a server account.
