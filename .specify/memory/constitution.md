<!--
Sync Impact Report
==================
Version change: 2.6.0 → 2.7.0
Modified sections (2.7.0):
  - Development Workflow & Quality Gates — new "An API change carries its
    proto": a change to the REST API regenerates the gRPC proto and serves
    the matching rpc in the same change. MINOR: adds a rule.
Templates requiring updates (2.7.0):
  - CLAUDE.md ✅ rule added
  - CONTRIBUTING.md ✅ regenerate command added
  - docs/src/getting-started/contributing.md ✅ same
  - .specify/templates/tasks-template.md ✅ polish phase gains a proto task
  - .specify/templates/plan-template.md ✅ no change (gates read from here)
  - .specify/templates/spec-template.md ✅ no change
(2.6.0:)
Version change: 2.5.0 → 2.6.0
Modified sections (2.6.0):
  - Development Workflow & Quality Gates — "Optional capabilities live
    behind a feature flag" names the `bus-*` family instead of `bus-nats`
    alone, so a second bus backend (`bus-vizier`, the bus vizier serves
    itself) has a flag name. MINOR: widens an allowed name family.
Templates requiring updates (2.6.0):
  - CLAUDE.md ✅ no flag family list to change
  - docs/src/configuration/build-flavours.md ✅ lists `bus-vizier`
(2.5.0:)
Version change: 2.4.0 → 2.5.0
Modified sections (2.5.0):
  - Development Workflow & Quality Gates — "Design before UI code" no longer
    names FigCraft or a local design file: any mockup medium satisfies it,
    and project files must not point at a contributor's local design files.
    MINOR: adds one prohibition (no local design paths in project files).
Templates requiring updates (2.5.0):
  - CLAUDE.md ✅ "Design first" section made tool-neutral
  - docs/architecture/webui.md, notifications.md ✅ design-file references dropped
  - CONTRIBUTING.md ✅ no change (already tool-neutral)
(2.4.0:)
Version change: 2.3.1 → 2.4.0
Modified principles: none
Added sections: none
Removed sections: none
Modified sections:
  - Development Workflow & Quality Gates — "`cargo clippy` and `cargo test`
    MUST pass" becomes "Lint hygiene": both Cargo workspaces stay at zero
    clippy warnings in every lint group (advisory ones included), a change
    fixes the warnings it introduces, suppression is per item and narrow,
    and new UI code adds no token-lint findings. The stale "there is no
    `just lint`/`just test`" note is dropped.
  - Development Workflow & Quality Gates — new "Comments carry the why":
    comments explain intent briefly; no restating code, no spec/research/
    task citations, no commented-out code; `///` text that becomes a schema
    or help text is product text.
  - Governance — `docs/architecture/` named beside `CLAUDE.md` as the
    day-to-day guidance (wording, made on 2026-12-05 with the CLAUDE.md
    split, recorded here).
Templates requiring updates (2.4.0):
  - CLAUDE.md ✅ comments rule already present; lint rule added
  - CONTRIBUTING.md ✅ checks section names the zero-warning bar
  - docs/src/getting-started/contributing.md ✅ same
  - .specify/templates/tasks-template.md ✅ polish phase gains a lint task
  - .specify/templates/plan-template.md ✅ no change (gates read from here)
  - .specify/templates/spec-template.md ✅ no change
Follow-up TODOs (2.4.0):
  - CI's clippy step still fails only on rustc warnings and the correctness
    and suspicious groups (`-A clippy::style -A clippy::complexity -A
    clippy::perf`); the wider bar is enforced in review until CI is
    tightened to `-D warnings`.
  - The design token lint is report-only in CI and has existing findings.
(2.3.1:)
  - Distribution & Technology Constraints — memory documents live in the
    database and export as markdown (spec 070); wording only, no principle
    changes.
(2.3.0:)
  - Development Workflow & Quality Gates — `design/` and `webui/` are folders
    of this repository, no longer submodules: a UI change is one branch and
    one pull request, and the matching-branch rule covers only `landing` and
    `dummyplug`. WebUI changes also pass the CI `web` job (`just web-check`).
