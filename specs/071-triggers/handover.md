# Handover: Triggers (071)

**Date**: 2026-11-29 · **Branch**: `071-triggers` · **Issue**:
[vizier-lab/vizier#220](https://github.com/vizier-lab/vizier/issues/220) · **PR**:
[vizier-lab/vizier#227](https://github.com/vizier-lab/vizier/pull/227)

## Status

Built, and changed after the first review of the pull request. The branch sits on upstream master
`8b00ba7e`; spec number **071**, PostgreSQL migration **0020**.

| Review point | State |
|---|---|
| Drop the per-trigger tool allow list | Done: a run has the agent's tools; a monitor's check is filtered by `check_may_call` |
| Replace the conversation destination with a report view | Done: latest report as the main content, run list beside it |
| Treat all channels the same | Done: `ToolContext.direct_message`, from what the channel reader stamps |
| Unavailable agent | Done: retry waits 5 minutes; an unreachable agent counts towards nothing |
| Approving an edit rotated the secret | Done: `Trigger.secret_held`; a save cannot set the generated secret |
| Run detail payloads unframed | Done |
| No notice for events failing in recovery | Done |
| `approve` not tied to a version (optional) | Left as is |

## Read first

[spec.md](spec.md) (behaviour), [plan.md](plan.md), [research.md](research.md) (why),
[data-model.md](data-model.md), [contracts/](contracts/), [tasks.md](tasks.md),
[quickstart.md](quickstart.md). User docs: `docs/src/configuration/triggers.md`.

## Done on 2026-11-28

| Fix | Notes |
|---|---|
| Runs resumed after a restart are closed | `open_trigger_runs`; a restart test that fails without it |
| Agents cannot widen a monitor's tools | A new or rewritten script gets `memory_read`; an unchanged one keeps a person's grant; `test_trigger` refuses while awaiting approval and never exceeds the turn's scope |
| Scope on delivery turns (FR-030) | Table `trigger_work_scope`; replies to workers never widen it; per-path tests |
| An empty tool scope allows nothing | It used to allow everything |
| Removed triage model (FR-042) | Marked `needs_attention` and told once, found when the next event is triaged |
| People cannot save triage with no model | |
| Operator settings (FR-025, 029, 048) | `triggers:` in the config file |
| Control gate (FR-039) | Triage and runs start only where it is open; intake still records |
| Oversized body (FR-022) | `413` only after the secret |
| Lost updates | Targeted writes for firing time, summary time and attention |
| Expired delivery ids | Deleted by the daily purge |
| WebUI tool list | Trigger tools named on the activity trail; `scripts/trail-tool-categories.test.mjs` was failing and passes |
| `webui/openapi.json`, `app/api/schema.d.ts` | Regenerated |
| Trigger storage tests | Also run on PostgreSQL now |
| False error after deleting a trigger | The open list read the deleted trigger again and reported "Couldn't load what happened". A `404` there is no longer reported |

## Gaps left

| Gap | Requirement |
|---|---|
| A webhook run has all of the agent's tools while its payload is outside data. Accepted until a stricter limit for unattended sessions lands | FR-030 |
| A turn started by finished background work or a wake (not a message or a pressed answer) carries no sender, so it is offered no trigger tools (a Telegram DM was named by its chat id before) | FR-041 |
| A triage model the provider itself rejects fails open but is not marked `needs_attention` | FR-042 |
| No generic long-running source: only the built-in monitor has one | FR-004 |

## Not verified

- **Real services**: no real webhook sender, chat bot or paid model.
- Quickstart steps 15 and 16 (need a real bot). It ran on SQLite only, with stand-in models.
- S3 storage tests (no MinIO); the desktop app; the docs site build.
- In the browser after the review changes: the approval page, a view-only person, the light theme.

## Test results (2026-11-29, after the review changes)

| Suite | Result |
|---|---|
| `cargo test --workspace` | 2676 passed; 3 `lsp_host` tests fail on this Mac (they passed in CI before the changes), and the intermittent one below failed |
| Clippy, workspace and each role alone (CI lints) | clean |
| Each role's tests alone | passed |
| `vizier-core` with no features, and with `channel-discord`, `channel-telegram` | only the `lsp_host` three and the intermittent `dummyplug_e2e::scripts_ending_as_a_turn_closes_are_delivered_once`, which also failed 1 of 8 runs on untouched `8b00ba7e` |
| `vizier-core` unit on PostgreSQL | 2237 passed |
| `webui` typecheck, vitest; `node --test scripts/*.test.mjs` | clean; 1784 passed, 1 skipped; passed |
| Quickstart, on the `vizier` binary | 22 of 24 on SQLite with stand-in models; 15 and 16 not run |
| Browser | report page, older run, Events tab, inbox link, monitor page and form, phone width |

## Run it

Use the stable toolchain (the project needs Rust 1.96; the default here is 1.94.1). The
language-server tests need their fixture built first.

```sh
cargo +stable build -p vizier-core --example fake_lsp
```

```sh
cargo +stable test -p vizier-core --no-fail-fast --features channel-discord,channel-telegram,addon-docker,addon-documents,utoipa,telemetry
```

```sh
cargo +stable test -p vizier-http
```

PostgreSQL tests need a database with the `vector` extension and `VIZIER_TEST_DATABASE_URL` set.
`node_modules` is installed in `design/` and `webui/`, so building `vizier-http` also builds the WebUI.

## Where the code is

Under `crates/vizier-core/src/`:

| Path | Holds |
|---|---|
| `triggers/mod.rs` | accept, triage-then-run loop, dispatch, finish, resume, tick, redaction |
| `triggers/{kind,webhook,monitor}.rs` | the kind trait, webhook checks, monitor source |
| `triggers/{triage,delivery,access}.rs` | verdicts, results and summaries, permissions |
| `storage/{trigger.rs,sqlite/trigger.rs}` | `admit_event`, `start_trigger_run`, `close_trigger_run` |
| `agents/tools/mod.rs` | `check_may_call`, `DirectMessage` |
| `agents/tools/triggers/` | the nine agent tools |
| `service/triggers.rs` | people's operations and authorization |

HTTP: `crates/vizier-http/src/api/v1/hooks.rs` (public address) and `agents/triggers.rs`.

## Decisions to keep

- Results go only to the person who set the trigger up; the agent's owner is the fallback.
- Every trigger an agent creates waits for approval. The agent never sees a webhook secret; only the
  first approval issues a fresh one.
- No per-trigger tool allow list, and no conversation destination (review, 2026-11-29).
- 20 runs an hour per trigger, counting only important events; adjustable or off.
- Triage is optional, any configured model, and fails open.
- A chat sender is identified by the account link of spec 069, never by a typed profile id; trigger
  tools are for direct messages only, on every channel.
- Each kind picks its full-queue policy: a webhook drops the oldest, a monitor refuses the new one.

## Remaining work, in order

1. Push, answer the review and update the pull request description.
2. Redraw the mockup if it should keep following the build.

## The page

`webui/app/routes/{triggers,trigger,trigger-edit}.tsx`, `screens/triggers/`, `lib/triggers.ts`,
`api/endpoints/triggers.ts`, `stores/triggers.ts`. In `design/`: a `zap` icon, a count on `NavItem`
and `ContextSidebar`, and a compact `ProgressBar`.

The drawing follows the build (decided 2026-11-28): the mockup frames were redrawn from the page's
code and screenshots. What that settled, all from using existing components:

- The kind is chosen with radios, and a list shows "Latest" without a run's duration.
- A run shows its reply and events in place: the chat reader cannot open a trigger conversation, so
  there is no "Open conversation".
- The approval page chooses the triage model in a dialog from its Approve button.
- The empty state stacks a button per kind inside one dashed box.
- The side panel is one card with rules between sections.

A saved signing secret cannot be removed from the form: a blank secret keeps it. Sending `null`
removes it through the API.

Open pages read again on an inbox notice or the person's own action, so an ignored event shows on
the next of those or on reload.

## The mockup (2026-11-28)

**Outdated since the review**: it still draws tool access, the destination and the Runs and Events
tabs instead of the report view.

Page `Triggers · mockup` of `Vizier shell.figcraft` (outside the repo): list, empty, new
webhook, webhook detail, stopped monitor, approval, secret shown once, triage model dialog and notes.
The redrawn frames are saved.

- A `Triggers` sidebar item after Schedule; a task-style detail page with settings in a side panel.
- Desktop dark only. Not drawn: view-only and no-permission states, edit and the monitor form,
  confirm dialogs, a test result, loading and errors, phone, light theme. The notes frame says how
  they behave.
- The frames keep the file's drawn shell, which is narrower on the left than the running app's.

The server side of the mockup is done: a trigger is read with `latest_run`, `runs_last_hour` and
`needs_person`, and `GET /agents/{id}/trigger-summary` counts them for the heading and the sidebar
badge.

One `vizier-http` test failed once on 2026-11-28 and passed in the five runs after; its name was not
captured. `--test triggers` alone passed 25 times in a row afterwards. One possible race, not
reproduced: the monitor source can check the new test's monitor while the test writes its record.
