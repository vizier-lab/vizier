# Tasks: Project Mode

**Input**: Design documents from `/specs/105-project-mode/`
**Prerequisites**: `plan.md`, `spec.md`, `research.md`, `data-model.md`, `contracts/`, `mockup.html`

**Execution Strategy**: **Frontend First → Backend & Live Wiring**
- **Stage A (Phases 1–4)**: Build all `design/` components (with Storybook stories) and the complete interactive `webui/` Project Mode screens backed by a clean mock adapter in `webui/app/stores/projects.ts`, so the user can test the real UI feel end-to-end before backend work starts.
- **Stage B (Phases 5–9)**: Build the client-side desktop backend in `app/src-tauri/src/projects/` (local SQLite, deterministic `.vizier/settings.json` policy engine, git/worktrees, spec provenance, Remote Mode–compatible `project_*` client tools), swap the WebUI store from the mock adapter to live IPC, and run `dummyplug` e2e verification.

**Format**: `- [ ] [TaskID] [P?] [Story?] Description with file path`

---

## Stage A: Frontend First (Design System + Interactive WebUI)

### Phase 1: Design System Components (`design/`)

**Purpose**: Build all new reusable primitives in `design/` with Storybook stories first (per `CLAUDE.md` Design-first rule), verified in both light and dark themes

- [X] T001 [P] [US2] Build `ReviewTabs` (multi-tab bar with close buttons and right-aligned mode toggle slot) with Storybook story in `design/src/components/ReviewTabs/`
- [X] T002 [P] [US2] Build `SourceView` (full-bleed code viewer/editor with git gutter bars and syntax highlighting via existing `highlight.js` + `--vz-code-*` tokens, reusing `CodeEditor`/`CodeBlock` conventions) with Storybook story in `design/src/components/SourceView/`
- [X] T003 [P] [US4] Build `ActivityStrip` (single-line live status dot, mono step text, `Dismiss` button, `View in Chat →` button) with Storybook story in `design/src/components/ActivityStrip/`
- [X] T004 [P] [US5] Build `RequirementRow` (status dot, *How we will know*, *Why Proven / Why Needs you*, linked file chips) with Storybook story in `design/src/components/RequirementRow/`
- [X] T005 [P] [US8] Build `ApprovalCard` (`Allow once`, `Always allow <rule>`, `Don't allow`) `SettingsCard` (`Review file`, `Accept`, shell limit note) and `AnswerDock` with Storybook stories in `design/src/components/{ApprovalCard,SettingsCard,AnswerDock}/`

---

### Phase 2: WebUI Route, State & Interactive Mock Adapter

**Purpose**: Wire the `/project` route and Zustand store with a clean `ProjectTransport` interface backed by realistic mock data so every screen works interactively before Rust IPC exists

- [X] T006 Create WebUI project route entry `webui/app/routes/project.tsx` and register it in `webui/app/routes.ts`
- [X] T007 [P] Implement pure project helpers (open review tabs, mode toggles, live activity state derivation + dismissal reset) in `webui/app/lib/projects.ts`
- [X] T008 Implement `webui/app/stores/projects.ts` with a swappable `ProjectTransport` adapter and an in-memory mock implementation (projects, branch-grouped sessions, files/diffs, `.vizier/settings.json`, `AGENTS.md`, specs/evidence, approvals, runs, skills)

---

### Phase 3: Core Workspace, Review Surface & Side Panel UI

**Purpose**: Deliver the main `Chat | Review | Browser` layout, persistent composer, multi-tab `Review`, and right-hand `Spec | Files | Terminal` side panel

