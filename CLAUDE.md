# CLAUDE.md

Guidance for Claude Code and other agents working in this repository (`AGENTS.md` is a symlink to this file). Keep it short: detail belongs in `docs/architecture/`.

## What this is

Vizier is a Rust AI agent framework. `vizier-core` is the engine as a library; the `vizier` binary runs many concurrent agents on it, each with its own provider, tools, memory and identity, exposed over Discord, Telegram and HTTP (REST + WebSocket + a bundled React WebUI). The desktop app (`app/`, Tauri) hosts the same engine in-process. Storage is embedded SQLite by default (PostgreSQL optional); agent memory is markdown documents in the database; user bytes live in a blob store (local or S3).

**Before changing an area, read its note in [`docs/architecture/`](docs/architecture/README.md).** It holds the invariants this file only lists. Feature history is in `specs/NNN-*/`; user docs are `docs/src/`.

**Use and maintain the [feature map](docs/feature-map.md).** Check it first to jump straight to a feature's entry-point files across `vizier-core`, `vizier-http`, `webui/`, `cli/`, and `app/` without broad searching. When a change adds, removes, renames, or moves a feature's entry points, update `docs/feature-map.md` in the same commit.

## Workspace

A virtual Cargo workspace (`default-members = ["crates/vizier"]`); every version lives in the root `Cargo.toml`. Dependencies point one way:

| Crate | Holds |
|---|---|
| `crates/vizier-derive` | derive macros |
| `crates/vizier-schema` | the Fleet bus contract (subjects, envelopes, `Bus` traits, `InProcess`). A leaf: depends on no workspace crate |
| `crates/vizier-core` | the engine: agents, tools, storage, providers, scheduler, `VizierRuntime`, Discord/Telegram readers. No web framework or CLI. Feature flags: `channel-discord channel-telegram channel-whatsapp provider-media addon-docker addon-documents addon-searxng utoipa telemetry` (`full` = all) |
| `crates/vizier-fleet` | Fleet roles (skeletons); roles never import each other |
| `crates/vizier-bus-nats`, `crates/vizier-bus-vizier` | the networked bus backends: NATS, and vizier's own (served by `--role bus`/`master`). Each depends only on `vizier-schema` |
| `crates/vizier-http` | axum REST/WebSocket, auth, OpenAPI, the embedded WebUI |
| `crates/vizier` | the binary: clap CLI, `--role`, onboarding, command socket, logging |
| `app/src-tauri` | the desktop app, **its own Cargo workspace** (`app/Cargo.lock`) |
| `webui/`, `design/` | the WebUI and its component library (Storybook), folders of this repo |
| `landing/`, `dummyplug/` | submodules: the website, the offline test model server |

New engine code goes in `vizier-core`, a new route in `vizier-http`, a new CLI flag in `vizier`. Core never reads `$HOME`/`$VIZIER_*` to find data and never exits the process. `legacy/` is the old WebUI: never edit, build or serve it. Details: [workspace.md](docs/architecture/workspace.md).

## Commands

```sh
just install      # submodules, npm i in design/ and webui/, cargo fetch
just run          # cargo run -- run --config dev.vizier.yaml   (just dev = hot reload)
just shutdown
just build        # build the WebUI
just app-dev      # desktop app with hot reload (app-build, app-test)
just landing      # website on :4321
just web-check    # what CI's web job runs: typecheck, token lint, vitest
just test-scripts # node --test scripts/*.test.mjs

cargo test --workspace
cargo clippy --workspace --all-targets
cargo test -p vizier-core --no-default-features --features <flag>   # one flag alone, as CI does
cargo test -p vizier --no-default-features --features role-worker   # one role alone, as CI does
cd webui && npm run typecheck
```

- **Build gotcha:** `crates/vizier-http/build.rs` runs `npm run build` in `webui/` on every build if `webui/node_modules/` exists; with neither that nor `webui/build/client/`, the build panics. Run `just install` first.
- **Lint hygiene**: clippy stays at zero warnings in both Cargo workspaces (root in Linux/WSL, `app/` on its own), advisory groups included. Fix what your change introduces; silence only per item with `#[allow(clippy::…)]` (the accepted ones are `too_many_arguments`, `large_enum_variant`, `result_large_err`) or with a one-line reason. New UI code adds no `lint:tokens` findings.
- **Never run `cargo fmt` on the workspace**: it is not rustfmt-clean, and fmt rewrites hundreds of files. Format only what you wrote.
- **End-to-end checks** use the offline `dummyplug` provider (no keys): send `tools`, a tool name, then the JSON request; `context` echoes the per-request context block. Protocol: `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`. The constitution requires this for any agent-observable change; `tests/dummyplug_e2e.rs` holds the automated ones.
- **CI is path-aware** (`.github/workflows/ci.yml`; `gate` is the required status). A new feature flag needs an entry in the `changes` job and in `full`; a new role needs one in `changes` and in `role-all` (the `policy` job checks). Each flag and role alone, and the desktop app on macOS and Windows (unless `app/` or `ci.yml` changed), is built only nightly or on a PR labelled `full-ci`; run the one you touched locally.

