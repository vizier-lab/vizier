# Tasks: Project Mode

**Input**: Design documents from `/specs/105-project-mode/`
**Prerequisites**: `plan.md`, `spec.md`, `research.md`, `data-model.md`, `contracts/`, `mockup.html`

**Architecture**: Client-side, desktop-app-only (`app/src-tauri/src/projects/`), exposed to agents via `project_*` client tools marked `device: { label, remote: true }` for Remote Mode compatibility (same pattern as `app/src-tauri/src/apps/`). Zero changes to `vizier-core`, `vizier-http`, `vizier-grpc`, or `vizier-fleet`.

**Format**: `- [ ] [TaskID] [P?] [Story?] Description with file path`

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Crate dependency and module skeleton in `app/src-tauri/` and `webui/`

- [ ] T001 Add `ignore` crate dependency to `app/src-tauri/Cargo.toml`
- [ ] T002 Create `app/src-tauri/src/projects/mod.rs` module tree (`store`, `routes`, `path`, `git`, `policy`, `specs`, `tools`, `runs`, `changes`, `skills`, `instructions`, `mentions`, `suggest`, `ledger`) and register `pub mod projects;` in `app/src-tauri/src/lib.rs`
- [ ] T003 [P] Create WebUI project route entry `webui/app/routes/project.tsx` and register it in `webui/app/routes.ts`

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Local SQLite store, path confinement, local IPC routing, and client-tool registration seam

**⚠️ CRITICAL**: No user story work can begin until this phase is complete

- [ ] T004 Implement local SQLite store (`project`, `project_worktree`, `project_trust`, `project_approval`, `project_run`, `project_evidence`) in `app/src-tauri/src/projects/store.rs` under `{data dir}/projects/{account key}/projects.sqlite`
- [ ] T005 [P] Implement canonical path confinement (rejecting `..`, symlink escapes, and secret/settings paths) in `app/src-tauri/src/projects/path.rs`
- [ ] T006 [P] Implement in-memory SHA-256 read ledger (`stale_read` guard) in `app/src-tauri/src/projects/ledger.rs`
- [ ] T007 [P] Implement git CLI runner (fixed argv, `GIT_TERMINAL_PROMPT=0`, 15 s timeout, graceful non-git fallback) in `app/src-tauri/src/projects/git/mod.rs` and porcelain/numstat parsers in `app/src-tauri/src/projects/git/status.rs`
- [ ] T008 Wire local `/projects/*` IPC route dispatch (mirroring `/apps/*`) and desktop folder picker command in `app/src-tauri/src/shell.rs` and `app/src-tauri/src/projects/routes.rs`
- [ ] T009 [P] Create WebUI project API client and Zustand store in `webui/app/stores/projects.ts` and `webui/app/lib/projects.ts`
- [ ] T010 Register `project_*` client tools with `device: { label, remote: true }` (Remote Mode compatible) and `client_context` injection in `webui/app/lib/clientTools/project.ts`

**Checkpoint**: Foundation ready — local project store, path safety, IPC routing, and Remote Mode client-tool seam are in place

---

## Phase 3: User Story 8 - File-Defined Permission Presets (Priority: P2, Security Gate — Built Before Write/Shell Tools)

**Goal**: Deterministic policy engine enforcing `.vizier/settings.json` (+ gitignored `settings.local.json`), fail-closed defaults, trust-by-SHA-256, and approval cards before any mutating or shell tool can execute

**Independent Test**: Edit `.vizier/settings.json` to select a custom preset, verify reads/edits/shell/commits are decided deterministically, break JSON to verify `cautious` fallback + warning, and verify widening edits wait for explicit user acceptance

- [ ] T011 [P] [US8] Implement `.vizier/settings.json` and `.vizier/settings.local.json` parser, preset `extends` resolution, and fail-closed `cautious` fallback in `app/src-tauri/src/projects/policy/settings.rs`
- [ ] T012 [P] [US8] Implement deterministic POSIX shell command splitter (`&&`, `||`, `;`, `|`, redirects, `unclear` detection, safe read-only allowlist) in `app/src-tauri/src/projects/policy/command.rs`
- [ ] T013 [US8] Implement action classification (`read`, `edit`, `test`, `shell`, `commit`, `external`, `destructive`, `outside`, `secret`, `settings`) and pure decision table in `app/src-tauri/src/projects/policy/action.rs` and `app/src-tauri/src/projects/policy/decide.rs`
- [ ] T014 [US8] Implement trust-by-SHA-256 clamping, approval persistence, and `"Always allow"` writer to `.vizier/settings.local.json` in `app/src-tauri/src/projects/policy/approvals.rs`
- [ ] T015 [P] [US8] Build `ApprovalCard` and `TrustBanner` components with Storybook stories in `design/src/components/ApprovalCard/` and `design/src/components/TrustBanner/`
- [ ] T016 [US8] Wire `ApprovalCard` in chat and `TrustBanner` (with `Review file` and `Accept`) in `webui/app/screens/projects/ProjectWorkspace.tsx`