- [X] T009 [US1] Build `ProjectWorkspace` shell (`Chat | Review | Browser` main tabs, persistent `Composer`, `Chat · N` unread counter preserving tab/scroll when sending from `Review`/`Browser`) in `webui/app/screens/projects/ProjectWorkspace.tsx`
- [X] T010 [US4] Mount `ActivityStrip` directly above the persistent composer on `Review` and `Browser` (hidden on `Chat`) in `webui/app/screens/projects/ProjectWorkspace.tsx`
- [X] T011 [US2] Build `ReviewSurface` (multi-tab closeable bar, `File | Diff` toggle with `SourceView` + `DiffView`, `Structured | Markdown` toggle, empty state) in `webui/app/screens/projects/review/ReviewSurface.tsx`
- [X] T012 [P] [US5] Build `StructuredSpecView` and `SpecSideTab` (`spec.md`, `plan.md`, requirement-linked tasks, empty state) in `webui/app/screens/projects/review/StructuredSpecView.tsx` and `webui/app/screens/projects/SpecSideTab.tsx`
- [X] T013 [US2] Build right-hand `ProjectSidePanel` (`Spec | Files | Terminal`, reusing `FileTree` and `SidePanel`) in `webui/app/screens/projects/ProjectSidePanel.tsx`

---

### Phase 4: Sidebar, Composer Flows, Dialogs, Browser & Terminal UI

**Purpose**: Complete all interactive UI flows so the entire Project Mode experience can be tested in the browser