## Rules that are easy to break

Each links to the note that explains it.

- **Ownership fencing**: every write that advances in-flight work (turns, task runs, detached scripts, subagents, triggers…) goes through a fenced storage method that calls `check_fence` in its own transaction; `storage/sqlite/fence_tests.rs` pins one test per row. [runtime.md](docs/architecture/runtime.md)
- **The agent seam**: the gateway side (`core::service`, `vizier-http`) reaches agents only through `AgentsClient`, never a running agent's memory (`scripts/048-agent-state-read-check.sh`). [agents.md](docs/architecture/agents.md)
- **Authorization lives in core** (`vizier_core::service`, `access.rs`), not in HTTP handlers. [desktop.md](docs/architecture/desktop.md)
- **An API change carries its proto**: after adding, changing or removing a REST operation or payload type, run `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync` and commit the `.proto` files with `field-numbers.lock`; a new operation also needs its handler in `crates/vizier-grpc/src/services/`. Never edit the generated files by hand. [grpc.md](docs/src/fleet/grpc.md)
- **Adding a tool**: implement `VizierTool` in `agents/tools/<name>.rs`, pick a `ToolCategory` (a new category is appended to the end, never inserted), add it to the `every_tool_is_in_its_category` table, register it in `BaseTools::new()`, and decide on `LEARNING_TOOL_NAMES`. A removed tool name goes in `RETIRED_TOOL_NAMES`. `///` docs on tool `Input`/`Output` types become the JSON schema the model reads. [tools.md](docs/architecture/tools.md)
- **Side chats leave no trace**: a new per-request write in `agent_process` must be gated on `records_session_activity` (`btw_tests`). [agents.md](docs/architecture/agents.md)
- **Scheduled-run framing** is chosen on the session's channel (`is_scheduled_task()`), never on the request kind: dreams and reflections send `Unattended` too. [scheduler.md](docs/architecture/scheduler.md)
- **Reflections and dreams** run with nobody there: their scripts reach only `LEARNING_TOOL_NAMES`, a reflection adds nothing to the chat it reads, and a new write that should appear in the journal is recorded with `learning_record_change`. [scheduler.md](docs/architecture/scheduler.md)
- **Integrations** are written only through `integrations/service.rs`; nothing branches on a kind id. What an agent may use is asked through `integrations/effective.rs`, never `list_agent_integrations`: an administrator may have turned it off, and only `effective::in_use` fills in the secrets that settings name (`${secret:NAME}`). What it returns is never shown or saved. [integrations.md](docs/architecture/integrations.md)
- **Platform senders** come only from `platform_links::sender::resolve` + `stamp`; key per-person limits on `PlatformPerson::key()`, never the label. [integrations.md](docs/architecture/integrations.md)
- **A person's notes** reach a model only through the `## Who is writing` section (`system_prompt/person.rs`), for the one person a turn answers: never the owner block, a second person's notes in one turn, history or logs. [agents.md](docs/architecture/agents.md)
- **Time**: no `Utc::now`/`DateTime<Utc>` in new code (`Timestamp = DateTime<Local>`); text columns sorted as text are written through `time::stored`. [time.md](docs/architecture/time.md)
- **Storage**: one `SqlStorage` over SQLite and PostgreSQL through the `Dialect` boundary; no parallel PostgreSQL trait impls. PostgreSQL schema changes are ordered files in `storage/sql/postgres/migrations/`. [storage.md](docs/architecture/storage.md)
- **Apps** live in the desktop app (`app/src-tauri/src/apps/`), never in the engine: an agent reaches them only through client tools, so anything added to the engine for them must serve any client. [apps.md](docs/architecture/apps.md)
- **Projects** live in the desktop app (`app/src-tauri/src/projects/`), never in the engine. A project tool states every action it takes to the policy before it runs, and refusals are results with `status`. [projects.md](docs/architecture/projects.md)
- **Remote mode**: a client tool is lent to other devices only by its mark (`device.remote`), and only to its person (`VizierRequest.borrower` against the host record). [tools.md](docs/architecture/tools.md)
- **Companion mode**: whether an agent may see or do something on the person's screen is decided in `app/src-tauri/src/companion/`, never in the page; only `platform/` knows the system. [companion.md](docs/architecture/companion.md)
- **Telemetry**: content-bearing span attributes stay behind `capture_content()`; a new `VizierRequest` literal uses `..Default::default()`. Model calls take a `&UsageScope`. [observability.md](docs/architecture/observability.md)
- **Per-agent isolation**: MCP clients and the shell belong to one agent; no global singletons.
- **WebUI transport seam**: only `webui/app/api/transport/` may call `fetch`, open a WebSocket, build `/api/v1` URLs or import `@tauri-apps/*` (`boundary.test.ts`). [webui.md](docs/architecture/webui.md)
- **WebUI dismissal**: every modal, popover, menu or floating panel has a visible close, closes on Escape and on an outside press. Use design's `Dialog`/`Modal`/`SlideOver` or `useDismiss`; never hand-roll a `pointerdown` listener.
- **Color tokens**: a new `--vz-*` color token needs a role in `webui/app/lib/themes/roles.ts` (`vizier.test.ts`). [webui.md](docs/architecture/webui.md)