**Checkpoint**: Deterministic policy engine is tested and enforcing before any write/command tool is exposed

---

## Phase 4: User Story 1 - Chat-First Project Workspace with Persistent Composer (Priority: P1) 🎯 MVP

**Goal**: Open a local project folder, switch between `Chat | Review | Browser`, keep the composer anchored across all tabs, and preserve tab/scroll position with `Chat · N` unread badges when sending from `Review` or `Browser`

**Independent Test**: Open a project, send a message in `Chat`, switch to `Review`, send a second message from the persistent composer, and verify the user stays on `Review` while `Chat` increments its unread badge

- [ ] T017 [P] [US1] Implement `project_read_file`, `project_list_files`, `project_glob`, `project_grep`, `project_write_file`, `project_edit_file`, `project_git_status`, `project_git_diff`, `project_git_log`, and `project_run_command` behind the policy engine in `app/src-tauri/src/projects/tools/`
- [ ] T018 [P] [US1] Implement recorded command runs (64 KB capped streams, secret redaction, `project_run` events) in `app/src-tauri/src/projects/runs.rs`
- [ ] T019 [P] [US1] Build `OpenProjectDialog` in `webui/app/screens/projects/OpenProjectDialog.tsx` using design's `Dialog` (visible `×`, Escape, backdrop dismiss)
- [ ] T020 [US1] Build `ProjectWorkspace` shell with `Chat | Review | Browser` main tabs, persistent `Composer`, and `Chat · N` unread counter in `webui/app/screens/projects/ProjectWorkspace.tsx`

**Checkpoint**: MVP chat-first project workspace with persistent composer and policy-gated file/command tools works end to end

---

## Phase 5: User Story 2 - Multi-Tab Review Surface with Mode Toggles & Unified Side Panel (Priority: P1)

**Goal**: Full-bleed multi-tab `Review` surface with closeable tabs, `File | Diff` toggle (defaulting to `File` with git gutter bars), `Structured | Markdown` toggle for specs, and right-hand side panel (`Spec | Files | Terminal`)

**Independent Test**: Open a changed file from `Files` in `File` mode with gutter bars, toggle to `Diff`, open `spec.md` in `Structured` and `Markdown` modes, and close an individual review tab

- [ ] T021 [P] [US2] Implement `/projects/{id}/tree`, `/file` (with changed-line gutter metadata and `expected_sha256` save), and `/diff` IPC handlers in `app/src-tauri/src/projects/routes.rs`
- [ ] T022 [P] [US2] Build `ReviewTabs` and `SourceView` (full-bleed code viewer with git gutter bars) with Storybook stories in `design/src/components/ReviewTabs/` and `design/src/components/SourceView/`
- [ ] T023 [US2] Build `ReviewSurface` supporting multiple closeable tabs, `File | Diff` toggle, `Structured | Markdown` toggle, and empty-state prompt in `webui/app/screens/projects/review/ReviewSurface.tsx`
- [ ] T024 [US2] Build right-hand `ProjectSidePanel` with `Spec | Files | Terminal` tabs (reusing `FileTree`, `DiffView`, and `SidePanel`) in `webui/app/screens/projects/ProjectSidePanel.tsx`

**Checkpoint**: Full multi-tab Review + unified side panel works alongside Chat

---

## Phase 6: User Story 4 - Non-Disruptive Live Activity Strip (Priority: P2)

**Goal**: Single-line live activity strip directly above the persistent composer on `Review` and `Browser` with live agent step updates, **Dismiss**, and **`View in Chat →`**

**Independent Test**: Send a message while on `Review`, observe the activity strip update through live steps, click `Dismiss` to hide it until the next step, and click `View in Chat →` to jump to `Chat`

- [ ] T025 [P] [US4] Build `ActivityStrip` component (status dot, mono step text, `Dismiss` button, `View in Chat →` button) with Storybook story in `design/src/components/ActivityStrip/`
- [ ] T026 [US4] Derive live activity state from session frames (hidden on `Chat`, reset dismissal on next step or waiting state) in `webui/app/lib/projects.ts` and mount `ActivityStrip` in `webui/app/screens/projects/ProjectWorkspace.tsx`

---

## Phase 7: User Story 3 - Quote-Reply Feedback Directly into Chat (Priority: P2)

