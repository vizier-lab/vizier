# Quickstart: omnisearch end to end

Everything runs offline on `dummyplug` agents, which answer plain text with filler and run the tool a JSON message names. Run `just run` with `dev.vizier.yaml` (SQLite), then repeat sections 1–6 on PostgreSQL (`VIZIER_DATABASE_URL` set). Automated versions go in `tests/dummyplug_e2e.rs` (`search_*`) and the service tests. Steps that need a real model are marked **live**; there are none.

`search` below means `GET /api/v1/search` with the session or an API key of the user named.

## Setup

1. As the administrator, create agents `pele` and `mara` on `dummyplug`, and a user `sam` with the default role.
2. In a new `pele` chat titled "Q4 supplier invoices", send `the two invoices from Hartmann still show the old VAT number`. **Expect**: a reply (dummyplug answers plain text with filler, not an echo).
3. In a new `mara` chat titled "Trip to Lisbon", send `aisle seat, back via Lisbon if cheaper`.
4. In `pele`, send `tools`, `memory_write`, then:

   ```json
   {"bundle":"notes","path":"finance/invoice-workflow","title":"Invoice workflow","content":"Check the VAT number, match the PO, file under /finance/2026."}
   ```

5. Attach `invoices-q4.xlsx` in the `pele` chat, then `tools`, `promote_artifact`, `{"name":"invoices-q4.xlsx","file":"invoices-q4.xlsx"}`.
6. In `pele`, run a tool that returns text containing `ZEBRA-TOOL-MARKER` (for example `memory_read` of a document whose content holds it).

## 1. Messages, chats, memory, artifacts in one agent (story 1)

- `search?q=invoice&agent=pele`. **Expect** groups `chats` (the chat title), `messages` (1: the message), `memory` (1), `artifacts` (1), each `total` exact; the message excerpt contains `invoices` with a match range on it.
- `search?q=invoi%20vat&agent=pele`. **Expect**: both words required; the message and the memory document match.
- Tool output is not searched. Dummyplug repeats a tool's result in its reply, which is a message, so this is covered by `tool_output_and_scheduled_prompts_are_not_found` rather than here.
- In the WebUI inside `pele`, press Ctrl K, type `invoice`, select the message row, press Enter. **Expect**: the chat opens scrolled to that message, which is marked and fades; the URL no longer has `at`.

## 2. Every agent (story 3)

- `search?q=lisbon`. **Expect**: `chats` and `messages` from `mara`, each with `agent.name` "Mara".
- In the WebUI inside `pele`, Ctrl K, Backspace, type `lisbon`. **Expect**: Mara's chat with her face and name.

## 3. Nobody sees what they can't open (SC-004)

- As `sam` (no access to either agent): `search?q=invoice`. **Expect**: `groups` empty. `search?q=invoice&agent=pele`: **403**.
- Share `pele` with `sam` at Chat. As `sam`: `search?q=invoice&agent=pele`. **Expect**: no `messages` or `chats` (the administrator's chats are not `sam`'s), no `memory` (Chat cannot read memory), and no totals hinting otherwise.
- As `sam`, chat with `pele`: send `sam's invoice question`. **Expect**: `search?q=invoice&agent=pele` now has `messages` total 1, only from `sam`'s chat.

## 4. Kept in step (FR-027)

- Send a new message with `PELICAN` in `pele`. **Expect**: `search?q=pelican` finds it within a few seconds.
- Delete the "Q4 supplier invoices" chat. **Expect**: `search?q=hartmann` has no results.
- Delete agent `mara`. **Expect**: `search?q=lisbon` has no results.
- Run Cleanup with a message age that trims the `PELICAN` message. **Expect**: `search?q=pelican` has no results.

## 5. Old messages after an upgrade (FR-028, SC-007)

These steps also check the storage conversion (story 8). Before step 2, record the state through the API on `master`: `GET /api/v1/agents`, each agent's config and shares, each agent's conversations with titles, `GET` of every chat's full history, every schedule and every trigger, saved as JSON files.

1. On `master`, build and run; create `pele` and send `legacy walrus message`. Stop.
2. On this branch, start the same workspace. **Expect**: startup does not wait (the server answers at once); the log says the message index is being filled; `search?q=walrus` returns it once `indexing` is `false` (on a small workspace, seconds).
3. Kill the process during the backfill on a large workspace, start again. **Expect**: it resumes; no duplicate results.
4. Record the same API state on this branch and diff it with the files from `master`. **Expect**: no differences (SC-008).
5. On `master`, give `pele` a shell environment value `SHELL-MARKER-789`, share it with `sam` at Collaborator, add a schedule `weekly-digest` (`0 9 * * 1`) and a webhook trigger `new-booking`. Upgrade. **Expect**: the shell env value reads back as `SHELL-MARKER-789` in the agent's config, the database file has no plaintext `SHELL-MARKER-789` (`grep -a` on the SQLite file prints nothing), `sam` sees `pele` with the same access, and the schedule and trigger show unchanged.
6. On `master`, break one row by hand: `UPDATE task SET data = '{not json' WHERE slug = 'weekly-digest'`. Upgrade. **Expect**: startup completes; the log names `task`, the row and the parse error; `storage_quarantine` holds the row; every other schedule is listed.
7. Make the database read-only part way (SQLite: `chmod a-w` on the file after the first conversion is logged; PostgreSQL: revoke `CREATE`). **Expect**: startup stops with a message naming the table; after restoring write access, the next start converts the rest; no table is half-converted.
8. Repeat 1–7 on PostgreSQL.
9. Time the first start of a workspace with 10,000 agents, chat details, schedules and triggers in total. **Expect**: conversion adds under 10 s (SC-009).

## 6. Paging and filters (story 4)

- Send `invoice 1` … `invoice 30` in one `pele` chat. `search?q=invoice&agent=pele&kind=messages`. **Expect**: 25 results and `next`; the second page has the rest and no `next`; `total` is the same on both.
- In the WebUI, type `invoice`, press Tab until Chats. **Expect**: Memory and Artifacts counts shown; Pages faint and skipped; scrolling loads page 2.

## 7. WebUI only (stories 2, 5, 6, 7)

- Ctrl K with nothing typed. **Expect**: Recent, then every agent with "here" on the current one; choosing `mara` opens her last chat.
- Type `>new`. **Expect**: New chat with Pele, New chat with…, New schedule for Pele, Create agent, Import agent; choosing Create agent opens the usual dialog; Backspace twice returns to search with the Pele chip.
- Type `api`. **Expect**: Settings › API keys in Pages.
- Type `hartman` in `pele` after the chat was deleted. **Expect**: "Nothing in Pele for “hartman”" and "search every agent".
- Stop the server mid-search. **Expect**: agents and pages stay; one line says chats, memory and artifacts couldn't be searched, with Try again.
- At 390px: tap the top bar's search button. **Expect**: full-screen sheet with Cancel, 44px rows, no sideways scroll. Check light and dark.
- The rail: **Expect** the search button directly above the theme switch and Settings, pressed while the box is open.
