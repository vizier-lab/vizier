# Research: Project Mode

## R1. What the first Projects left behind

**Finding**: `7e9c4780` (#232, 2026-12-05) removed 26,822 lines because projects "were experimental and not effective". Still in the tree: `VizierChannelId::Project`, the `project__` slug, the `project` tables on PostgreSQL and on older SQLite files, `UsageActivity::Project`, the `Coding` tool category, `vizier_fleet::check_projects`, and 16 retired tool names. The code is readable at `7e9c4780^`.

**Decision**: restore `path`, `git`, `ledger`, `instructions`, `mentions`, `suggest`, `shell`, `access`, project skill scopes and the file and git tools, adapted to today's `TurnToolSource`. Leave out `lsp/` (about 125 KB, its own process host), Plan/Build mode, `propose_plan` and the old channel migration.

**Rationale**: the confinement and git parsing were tested and are independent of why the feature was not useful. The old UI had no place to read files, only a floating diff dialog; the new spec starts from that gap.

**Alternatives**: writing it all anew (repeats solved problems); reverting the commit (brings back what was heavy, and conflicts with a month of changes).

## R2. Engine or client tools (Desktop App-only + Remote Mode)

**Decision**: client-side in the desktop app (`app/src-tauri/src/projects/`), exposed to agents as **client tools** marked `device: { label, remote: true }`.

**Rationale**: follows the exact same seam as **Apps** (`docs/architecture/apps.md`), the **Desktop Browser**, and **Companion Mode**:
- Works identically whether the active account is *This computer* or a *server account* (the folder is always on the user's machine).
- Automatically **compatible with Remote Mode**: while the desktop app hosts a project conversation, the user's other devices (phone, laptop browser) can chat with the agent and borrow this computer's `project_*` tools, bounded by `VizierRequest.borrower` and instant `revoke`.
- Keeps `vizier-core`, `vizier-http`, `vizier-grpc`, and `vizier-fleet` completely free of local-filesystem coupling.

**Trade-off**: project tools are available only when the desktop app is connected (directly or hosting via Remote Mode), and unattended runs (subagents, detached scripts, scheduled tasks) do not have client tools—matching Remote Mode's existing safety boundary.

## R3. Who may open a folder

**Decision**: the desktop app's own user (local IPC `/projects/…` answered by `app/src-tauri/src/shell.rs`, never reaching a remote server). Other devices reach an open project only by borrowing its tools over Remote Mode when the desktop user explicitly hosts the conversation.

## R4. Where a call is decided

**Decision**: `RouterBridge::dispatch`, after the hooks and before the target. Every nested call goes through it: built-in, integration, client and custom tools. Each project tool states its action; the policy never matches on tool names.

**Rationale**: scripts are the only way an agent reaches tools, so this one place is enough. A hook (`on_nested_tool_call`) was considered, but hooks rewrite a call and hold no turn context.

**Classifier**: none. A model can be talked round by what it reads, adds delay to each call and gives different answers on different days. One may later turn an allow into an ask, never the reverse.

## R5. Tools that reach the host another way

**Decision**: in a project chat, engine tools are offered from an allow list. `shell_exec` and `execute_skill_resource` are not on it; the project's command tool replaces both. MCP and client tools are offered but count as `external`, which asks. Custom tools are allowed: their own nested calls are decided one by one.

Subagents and detached scripts of a project chat carry the project with them. Nobody is there to answer them, so an ask becomes a refusal `needs_approval` that tells the agent to do it in the main turn.

## R6. Trust, the ceiling, and an agent that edits its own rules

**Problem**: "the agent may not edit `settings.json`" cannot be held by a path rule alone, since any allowed command could write the file.

**Decision**: trust belongs to content. The person accepts settings with a known SHA-256, stored in the database.

- Content that matches applies in full.
- Content that differs applies only where it is **stricter** than what was accepted. Anything wider waits, and the workspace shows what would change with an Accept button.
- A project never accepted uses the stricter of its file and the person's ceiling. The ceiling is a personal setting, `balanced` by default.
- A save by the person in Review counts as accepting. An edit in another editor asks once.

**Rationale**: this answers a cloned repository, an agent's edit and a teammate's commit pulled in with one rule.

**Alternatives**: trusting the folder once (a later `git pull` could widen permissions unseen); locking the file (cannot be held against a shell).

## R7. Asking and waiting

**Decision**: a call that needs approval writes a `project_approval` row, shows a card in Chat, and in the strip's place on Review and Browser, where it can be answered too, and waits inside the call the way `ask_sensitive_input` does. When the call's time runs out first, it returns `needs_approval` and the row stays open. A later yes gives a grant good for that one action and starts a turn, as an answered question does.

Choices: **Allow once**, **Always allow** `<rule>`, **Don't allow**. "Always" writes the shown rule to `.vizier/settings.local.json` and accepts the new content. It is offered for every command, with `exact:` or `always:` rules for what asks under every preset; not for files that always ask, nor where the project's own `ask` rule covers the command.

**Rationale**: a person may answer in an hour, and `tools.timeout` is minutes. Raising the timeout would hold a turn open and lose the request on restart.

## R8. Specs, and what Proven means

**Decision**: the repository's markdown is the spec. A requirement may name a check, written as a command or as words. Status is worked out on each read:

- `Proven`: the check is a command, and its latest recorded run exited 0 with the requirement's files unchanged since; or the person confirmed it, with the files unchanged since.
- `Needs you`: the agent raised a question on it, or its check is words and nobody has confirmed.
- `Not true now`: the latest run failed, or it was proven and files have changed since.
- `Building`, `Agreed`, `Draft` otherwise.

An agent can attach a run it made, by id. The engine checks that the command is the one written in the spec. An agent cannot set a status. Changing the check text after agreement drops the proof.

A commit alone does not prove a requirement; it is shown beside the evidence. The spec lists commits as evidence, so this is stricter than its wording: a commit shows that something changed, not that it works.

**Limit**: a weak check still passes. The person sees the command beside the word Proven, which is what makes that visible.

**Alternatives**: a database of requirements (a second copy that drifts from the file); letting the agent mark them (what the spec rules out).

## R9. Walking files

**Decision**: add `ignore`. It is pure Rust and was accepted for the same use in spec 041.

## R10. Terminal

**Decision**: the tab lists commands run in the session, live, with their output kept to the existing 64 KB per stream, and has a line for the person to run one. The person's own commands are not asked about.

**Rationale**: `@` needs recorded output, evidence needs exit codes, and both come from recorded runs. A real terminal needs `portable-pty`, a terminal component in the page and a byte stream over both transports, for something the person's own terminal does better.

**Cost**: no interactive programs (`vim`, prompts).

## R11. Browser tab

**Decision**: show the agent's browser for the session, using the screencast, input replay and take-over that exist (`app/src-tauri/src/browser/`), at full size. Quoting asks the page for its selection through the same DevTools session. In a plain browser the tab says it needs the desktop app.

**Rationale**: an `iframe` of `localhost` cannot be read across origins, so quoting would not work, many dev servers refuse framing, and the person would look at a different page than the agent.

## R12. Noticing outside changes

**Decision**: while a client watches a project, look every 2 seconds at `git status` and at the size and time of open files, and send a frame when something differs. Without git, only open files and opened folders are looked at. Stops when nobody watches.

**Alternatives**: `notify` (a new crate, a different backend per system, and limits on Linux for large trees). It can replace the inside of `changes.rs` later.

## R13. Slash commands

**Decision**: `/specify`, `/plan` and `/tasks` are built-in skills shipped in the binary, offered only in project chats, at the lowest precedence. A project with a skill of the same name uses its own. A project with `speckit-*` skills keeps them listed beside these.

**Rationale**: no new command machinery; `skill::invocation` already resolves names by scope.

## R14. Proposing a spec once

**Decision**: the system prompt says when to propose. `project_propose_spec` ends the turn with a card, and is no longer offered in that session once used. Declining is remembered for the session.

**Rationale**: "at most once" is then held by the engine, not by the model's memory. A session stands for a task here.