**Goal**: Highlighting text in `Review` or `Browser` reveals a floating `Quote` button that attaches a removable quote chip above the composer and posts a clickable `↳ file: "…"` reference into `Chat`

**Independent Test**: Select text in `Review`, click `Quote`, send a message, switch to `Chat`, and click the reference line to jump back to the quoted artifact

- [ ] T027 [P] [US3] Extend the existing `Reference` / `replying_to` types in `webui/app/lib/references.ts` with artifact variants (`{path, lines?, quote}` and `{page, quote}`), reusing the existing quote chips and draft store in `webui/app/stores/chatDrafts.ts` — do not build a new quote system
- [ ] T028 [US3] Reuse the existing `QuoteSelection` component (`webui/app/screens/chat/QuoteSelection.tsx`) inside `ReviewSurface` and `ProjectBrowserTab` so selections in artifacts produce artifact references, and wire `SentReferences` clicks to open the correct artifact tab at the quoted lines in `webui/app/screens/projects/review/ReviewSurface.tsx`

---

## Phase 8: User Story 5 - Optional, Progressive SDD with Transparent Provenance (Priority: P2)

**Goal**: Optional specs with at-most-once agent proposal (`project_propose_spec`), `Structured` requirement view displaying *How we will know* and evidence-backed *Why Proven / Why Needs you* (invalidated automatically when tracked files change)

**Independent Test**: Run a small edit without a spec; then open a spec in `Structured` mode, attach a passing `run_id` via `project_attach_evidence`, verify `Proven` provenance, edit a linked file, and verify it transitions to `Not true now`

- [ ] T029 [P] [US5] Implement markdown spec/task parser (`R<n>` / `FR-<n>`, `Check:`, `Files:`) in `app/src-tauri/src/projects/specs/parse.rs`
- [ ] T030 [US5] Implement evidence validation, SHA-256 freshness checking, and user confirmation (`/spec/confirm`) in `app/src-tauri/src/projects/specs/evidence.rs`
- [ ] T031 [US5] Implement `project_attach_evidence`, `project_raise_question`, and once-per-session `project_propose_spec` client tools in `app/src-tauri/src/projects/tools/specs.rs`
- [ ] T032 [P] [US5] Build `RequirementRow` component (status dot, *How we will know*, *Why Proven / Why Needs you*, linked files) with Storybook story in `design/src/components/RequirementRow/`
- [ ] T033 [US5] Build `StructuredSpecView` and `SpecSideTab` (`spec.md`, `plan.md`, requirement-linked tasks, empty state) in `webui/app/screens/projects/review/StructuredSpecView.tsx` and `webui/app/screens/projects/SpecSideTab.tsx`

---

## Phase 9: User Story 7 - Project Skills & Instructions Discovery (Priority: P2)

**Goal**: Auto-discover project skills (`.agents/skills`, `.claude/skills`) and instruction files (`AGENTS.md`, `CLAUDE.md`), expose built-in SDD shortcuts (`/specify`, `/plan`, `/tasks`) and source-labelled skills in the composer `/` menu

**Independent Test**: Add a project skill and `AGENTS.md`, type `/` in the composer to see `/specify`, `/plan`, `/tasks` (`sdd`) alongside project (`project`) and global (`global`) skills, and verify active `AGENTS.md` is shown in the sidebar

- [ ] T034 [P] [US7] Implement project skill discovery (`.agents/skills` → `.claude/skills`, source tagging) and `AGENTS.md`/`CLAUDE.md` loader in `app/src-tauri/src/projects/skills.rs` and `app/src-tauri/src/projects/instructions.rs`
- [ ] T035 [US7] Wire built-in `/specify`, `/plan`, `/tasks` shortcuts and source-labelled project skills into the composer `/` menu in `webui/app/screens/chat/Composer.tsx` and active `AGENTS.md` / preset pills under the project row in `webui/app/screens/projects/ProjectSidebar.tsx`

---

## Phase 10: User Story 10 - `@` Mentions in the Composer (Priority: P2)

**Goal**: Typing `@` in the composer searches project files, folders, and recent terminal runs and attaches clickable reference chips

**Independent Test**: Type `@` in the composer, attach a file and a recent terminal run, send the message, and click both references in `Chat`

- [ ] T036 [P] [US10] Implement `ignore`-backed file/folder suggestion scorer (10 s cache) and terminal run mentions in `app/src-tauri/src/projects/suggest.rs` and `app/src-tauri/src/projects/mentions.rs`
- [ ] T037 [US10] Wire `@` mention picker (files, folders, recent runs) and removable mention chips in `webui/app/screens/chat/Composer.tsx`

