# Projects

## Projects (`specs/040-projects-mode/`, `specs/041-project-coding-workspace/`)

A **project** mounts one host folder to exactly one agent (`project` table behind `ProjectStorage`;
`crates/vizier-core/src/projects/`). A project chat is its own channel kind,
`VizierChannelId::Project(username, project_id)` with slug `project__{user}__{id}` (040 stored it as
`HTTP(user, "project__<id>")`; `projects::migrate::migrate_project_channels` rewrites every stored
slug/JSON once at startup under `migration.project_channel_v1`, and is tracked on #82). The web wire
`channel_id` is unchanged (`project__<id>`); `VizierChannelId::from_web(user, channel_id)` is the one
constructor, `web_user()` the one "the person in this chat" accessor, and `web_channel_id()` the wire
id. `projects::channel` keeps only the wire prefix (`PREFIX`, `channel_id`, `project_id`) and path
helpers; `projects::access` is the only permission matrix (`all_agents:projects`,
`owned_agents:projects`; management is the project owner or the all-agents permission; creation
requires a desktop principal). `service/projects.rs` owns the DTOs, folder validation (canonical,
must exist, never the app workspace or inside it), soft removal (`turn_active` while a turn is
pending), the mode, file suggestions, git and worktree operations; routes live in
`crates/vizier-http/src/api/v1/agents/projects.rs`.

`projects::context::for_turn(deps, session, request)` replaces 040's `for_session`: a `Project`
session resolves the project, the topic's worktree as `cwd`, the saved mode and a git probe; a
`Subagent` piece with `VizierRequest.project_scope` (set only by
`Subagents::spawn`) resolves the same project under the launching turn's mode and
re-checks the owner's permission. It is resolved once per turn and passed to the system prompt
(`agents/agent/system_prompt/project.rs`, stable per chat) and to `ToolContext.project`. Volatile
state (mode, branch, shell switch, folder availability) goes in the per-message `## Project state`
section of `context_md` (`system_prompt/context.rs`, `context_md_with`), never the system prompt, so
a switch cannot invalidate the prompt cache for the history.

**Coding tools** (`crates/vizier-core/src/projects/tools/`): one `REGISTRY` (`ProjectToolSpec {
access: Read|Plan|Write|Command, needs_git, tool }`) decides `offered(project)` for the turn,
`call(name, args, ctx)` refuses a name not offered (`tool_not_offered`), and `output_schema` serves
docs. `ProjectSource` (a per-turn source, `ToolTarget::Turn { source: "project" }`) offers the entries and
adds `coding` whenever a project context exists (both modes and an unavailable folder, so
`SANDBOX.md` is stable); `RouterBridge` dispatches it to `projects::tools::call`, and the source
answers `docs_tools`' output schemas from the registry. Plan offers reads plus `propose_plan` (an ending tool); Build adds
`write_file`/`edit_file` and `workspace_shell` when the shell switch is on. `workspace_shell`
(`projects/shell.rs`) is now category `coding`. Paths go through one `projects::path::resolve`
(refuses absolute paths, `..`, symlinks out, and `.vizier/` from the root); walks use `ignore` with
hidden files shown and `.git/`/`.vizier/` skipped (`projects/tools/walk.rs`). `edit_file`/`write_file`
check `ProjectReadLedger` (`projects/ledger.rs`, on `VizierDependencies.project_ledger`, in memory,
1,024 entries per session); a read, a write or an `@` mention records the file's sha256. `@` mentions
resolve at turn start into `## Mentioned files` (`projects/mentions.rs`, never stored) and
suggestions come from `projects::suggest` (10 s per-folder cache, hand-rolled scorer).

**Git** (`projects/git/`): `Git { dir }` runs argv only, `-C`, `core.quotepath=off`, no color,
`GIT_TERMINAL_PROMPT=0`, `GIT_OPTIONAL_LOCKS=0` for reads, `LC_ALL=C`, a 15 s timeout with kill; `probe`
is `rev-parse`; `status.rs` holds the pure porcelain-v2/numstat/branch/log parsers; `worktree.rs`
appends `/.vizier/` to `info/exclude`. git is optional: absent git or a non-repository hides every git
surface (`GET …/git` answers `{available:false}`) and leaves the file tools working.

**Language intelligence** (`specs/054-project-lsp/`, `projects/lsp/`, `docs/src/configuration/projects.md`): language servers for project chats. `LspHost` (on `VizierDependencies.lsp`) owns one process per `(project, root, language)`, started in a spawned task the first time a tool reads, edits or asks about a file (`ensure` never waits) and bounded by `lsp.max_servers` (6; LRU eviction, `Availability::Busy` when every server has a question in flight; a 10-minute idle sweep). A `closed` set (switch off, project removed) refuses starts so a racing turn cannot leave a server behind. `languages.rs` is the table of 16 languages and their root rules (data, never a `match` on a language id); `search_path.rs` looks the command up on `PATH`, the login shell's `PATH` and well-known folders, never in the project folder, and removes secrets from the environment; `server.rs` is one process (hand-written JSON-RPC in `rpc.rs`, `position.rs` for 1-based scalar columns versus `utf-8`/`utf-16`, server requests answered per R11 including `applied: false`); `sync.rs` keeps documents in step by sha256 and snapshots the tree to send `didChangeWatchedFiles` after `workspace_shell` or a branch switch. `edit_file`/`write_file` call `tools::after_write`, which adds a `diagnostics` field (`diagnostics.rs`: pull where `diagnosticProvider` exists, otherwise a versioned or post-sync push, 3 s, and `current` is claimed only when an answer reflects this edit and no `$/progress` is open); `read_file` only warms the server. Five `lsp_*` registry tools (`needs_lsp`, offered in Plan and Build while the switch is on) return `status` results, never errors. The switch is `project.lsp_enabled` (new projects on, old rows off, tracked on #82) and `project_lsp_override` (env encrypted); `service/project_lsp.rs` owns status, overrides and restart, and `InboxEvent::ProjectLsp` / `InboxFrame::Lsp` push the status (coalesced to 250 ms per project) to people who can use the project. The WebUI panel is `screens/chat/LspPanel.tsx`; the strip item is `StatusStripItem { id: "lsp", dot, display }` in `design/`. The system prompt holds one fixed sentence (`LSP_GUIDANCE`); the switch itself rides in `## Project state`. Vizier never installs a server. Tests: `tests/lsp_host.rs` and `projects/tools/lsp_tests.rs` use `examples/fake_lsp.rs`; `tests/lsp_real.rs` runs clangd and rust-analyzer when installed.

**Mode and worktrees**: `project_chat (agent_id, channel, topic, mode, updated_at)`, no row meaning
`plan`, written only by `PUT …/mode`; deleted with the topic/agent. `project_worktree` binds one row
to one `(project_id, topic)` at `{root}/.vizier/{agent_id}/{name}`; creating it writes the row and the
chat's `session_detail` in one transaction, deleting it removes the folder/branch then the chat via
`SessionFiles::delete_conversation`; the ordinary topic delete delegates to the same path.
`project_has_main_turn` is the branch-switch guard for the main folder. The WebUI adds the composer
mode toggle (with "applies to the next message"), the plan card, the branch chip and changes panel,
the worktree dialog/delete confirmation, sidebar branch labels, and `@` mentions; `ProjectSession`
carries `mode`/`worktree`.

Project sessions are excluded from `conversation_rows` and `kind_of`; notifications link to
`/<agent>/projects/<id>/chat/<topic>`; usage reports `UsageActivity::Project` (label **Projects**,
place `project:<slug>:<topic>`, link to the project chat). History, files and the chat socket use the
existing channel routes with the project `channel_id`.

**Project skills** (FR-035–FR-043) are the third skill scope: `crates/vizier-core/src/skill/scopes.rs`
(`SkillScopes::for_turn(workspace, agent_id, cwd)` → project `.agents/skills` then `.claude/skills`,
agent, global; one entry per slug; `ScopedSkill` carries its folder and a bounded, confined
`resources()`). It is the **only scope outside the workspace**, so it is read where it lies and
**never indexed** — `recommend_skills` runs before a turn's project is resolved and the vector table
has no session identity. The four reading tools (`use_skill`, `list_skills`, `get_skill_details`,
`read_skill_resource`) resolve scopes from `ToolContext` per call, never in `new()`; the writing
tools stay workspace-scoped; `execute_skill_resource` refuses in a project chat (use
`workspace_shell`). The prompt lists them in `## Project Skills` (`system_prompt/project.rs`), and
`/name` resolution in `agents/process.rs` passes the same scopes. `SkillManager::scan` reports a
folder it cannot read instead of dropping it, and `Skill::author` is optional while `version` is a
`SkillVersion` (number or string) so ecosystem `SKILL.md` files parse.