## Conventions

- **Compatibility code is tracked for removal before 1.0.0 in [#82](https://github.com/vizier-lab/vizier/issues/82).** Don't delete a migration, legacy shim or `legacy`/`migrated_from` field as dead code. When you add one (a startup migration in `dependencies.rs`, an `add_column_if_missing`, a `Legacy*` type, a lenient deserializer, an old-name alias, a refusal kept for old clients), add a checklist entry to #82. A temporary migration never blocks startup: it logs and retries on the next start.
- **Connections vs integrations**: people see *Connections* (channels, addons, MCP servers) in the WebUI, the app and user docs; *integration* is the backend term (types, tables, routes, permission ids, `integrations/`). Never show "integration" to people, and don't rename backend code to match. [PRODUCT.md](PRODUCT.md)
- **Errors**: `crate::Result<T>` / `VizierError`; convert with `throw_vizier_error(prefix, err)`. No `unwrap()`/`expect()` outside tests and `main`'s bootstrap.
- **Logging**: `tracing` only, never `println!`.
- **Extensibility is trait-based**: implement the trait and register it in its module constructor; don't branch on type in dispatch code (`.specify/memory/constitution.md`).
- **Comments**: explain *why*, briefly. Don't restate the code, narrate history, keep commented-out code, or cite spec, research or task ids (`FR-012`, `research R4`, `T031`); the spec folder is the place for that. Issue numbers (`#82`) are fine. `///` on tool `Input`/`Output`, OpenAPI and clap types is user-facing text: keep it accurate.
- **Conventional commits** for every commit message **and PR title**, here and in submodules: `type(scope): subject`, `!` for breaking. The changelog is `git-cliff` (`cliff.toml`).
- **Spec branches** (`NNN-short-name`) exist under the same name in the workspace and each submodule; use `just checkout|status|pull|commit|push|branch-rm|worktree <branch>` rather than raw git across repos.

## Design first

Every UI change is designed and reviewed before UI code is written.

- A new screen, a layout change, a new component or a new visual variant is shown as a mockup first, then built in `design/` (with a story), then used in `webui/`. Never design in code and screenshot it after.
- Any medium will do: a design tool, a dummy `.html` file, an ASCII mockup or a sketch. If a design tool is unavailable, don't stall; use one of the others. Skipping the mockup does not satisfy the rule.
- Read [`DESIGN.md`](DESIGN.md) first: the colors, type, layout and component rules every screen follows. A change to one of those rules updates it in the same commit.
- Start from what exists: the Storybook catalogue in `design/` and the screen you are changing. Match it, in both themes, rather than inventing a new look.
- Storybook is the source of truth for implemented components; when a design and its implementation both change, change the design first.
- No mockup is needed for copy edits, backend work, or a fix that restores an existing look: say so in the summary. Shipped work is not retrofitted.

<!-- SPECKIT START -->
For additional context about technologies to be used, project structure,
shell commands, and other important information for the current feature, read
`specs/108-user-profile/plan.md`.
<!-- SPECKIT END -->

- **Model collections**: every model choice in an agent file is rewritten by `agent_file/collections.rs`; add new choice sites there, and check role limits through `model_access.rs`. [providers.md](docs/architecture/providers.md)