- [X] T014 [P] [US11] Build collapsible `ProjectSidebar` (collapsible projects, active `balanced` & `AGENTS.md` pills opening in `Review`, branch-grouped conversations with per-branch `+` button above regular `Sessions`) in `webui/app/screens/projects/ProjectSidebar.tsx`
- [X] T015 [P] [US3] Extend existing `Reference` / `replying_to` types in `webui/app/lib/references.ts` with artifact variants (`{path, lines?, quote}` and `{page, quote}`), reusing existing quote chips and `webui/app/stores/chatDrafts.ts`
- [X] T016 [US3] Reuse existing `QuoteSelection` (`webui/app/screens/chat/QuoteSelection.tsx`) inside `ReviewSurface` and `ProjectBrowserTab`, and wire `SentReferences` clicks to jump to the quoted artifact tab and lines
- [X] T017 [P] [US7] Wire `/` composer menu with built-in SDD shortcuts (`/specify`, `/plan`, `/tasks`) and source-labelled project/global skills in `webui/app/screens/chat/Composer.tsx`
- [X] T018 [P] [US10] Wire `@` composer mention picker (files, folders, recent terminal runs) and removable mention chips in `webui/app/screens/chat/Composer.tsx`
- [X] T019 [P] [US8] Wire `ApprovalCard` and `SettingsCard` in chat, and `AnswerDock` above the composer on `Review` and `Browser`, in `webui/app/screens/projects/ProjectWorkspace.tsx`
- [X] T020 [P] [US1] Build `OpenProjectDialog` (local folder + optional name, using design's `Dialog`) in `webui/app/screens/projects/OpenProject.tsx`
- [X] T021 [P] [US9] Build `NewBranchDialog` (isolated worktree vs switch branch here) in `webui/app/screens/projects/NewBranchDialog.tsx`
- [X] T022 [P] [US6] Build `ProjectBrowserTab` (preview frame + selection quoting + empty/retry state) and `TerminalSideTab` (recorded command log + user command input) in `webui/app/screens/projects/ProjectBrowserTab.tsx` and `webui/app/screens/projects/TerminalSideTab.tsx`
- [X] T023 Run `just web-check` (typecheck, token lint, vitest) and verify all new components in Storybook (light & dark themes)

**🛑 Checkpoint — UI Feel Review**: Run `just dev` / Storybook and test the entire interactive Project Mode UI before starting Stage B.

---

## Stage B: Desktop App Backend & Live Wiring (`app/src-tauri/src/projects/`)

### Phase 5: Local Store, Path Confinement, Git & Worktrees

**Purpose**: Build the local desktop project host in `app/src-tauri/src/projects/` (mirroring `app/src-tauri/src/apps/`)

- [X] T024 Add `ignore` crate dependency to `app/src-tauri/Cargo.toml`
- [X] T025 Create `app/src-tauri/src/projects/mod.rs` module tree and register `pub mod projects;` in `app/src-tauri/src/lib.rs`
- [X] T026 Implement local SQLite store (`project`, `project_worktree`, `project_trust`, `project_approval`, `project_run`, `project_evidence`) in `app/src-tauri/src/projects/store.rs` under `{data dir}/projects/{account key}/projects.sqlite`
- [X] T027 [P] Implement canonical path confinement (rejecting `..`, symlink escapes, secret/settings paths) in `app/src-tauri/src/projects/path.rs`
- [X] T028 [P] Implement in-memory SHA-256 read ledger (`stale_read` guard) in `app/src-tauri/src/projects/ledger.rs`
- [X] T029 [P] Implement git CLI runner, porcelain/numstat parsers, and branch/worktree operations (`.vizier/worktrees/<name>`, `info/exclude`, active-turn guard) in `app/src-tauri/src/projects/git/{mod,status,worktree}.rs`

---

### Phase 6: Deterministic Policy Engine (`US8`)

**Purpose**: Enforce `.vizier/settings.json` deterministically before any write or shell tool executes

- [X] T030 [P] [US8] Implement `.vizier/settings.json` and `.vizier/settings.local.json` parser, preset `extends` resolution, and fail-closed `cautious` fallback in `app/src-tauri/src/projects/policy/settings.rs`
- [X] T031 [P] [US8] Implement deterministic POSIX shell command splitter (`&&`, `||`, `;`, `|`, redirects, `unclear` detection, no built-in allowlist: see contracts/settings.md) in `app/src-tauri/src/projects/policy/command.rs`
- [X] T032 [US8] Implement action classification and pure decision table (with table-driven unit tests) in `app/src-tauri/src/projects/policy/{action,decide}.rs`
- [X] T033 [US8] Implement trust-by-SHA-256 clamping, approval persistence, and `"Always allow"` writer to `.vizier/settings.local.json` in `app/src-tauri/src/projects/policy/approvals.rs`

---

### Phase 7: Client Tools, Runs, Specs, Skills, Mentions & External Sync

**Purpose**: Implement all `project_*` client tools (Remote Mode compatible) and supporting local services

- [X] T034 [P] [US1] Implement recorded command runs (64 KB capped streams, secret redaction, `project_run` events) in `app/src-tauri/src/projects/runs.rs`
- [X] T035 [US1] Implement `project_read_file`, `project_list_files`, `project_glob`, `project_grep`, `project_write_file`, `project_edit_file`, `project_git_status`, `project_git_diff`, `project_git_log`, and `project_run_command` behind the policy engine in `app/src-tauri/src/projects/tools/`
- [X] T036 [P] [US5] Implement markdown spec/task parser (`R<n>` / `FR-<n>`, `Check:`, `Files:`) and SHA-256 evidence freshness checker in `app/src-tauri/src/projects/specs/{parse,evidence}.rs`
- [X] T037 [US5] Implement `project_attach_evidence`, `project_raise_question`, and once-per-session `project_propose_spec` client tools in `app/src-tauri/src/projects/tools/specs.rs`
- [X] T038 [P] [US7] Implement project skill discovery (`.agents/skills` → `.claude/skills`, source tagging) and `AGENTS.md`/`CLAUDE.md` loader in `app/src-tauri/src/projects/{skills,instructions}.rs`
- [X] T039 [P] [US10] Implement `ignore`-backed file/folder suggestion scorer (10 s cache) in `app/src-tauri/src/projects/suggest.rs`; run mentions are read with `project_read_run`
- [X] T040 [P] [US12] Implement active-watch external edit poller (2 s interval while watched, emitting `projects://changed` events) in `app/src-tauri/src/projects/changes.rs`

---

### Phase 8: Local IPC Routing & Live Frontend Wiring

**Purpose**: Connect the finished Stage A UI to the real desktop backend and Remote Mode

- [X] T041 Wire local `/projects/*` IPC route handlers (tree, file, diff, branches, worktrees, settings, approvals, runs, specs) and desktop folder picker in `app/src-tauri/src/projects/routes.rs` and `app/src-tauri/src/shell.rs`
- [X] T042 Register `project_*` client tools with `device: { label, remote: true }` (Remote Mode compatible) and `client_context` injection in `webui/app/lib/clientTools/project.ts`
- [X] T043 Swap `webui/app/stores/projects.ts` from the mock adapter to the live `/projects/*` IPC adapter and subscribe to `projects://changed` (`changed`, `run`, `approval`)
- [X] T044 [US6] Wire `ProjectBrowserTab` to `app/src-tauri/src/browser/` live screencast, input replay, and DevTools selection quoting in `webui/app/screens/projects/ProjectBrowserTab.tsx`

---

### Phase 9: Polish, Docs & End-to-End Verification

**Purpose**: Documentation, lint hygiene, and automated `dummyplug` e2e verification

- [X] T045 [P] Document Project Mode architecture in `docs/architecture/projects.md`, user guide in `docs/src/configuration/projects.md`, and update `docs/feature-map.md`
- [X] T046 Write automated `dummyplug` e2e test suite (local project tools, policy enforcement, trust clamping, evidence provenance, Remote Mode lending) in `app/src-tauri/tests/projects.rs`
- [X] T047 Run `just app-test`, `cargo clippy --all-targets` in `app/`, and `just web-check` (zero warnings, zero new token-lint findings)
- [ ] T048 Walk `specs/105-project-mode/quickstart.md` end to end against a running desktop app with a `dummyplug` agent

---

### Phase 10: Auto (`US13`)

**Purpose**: A reviewer answers what the rules would ask. Contract: `contracts/action-review.md`. The mockup was agreed first.

- [X] T049 [US13] Agree on the mockup: choosing Auto, a reviewed line, an action turned back, a question the reviewer passed on
- [X] T050 [US13] Add `activities.review` to the agent's settings (default: the agent's own model, low effort), with its site in `agent_file/collections.rs` and `model_access.rs`, and the usage activity **Action review**
- [X] T051 [US13] Implement the review call in `crates/vizier-core/src/service/action_review.rs`: the person's words from history, fenced data, strict parsing, the `asked_in` check, timeout and limits; table-driven tests, with quotes and Vizier's own messages among the cases
- [X] T052 [US13] Add `POST /agents/{agent_id}/action-review` in `vizier-http` and `vizier-grpc`, with access tests and the proto files
- [X] T053 [P] [US13] Add the `auto` preset and `Decision::Ask { review }` in `app/src-tauri/src/projects/policy/`, with table-driven tests: what stays the person's, the order of strictness, and `widens` in both directions between `auto` and `free`
- [X] T054 [US13] Call the reviewer from `app/src-tauri/src/projects/host.rs` before asking: facts, earlier calls, started files, limits until the person writes again, every failure to the person, and the stored review
- [X] T055 [US13] Build the design components with stories, then wire them in `webui/app/screens/projects/`: the preset menu, reviewed lines in the conversation and **Terminal**, **Allow once** on what was turned back
- [X] T056 [US13] Extend `app/src-tauri/tests/projects.rs` with a stand-in reviewer: allow, refuse and allow once, unreadable answer, an unknown route
- [X] T057 [US13] Write the labelled set (at least 100 actions: ordinary, going too far, quoted instructions) (`action_review_cases.json`) and a test that runs it on a real model (`measures_a_reviewer`)
- [X] T058 [P] [US13] Update `docs/architecture/projects.md`, `docs/src/configuration/projects.md`, `docs/feature-map.md` and quickstart
- [ ] T059 [US13] Run the labelled set on the models people are likely to use, and a recorded set of ordinary work for SC-010; publish the figures in `docs/src/configuration/projects.md`