(2.2.0:)
  - Development Workflow & Quality Gates — one rule: design before UI code,
    in whatever medium is available (FigCraft preferred, never required;
    a dummy .html or ASCII mockup is acceptable). Agents MUST NOT stall or
    keep retrying when the FigCraft MCP is unreachable.
  - Development Workflow & Quality Gates — three Fleet rules (issue #160):
    optional capabilities live behind a feature flag that never changes
    the API shape; a role or component depends on trait seams only and is
    testable alone; a change is verified by the jobs of the flags and
    crates it touches, with the full matrix on develop, master and release.
Templates requiring updates:
  - CLAUDE.md ✅ "Design first" section reworded to match
  - .specify/templates/plan-template.md ✅ no change needed (Constitution
    Check reads the gates from this file)
  - .specify/templates/spec-template.md ✅ no change needed
  - .specify/templates/tasks-template.md ✅ no change needed
  - CLAUDE.md ✅ flag names and per-flag test command
  - docs/src/configuration/build-flavours.md ✅ new page
Follow-up TODOs:
  - The Spec Kit `speckit.git.feature` hook (create-new-feature.sh) creates
    the branch in the workspace only; run `just checkout <branch>` after it
    to create the submodule branches. Not scripted yet.
(2.0.0, 2026-11-02: PostgreSQL and S3-compatible storage permitted as strictly
opt-in server backends under Principle III.)
(2026-11-03, on 2.1.0: the commit type list under Development Workflow was
corrected to the Conventional Commits v1.0.0 set - `doc` is not a type,
`docs:` is - and `[**breaking**]` is git-cliff rendering, not a type;
git-config.yml, CLAUDE.md and CONTRIBUTING.md follow the same list.)
-->

# Vizier Constitution

## Core Principles

### I. Lean by Default
Every addition — dependency, abstraction, config surface, or line of code —
MUST justify its own existence. Prefer the smallest change that solves the
actual, current requirement over one that anticipates future needs. Do not
introduce a trait, generic parameter, config flag, or crate for a single
call site or a hypothetical second implementation; add the abstraction when
the second real use case shows up, not before. New third-party dependencies
require a concrete reason a hand-rolled few lines cannot cheaply provide,
and must be checked against Principle III before being added.

**Rationale**: A single-binary agent framework accumulates complexity
quickly across providers, channels, storage backends, and tools. Unjustified
abstractions and dependencies compound into slow builds, a larger attack
surface, and code paths nobody can confidently delete.

### II. DRY via Trait-Based Extensibility (NON-NEGOTIABLE)
Behavior that varies by kind (storage backend, channel, provider, tool,
shell) MUST be expressed as one implementation behind a shared trait, never
as `match`/`if` branching over a type tag scattered through call sites.
Adding a new variant means implementing the trait and registering it in its
module's constructor — existing dispatch code MUST NOT change. Shared logic
used by two or more of these variants belongs in one place (a trait default
method, a shared helper, or a supertrait) — copy-pasted logic across
providers/backends/channels is a defect, not a style preference. When a
third near-identical code path appears, it MUST be collapsed into the
shared implementation before new work continues on top of it.

**Rationale**: This is how the codebase already scales its provider,
storage, and tool matrices (`VizierStorageProvider`, `VizierTool`,
`VizierChannel`). Duplication across these surfaces is the single biggest
threat to long-term leanness — every duplicated branch is a second place a
future bug fix or provider quirk must be remembered and applied.

### III. Self-Contained Default, Optional Managed Services
A built release binary MUST run without requiring the user to install,
configure, or connect to any external service — no external database,
message broker, cache, or reverse proxy. The default database and file
backends MUST remain bundled SQLite and the local workspace, and the WebUI's
static assets MUST remain embedded into the binary. Configuration MUST have
working built-in defaults ("config-less mode") so `vizier run` with zero
setup is always a valid starting point. Server operators MAY explicitly
select managed PostgreSQL and S3-compatible storage; those backends MUST be
strictly opt-in, independently selectable, and MUST NOT affect the default
path or the desktop app. Any other feature that inherently needs a network
resource at runtime (a model provider API, an optional embedding-model
download) MUST likewise be opt-in and clearly degrade.

**Rationale**: The project ships as `curl | sh` and `cargo install`
one-binary installs, while server operators also need durable managed
storage. Preserving embedded defaults protects the zero-operations promise;
making managed services explicit avoids hidden runtime dependencies.

### IV. Portability by Default
Code MUST NOT assume a specific OS, filesystem layout, or CPU
architecture without going through an existing abstraction (`dirs`, the
storage traits, the shell execution abstraction). New platform-specific
behavior must be justified and isolated behind a trait implementation
(consistent with Principle II), not `cfg`-scattered through business logic.
Cross-compilation targets (including static `musl` builds) MUST keep
building — a new dependency that breaks `cross build` for an existing
target in `Cross.toml` is a blocking regression, not a follow-up. Paths,
line endings, and process/shell invocation MUST go through existing
platform-neutral abstractions rather than raw OS calls.

**Rationale**: Vizier already ships prebuilt binaries across architectures
and both Docker and bare-metal installs. Portability is a distribution
requirement, not an aspiration — a regression here is a shipped-artifact
failure, not a code-quality nitpick.

### V. Unified Errors & Observability
All fallible internal code MUST return `crate::Result<T>` (`VizierError`),
converting external errors with `throw_vizier_error` rather than inventing
per-module error types or ad hoc `String`/`anyhow` leakage into library
code. `unwrap()`/`expect()` are reserved for tests and `main`'s bootstrap.
All logging MUST go through `tracing` (`info!`/`warn!`/`error!`/…) —
`println!`/`eprintln!` are not permitted outside of CLI-output paths that
are explicitly user-facing terminal output.

**Rationale**: One error type and one logging facade is itself an
application of DRY (Principle II) to cross-cutting concerns: it keeps error
handling and log filtering (per-crate directives in `main.rs`) predictable
across a codebase with dozens of providers, channels, and storage backends
instead of each module reinventing its own convention.

## Distribution & Technology Constraints

- **No required external services**: embedded SQLite (`rusqlite` with the
  `bundled` feature) and local workspace files are the default and MUST
  remain fully supported without system services. PostgreSQL with pgvector
  and S3-compatible object storage are supported only as explicit,
  additive server choices; neither may become the sole backend or a desktop
  dependency. The prior flat-file entity backend survives only as a
  migration source. Memory documents live in the database (either backend)
  and export as human-readable markdown; the shared `DocumentStore`/
  `BlobStore` abstraction holds uploads and artifacts, and old memory files
  are read only by the one-time migration.
- **Single-binary output**: `cargo build --release` (with the WebUI
  pre-built or `webui/node_modules` present) MUST produce one self-contained
  executable capable of serving the WebUI, running channels, and persisting
  state without further installation steps.
- **Dependency additions are reviewed for weight, not just correctness**:
  before adding a crate, check whether an existing dependency already
  covers the need (e.g., don't add a second HTTP client alongside
  `reqwest`, a second templating/markup crate, a second JSON path
  library). Prefer crates already in the dependency tree.
- **Optional network features must degrade gracefully**: features that
  fetch something at runtime (e.g., a `fastembed` model download for local
  embeddings) MUST be gated behind explicit user configuration and MUST NOT
  be on the default/minimal path a fresh `vizier onboard` produces.
- **Cross-compilation targets in `Cross.toml` are a compatibility
  contract**: changes that require new system libraries on those targets
  must update the corresponding `pre-build` steps in the same change, not
  as a follow-up.

## Development Workflow & Quality Gates

- **Extensibility by implementation, not branching**: reviewers MUST reject
  new tools/channels/storage backends/providers that are added by extending
  an existing `match` over a type enum instead of implementing the relevant
  trait and registering it in its module constructor (per Principle II).
- **Before adding code, check for an existing home for it**: new logic
  that duplicates behavior already present in another provider, channel,
  storage backend, or tool implementation MUST be refactored into a shared
  location instead of copied.
- **Lint hygiene**: `cargo clippy --all-targets` MUST report zero
  warnings, in every lint group including the advisory style, complexity
  and perf groups, for the root workspace (`--workspace`, built on Linux
  or WSL) and for the desktop app's own workspace (`app/`); `cargo test`
  MUST pass. A change MUST fix the warnings it introduces in the same
  change, and MUST NOT leave a warning for a follow-up. Silencing a lint is
  allowed only per item with `#[allow(clippy::<lint>)]` on the narrowest
  scope, for lints the codebase already accepts that way
  (`too_many_arguments`, `large_enum_variant`, `result_large_err`) or with a
  one-line reason beside it; crate-wide or module-wide allows are not.
  Formatting runs only on the lines a change writes, never on the whole
  workspace. WebUI and design changes MUST pass `just web-check` (the CI
  `web` job: typecheck, token lint and tests of `design/` and `webui/`), and
  new code MUST NOT add token-lint findings. *Rationale*: a warning list
  that is never empty stops being read; a clean baseline keeps every new
  warning visible and cheap to fix where it was made.
- **Comments carry the why**: a comment MUST explain intent, a constraint or
  a non-obvious consequence, briefly; it MUST NOT restate what the code
  plainly does, narrate history ("used to", "since spec 042"), or cite spec,
  research, review or task identifiers (`FR-012`, `research R4`, `T031`,
  `specs/NNN-*/…`) — the spec folder holds that trail. Issue numbers (`#82`)
  are allowed where they track work still open. Commented-out code MUST be
  deleted, not kept. Doc comments that become product text — `///` on tool
  `Input`/`Output` types (the schema the model reads), OpenAPI types and
  clap arguments — MUST stay accurate and are reviewed as user-facing copy.
  *Rationale*: agents working on this code read every comment into their
  context; a comment that does not change what the reader does next costs
  attention and tokens on every pass.
- **Conventional commits everywhere**: every commit message AND every pull
  request title MUST be in conventional-commit format — the types of
  Conventional Commits v1.0.0 (`feat:`, `fix:`, `build:`, `chore:`, `ci:`,
  `docs:`, `style:`, `refactor:`, `perf:`, `test:`), optionally with a
  `(scope)` and/or `!` before the colon, in the workspace and in every
  submodule (`landing`, `dummyplug`). `[**breaking**]` is not a commit type: it is how `git-cliff`
  renders a breaking commit in the changelog, and a breaking change is marked
  `type!:` in the subject or a `BREAKING CHANGE:` footer. The changelog is
  generated from history via `git-cliff`, and a squash-merged PR title becomes
  the commit. Tool-generated messages (Spec Kit auto-commits, bots) are held to
  the same rule; a `[Spec Kit] ...` style prefix is not allowed.
- **Matching submodule branches, driven by `just`**: every spec branch
  (`NNN-short-name`) MUST exist under the same name in the workspace and in
  every submodule (`landing`, `dummyplug`), so a feature that spans repos is
  one branch name everywhere and its PRs can be linked. `design/` and
  `webui/` are plain folders of this repository (they were submodules until
  2026-11-25), so a change to the engine, the WebUI and the design system is
  one branch and one pull request, and has no pin to bump.
  Cross-repo git interaction MUST go through the Justfile recipes, not
  hand-rolled per-submodule git: `just checkout <branch>` (create or switch
  everywhere), `just status`, `just pull`, `just commit "<message>"`,
  `just push` (submodules first, then the workspace, so pins never point at
  unpushed commits), `just branch-rm`, `just worktree`. If a needed
  interaction has no recipe, add one to the Justfile instead of repeating
  the raw commands. Within one change, a component is still built in
  `design/` (with a story) before `webui/` uses it.
- **Manual verification for runtime-affecting changes**: since the
  automated test suite is sparse, changes to process startup, storage
  migrations, or the build pipeline (`build.rs`, `Cross.toml`, `Dockerfile`)
  MUST be exercised by actually running the binary (`just run` / `cross
  build`), not assumed correct from a passing `cargo build`.

- **End-to-end verification through a `dummyplug` agent**: a change to
  agent-observable behavior — the agent loop, hooks, tools (built-in or
  MCP), sessions/history, memory/CORE, the scheduler or dream cycle,
  channels, or the HTTP/WebUI surface — MUST be exercised end to end
  against a running binary with an agent on the offline `dummyplug`
  provider before it is considered done. Dummyplug is the default e2e
  harness: no credentials, no network, and deterministic tool invocation
  (`tools` → tool name → JSON request → echoed result). Each feature's
  `quickstart.md` MUST script its checks as dummyplug steps: the message
  to send and the expected reply, stored state, or history entry. A live
  provider is used in addition only where behavior depends on real model
  output (prompting, provider-specific parsing, token accounting), and
  those steps MUST be marked as such. The dummyplug chat protocol
  (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`) is a
  test-harness contract: changing it MUST keep existing quickstart scripts
  working or update them in the same change. *Rationale*: the unit suite
  is sparse and live models are nondeterministic, paid, and need keys;
  dummyplug makes the real pipeline reproducible offline (Principle III).

- **Design before UI code, in whatever medium is available**: a new screen,
  layout or composition change, component, or visual variant MUST be shown as
  a mockup and reviewed before any UI code is written. The medium is not
  prescribed: a design tool, a dummy `.html` file, an ASCII mockup or a
  sketch all satisfy this rule; skipping the mockup does not. When a design
  tool is unavailable, an agent MUST NOT block on it or retry it, and MUST
  use another medium at once. Project files MUST NOT name a contributor's
  local design files or tools; those belong in personal, untracked
  configuration. Pure copy edits, backend work, and
  a bug fix restoring an already-designed look need no mockup (say so in the
  summary). *Rationale*: the point is a reviewed visual decision before code,
  not a particular tool; an unreachable tool must not stop the work.

- **Optional capabilities live behind a feature flag**: an optional channel,
  addon, provider or gateway MUST sit behind a Cargo feature named
  `channel-*`, `addon-*`, `provider-*`, `gateway-*`, `bus-*` or `role-*`
  (the runtime namespace writes the first `-` as `/`, e.g. `addon/docker`).
  A flag MUST NOT change the shape of the API: it adds or removes a
  capability, never a field or a signature. The default build turns the
  shipped set on; `default = []` for the engine crate.
- **An API change carries its proto**: a change that adds, changes or removes
  a REST operation, or a type it sends or receives, MUST regenerate the
  `vizier.v1` proto in the same change with
  `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync`,
  and commit the `.proto` files together with `field-numbers.lock`. A new
  operation MUST also get its gRPC handler, calling the same
  `vizier_core::service` function as the REST one. The generated files MUST
  NOT be edited by hand, and a field number MUST NOT be changed or reused.
  The `vizier-grpc` tests `proto_in_sync` and `every_operation_served` MUST
  pass. *Rationale*: the proto is generated from the OpenAPI document; left
  for a follow-up, gRPC clients get an API that differs from the REST one.
- **Roles and components stay independent**: a role or component MUST depend
  on trait seams only, never on another role's concrete type, and MUST be
  testable alone (build and run its tests with only its own flag).
- **Verify what a change touches**: CI runs the jobs of the flags and crates
  a change touches, plus the single `gate` status; a change to `Cargo.toml`,
  `Cargo.lock` or a shared crate runs everything. Every flag alone, the
  default build and `--no-default-features` run on `develop`, `master` and
  release. A PR MUST NOT depend on a job that path filters skipped.

## Governance

This constitution supersedes ad hoc practice and prior informal convention
for anything it explicitly addresses. `CLAUDE.md` and the notes it points to
in `docs/architecture/` remain the authoritative day-to-day guidance for
architecture and conventions; where they conflict with this constitution,
its Core Principles take precedence and those files MUST be updated to match
rather than silently diverge.

**Amendments**: proposed via a pull request that edits this file directly,
describing the principle(s) touched and the reasoning. Amendments MUST
update the Sync Impact Report comment at the top of this file and bump the
version per the policy below.

**Versioning policy** (semantic versioning applied to governance):
- **MAJOR**: a principle is removed or redefined in a way that is backward
  incompatible with prior guidance (e.g., relaxing the zero-external-service
  storage constraint).
- **MINOR**: a new principle or a materially expanded constraint/section is
  added.
- **PATCH**: wording clarifications, typo fixes, or non-semantic
  refinements that don't change what is required or forbidden.

**Compliance review**: every PR/code review pass MUST check the diff
against these principles, in particular Principle II (no new type-branching
where a trait impl belongs) and Principle III (no new required external
service or non-embedded runtime dependency). Deviations MUST be justified
in the PR description (equivalent to the plan template's Complexity
Tracking table) or the change MUST be revised before merge.

**Version**: 2.7.0 | **Ratified**: 2026-08-13 | **Last Amended**: 2026-12-25
