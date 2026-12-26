# Implementation Plan: Passing files to subagents and consulted agents

**Branch**: `098-delegation-file-sharing` | **Date**: 2026-12-26 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/098-delegation-file-sharing/spec.md`

## Summary

Subagents (059) and consultations (064) share one engine, `Subagents`, so files are added there
once. **Going out**, the delegation tools take `files` (session file names); the engine records them
in the helper's conversation and puts them on the request as ordinary attachments, so the existing
admission path tells the helper about them. **Coming back**, the files a helper queued with
`send_session_file`/`send_attachment` are recorded in the hiring conversation in the same
transaction that settles the row, and named in every form the outcome takes (wait, read, delivery).
Upload blobs are shared by id, never copied. One new column, no new dependency, no new route, no UI.

## Technical Context

**Language/Version**: Rust, the workspace's pinned toolchain and edition

**Primary Dependencies**: existing only (`rusqlite`/PostgreSQL through `Dialect`, `serde`, `schemars`)

**Storage**: one nullable `subagent.outcome_files` JSON column on SQLite and PostgreSQL; existing
`session_file` rows and upload blobs

**Testing**: `cargo test -p vizier-core` (engine, storage and fence tests), `vizier-grpc`
`proto_in_sync`; end-to-end: `crates/vizier-core/tests/dummyplug_e2e.rs` and the steps in
[quickstart.md](quickstart.md)

**Target Platform**: every platform the engine ships on, the desktop app included

**Project Type**: engine library change with an additive API payload

**Performance Goals**: handing over a session file moves no bytes, whatever its size; only a
returned artifact is copied

**Constraints**: ownership fencing; each outcome reaches the delegator once; two storage backends;
delegation without files unchanged

**Scale/Scope**: at most 10 files per message, 8 consultations per call; six tools gain a field

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1.*

| Rule | Before | After design |
|---|---|---|
| I. Lean by Default | Pass | One column and one small module; reuses upload blobs, `add_session_file` naming and request attachments |
| II. DRY, trait-based | Pass | Both families go through `Subagents`; the free-name logic is extracted and shared, not copied |
| III. Self-contained | Pass | No service or dependency |
| IV. Portability | Pass | No OS-specific code |
| V. Errors and logging | Pass | `VizierError`/`Refusal` and `tracing` |
| API change carries its proto | Applies | `SubagentSummary` gains fields: regenerate the proto, field numbers and WebUI schema |
| End to end through dummyplug | Applies | Scripted in quickstart, automated in `dummyplug_e2e.rs` |
| Run the binary for migrations | Applies | Quickstart section 6 |
| Design before UI | Not triggered | No UI change |

No violations, so no complexity tracking.

## Project Structure

### Documentation (this feature)

```text
specs/098-delegation-file-sharing/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/delegation-files.md
├── checklists/requirements.md
└── tasks.md              # created by /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── agents/
│   ├── subagents.rs                     # carry files through open/reply/ask/turn_ended; render_update
│   ├── subagents/files.rs               # NEW: resolve names, record for the helper, prepare returns
│   ├── subagents/tests.rs
│   ├── process.rs                       # TurnEnd::Replied carries the reply's attachments
│   ├── agent/system_prompt/{worker,consultation}.rs
│   └── tools/
│       ├── subagents.rs, consultations.rs           # `files` inputs and descriptions
│       └── session_files/send_attachment.rs         # 10-file limit in a helper's conversation
├── schema/subagent.rs                   # OutcomeFiles, row field, summary fields
└── storage/
    ├── subagent.rs                      # settle/ask take the files
    ├── sqlite/{mod,subagent,session_file,fence_tests}.rs
    └── sql/postgres/{migrate.rs, migrations/0035_subagent_files.sql}
crates/vizier-core/tests/dummyplug_e2e.rs
crates/vizier-grpc/                      # regenerated proto and field-numbers.lock
webui/app/api/schema.d.ts                # regenerated types only
docs/architecture/{tools,consultations}.md
docs/src/configuration/{agents,consultations}.md
```

**Structure Decision**: everything new lives in `vizier-core` beside the subagent engine. The file
logic gets its own module because `subagents.rs` is already over 1,000 lines. `docs/feature-map.md`
gains that module only if its row for subagents would otherwise mislead.

## Implementation order

1. **Schema and storage**: `OutcomeFiles`, the column on both backends, the shared free-name helper,
   `settle_subagent` and `ask_subagent` with files; storage and fence tests.
2. **Send (Story 1)**: resolve, record, attach; tool inputs; refusals; unit and e2e tests.
3. **Return (Story 2)**: the turn end, summaries, delivery text, the limit; unit and e2e tests.
4. **Question (Story 3)**: files on both ask tools.
5. **Finish**: prompts and descriptions, regenerated API files, docs, the
   [#82](https://github.com/vizier-lab/vizier/issues/82) entry for the SQLite column, clippy, the
   manual migration run.

Stories 1 and 2 are independent once step 1 is done.

## Risks

- **A blob removed while being handed over.** Cleanup counts references before deleting, so a file
  is safe once recorded. A small window remains between lookup and record; see research D2.
- **Migration number.** `0035` is the next free one here. Another branch may take it first; renumber
  on rebase.
- **Mixed versions in a Fleet.** An older helper host records no returned files. All new fields are
  optional, so nothing fails.