---

## Phase 11: User Story 9 & User Story 11 - Branch/Worktree Awareness & Multiple Sessions per Project (Priority: P2)

**Goal**: Show active git branch in header, create branches or isolated worktrees from the workspace, and support multiple conversations per checkout grouped cleanly under collapsible projects in the sidebar

**Independent Test**: Create two conversations on `master` and one isolated worktree, verify histories and unread counts stay separate, and verify collapsible projects keep the sidebar compact alongside `Sessions`

- [ ] T038 [P] [US9] Implement git branch list/switch/create and `.vizier/worktrees/<name>` creation/removal (with `info/exclude` update and active-turn guard) in `app/src-tauri/src/projects/git/worktree.rs`
- [ ] T039 [P] [US9] Build `NewBranchDialog` (isolated worktree vs switch branch here) in `webui/app/screens/projects/NewBranchDialog.tsx`
- [ ] T040 [US11] Build collapsible `ProjectSidebar` grouping conversations by checkout/branch with per-branch `+` new-conversation button above regular `Sessions` in `webui/app/screens/projects/ProjectSidebar.tsx`

---

## Phase 12: User Story 12 - External Edit Synchronization (Priority: P2)

**Goal**: Automatically reflect external IDE edits and external git branch/status changes in `Files`, open `Review` tabs/diffs, and the branch header within 3 seconds without losing scroll position

**Independent Test**: Edit an open file and switch git branch in an external terminal; verify `Files`, `Review`, and the header branch badge refresh automatically within 3 seconds

- [ ] T041 [US12] Implement active-watch poller (2 s interval while watched, checking `git status` and open file mtime/size, emitting `project_changed` events) in `app/src-tauri/src/projects/changes.rs`
- [ ] T042 [US12] Subscribe to `project_changed` events in `webui/app/stores/projects.ts` to refresh `Files`, branch header, and open `Review` tabs while preserving scroll position and flagging unsaved edit conflicts

---

## Phase 13: User Story 6 - Embedded Browser Preview & Terminal Tab (Priority: P3)

**Goal**: Render the desktop app's agent browser full-bleed inside the `Browser` tab with selection quoting, and provide the recorded command log + runner in the `Terminal` side-panel tab

**Independent Test**: Open a local URL in `Browser`, quote text from the page into the composer, and run a command from the `Terminal` side-panel tab

- [ ] T043 [P] [US6] Build `ProjectBrowserTab` reusing `app/src-tauri/src/browser/` screencast, input replay, and DevTools selection quoting (with empty/retry state) in `webui/app/screens/projects/ProjectBrowserTab.tsx`
- [ ] T044 [P] [US6] Build `TerminalSideTab` displaying live recorded `project_run` entries with an input line to run user commands in `webui/app/screens/projects/TerminalSideTab.tsx`

---

## Phase 14: Polish & Cross-Cutting Concerns

**Purpose**: Documentation, lint hygiene, and end-to-end `dummyplug` verification

- [ ] T045 [P] Document Project Mode architecture in `docs/architecture/projects.md`, user guide in `docs/src/configuration/projects.md`, and update `docs/feature-map.md`
- [ ] T046 Write automated `dummyplug` e2e test suite (covering local project tools, policy enforcement, trust clamping, evidence provenance, and Remote Mode lending) in `app/src-tauri/tests/projects.rs`
- [ ] T047 Run `just app-test`, `cargo clippy --all-targets` in `app/`, and `just web-check` (zero warnings, zero new token-lint findings, no spec/task ids in code comments)
- [ ] T048 Walk `specs/105-project-mode/quickstart.md` end to end against a running desktop app with a `dummyplug` agent

---

## Dependencies & Execution Order

- **Phase 1 (Setup)** → **Phase 2 (Foundational)** → **Phase 3 (US8 Policy Engine)** — must complete in order so no write/shell tool exists without policy enforcement.
- **Phase 4 (US1 MVP)** + **Phase 5 (US2 Review & Side Panel)** — first usable release; worth dogfooding on Vizier itself before later phases.
- **Phases 6–13 (US3–US7, US9–US12)** — largely independent after Phase 5; can be implemented in any order or in parallel across Rust (`app/src-tauri/src/projects/`) and UI (`design/`, `webui/`).
- **Phase 14 (Polish)** — runs after all desired stories are complete.

## Suggested MVP Scope

**Phases 1–5 (T001–T024)**: Local project store + deterministic `.vizier/settings.json` policy engine + `Chat | Review | Browser` workspace with persistent composer + multi-tab `Review` (`File | Diff`) + `Files` side panel + Remote Mode–compatible client tools.
