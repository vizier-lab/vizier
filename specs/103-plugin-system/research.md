# Research: Plugin System and Admin Policy

Each decision was made against the code on this branch. "Today" is what the engine does now.

## What the code already gives us, and what it doesn't

| Fact found | Consequence |
|---|---|
| Hooks (`agents/hook/`) are built per request in `process.rs` for streaming. Reflections, side chats and monitor checks have `hooks: None` | A guard placed there would have gaps. It needs a seam of its own (R6) |
| `on_response` runs after the reply is saved, and an error in `on_tool_call` fails the turn | Same |
| Narration beside tool calls is saved and pushed by `StepRecorder` before the round's tools run | Reply hooks must run there too, not only on the final answer |
| Reply text isn't streamed from the model: `prompt_with` gets whole rounds | Holding a reply back costs only the hook's own time |
| Triage of trigger events sends payloads to a model outside any turn | The message point must run there as well |
| `KindListing`, `KindField`, `IntegrationKind::id` and `Contribution.addon` are `&'static str`; the registry is a fixed `Vec` | Must take owned text and a changeable set (R3) |
| Agents compare `install_revision` at every start of work | Policy and plugin changes ride the same revision: no new propagation (R1) |
| When that revision can't be read, work runs without integration tools | Not acceptable where a guard is required (R2) |
| rmcp 3.5.1 has `CustomRequest` in both directions and `_meta` on requests | One connection carries tools, hooks and calls back to Vizier (R4) |
| Agent pages run in a sandboxed frame served from a ticket URL with a policy of its own | Plugin pages reuse it, on the desktop too (R10) |
| Skills already install with the system's `git`, and `BlobSkills` spreads them over a cluster through the blob store | Same approach for packages (R5) |
| `ChannelPlatform` is a closed `Copy` enum in 26 files, and an enum in the proto | R9 |

## R1. Policy is an overlay read in `effective::in_use`

**Decision**: `integration_kind_off` stays the record of *off*. A new `connection_policy` table holds *on by default* and *required* with their agents and settings. `in_use` applies it: it adds what an agent lacks as an in-memory `Integration` (as it does for a global server) and lays locked values over the agent's settings. The agent's own row is never written. Turning a default off is a row in `policy_opt_out`.

**Why**: `in_use` is already the only place that says what an agent may use. An overlay means lifting a policy restores the agent's setup without a migration, and a new agent is covered with nothing to copy.

**Rejected**: writing rows into each agent (present and future agents drift, and lifting it needs to know what was there before).

**Refusals** are decided in `integrations/policy.rs::check_change`, called from `service.rs` (`create`, `update`, `delete`, `set_connection`), which all callers already use.

## R2. When storage can't answer

**Decision**: `current_tools()` returns an error, and the start of work fails with a message a person can retry, when the policy can't be read. Today's fallback (work without integrations) goes away.

**Why**: the fallback can't know whether a guard was required meanwhile. When this read fails, saving history fails too, so little work is lost that would have succeeded. This is the one change an install without plugins or policies can notice, and only while its database is failing.

**Rejected**: falling back when the last policy known had no required guard. It leaves a window after one is added.

## R3. Kinds that come and go

**Decision**: the listing types hold `Cow<'static, str>`; `id()` returns `&str`. `IntegrationKinds` keeps built-in and host kinds as they are and adds an `ArcSwap` of plugin kinds. `all()` returns a `Vec`. Each plugin with something for agents is one kind (`PluginKind`), family `addon`, whose id is the plugin's; a channel is a second one, `<id>_channel`.

**Why**: settings forms, secrets, redaction, grants, export, usage and the catalogue all work from a kind. Nothing downstream learns the word "plugin". The JSON is unchanged.

A plugin that exists only for others (every tool `hidden`, no hooks for agents) or adds only to the WebUI is left out of the addon listing.

**Notes**: an unknown kind's settings are encrypted whole, so those of a removed plugin stay protected. A test must cover reading them after a reinstall. A plugin id must not equal a built-in kind, a tool category or a host's kind.

## R4. The protocol is MCP, with additions

**Decision**: local and remote plugins are MCP servers, over stdio or streamable HTTP. Tools are plain MCP tools. Hooks, channels, page calls and actions are custom requests named `vizier/…` to the plugin. Calls back are custom requests to Vizier. Who a request is for, and that agent's settings, travel in `_meta`. A server that knows nothing of this works as it is. See [contracts/protocol.md](contracts/protocol.md).

**Why**: libraries exist in most languages, an existing server needs only a manifest, and there is one connection to start, watch and restart.

**Rejected**: MCP for tools and a second protocol for the rest (two lifecycles); WebAssembly (few languages can use the network or libraries comfortably, and a large dependency); MCP sampling for model calls (it can't name one of our settings or carry the request it belongs to).

**Embedded scripts** use the existing `sandbox::execute_with_input`: the hook's input is `input`, the result is the script's value. A `SandboxBridge` of its own offers only the declared tools and `ask_model`.

## R5. Packages, builds and nodes

**Decision**:
- Fetch: system `git` (shallow, resolved to a commit), `reqwest` for archives, a copy for folders. `tar`, `flate2` and `zip` are present. A guarded unpack refuses links and paths that leave the folder, more than 20,000 files, or more than 500 MB unpacked.
- The fingerprint is a SHA-256 over sorted paths, modes and content hashes, for all sources. Approval is bound to it.
- The package as fetched is stored in the blob store. Each node that needs it unpacks and builds in `{workspace}/plugins/{id}/{fingerprint}/`. The node that takes the install builds first; the others follow the same approved commands.
- Building and running start from an empty environment plus a short list (`PATH`, `HOME`, locale, temp folders, what Windows needs). Vizier's own variables and provider keys aren't on it.
- stdin is closed, output is capped at 1 MB kept, and a stop ends the whole process tree (`agents/shell/process_tree.rs`, moved to `process/`).

**Why**: builds depend on the system, so build output can't be shared between nodes in general.

**Rejected**: a git library (large, and skills already need `git`); a file watcher crate for linked folders (comparing change times once a second is enough).

**New direct dependency**: `semver`, already in the lock file, for version ranges.

## R6. One gate for every way work is done

**Decision**: a new `plugins::hooks::Gate`, taken from the tool snapshot and held in a **required** field of `ToolContext`. The streaming hooks stay as they are and run after it. `ToolContext` has no default, so each of its literals must say where its gate comes from; that includes reflections, side chats, checks and titles. A script like `scripts/048-…` refuses a gate made empty outside tests.

| Point | Called from |
|---|---|
| message | before the request is saved, in chat, dream, reflection and side chat; `read_steered`, before the message joins the turn; triage, for each event |
| before a tool | the agent loops for direct calls; `RouterBridge::dispatch_to` for every nested one (router, client, custom and app tools) |
| after a tool | the same two places, on the value; the report of `execute_python` counts as output |
| reply | narration before `StepRecorder` saves it; the final text before audio, saving and sending |
| handover | where `on_handover` is told today, observing only |

**Order**: changing hooks in their saved order, then guards in theirs. A denial becomes the tool's result (`denied: …`), never an error of the turn.

**A guard that changes a value** (removing a word from a reply) sends it round the guards once more, since the earlier ones judged another value. If it changes again in the second round, it is denied. So every guard has judged exactly what goes on. A changed tool input is checked against that tool's schema first; one that doesn't fit counts as a failure of the hook.

**Originals** kept by a hook (`keep_original`) are saved only after the guards have passed the call without changing it.

**One call unchanged**: scripts can pass `unchanged_by_plugins=True` to any tool. The bridge takes it out before the input is checked and skips changing hooks for that call. Guards still run. The name is reserved, so no tool may have an argument called that.

**Telling the agent**: the `tells_agent` line of each hook is added to the descriptions of the tools it applies to, when the tool snapshot is built.

**Failing**: a hook says *go on* or *deny*. For a guard of a required plugin it is always *deny*, also while the plugin starts (work waits up to 30 seconds), is off by `--no-plugins`, or isn't ready on this node.

**Secrets**: what a hook is sent goes through the turn's redactor first, each value replaced by a numbered mark, and marks in the answer are turned back. A plugin never sees them, and what runs is still what was judged.

**Side chats and live voice**: a side chat has no tools, so only the message and reply points apply. A spoken turn is an ordinary one, and what is read aloud is the reply after the gate.

**Not covered, and said so in the guide**: the journal row that lets a turn survive a restart holds the message as it arrived until the turn ends. Thoughts are offered to a reply hook that asks for them; the default is replies and narration.

## R7. Calls back to Vizier

**Decision**: every request to a plugin carries a random call token, valid until it is answered. `vizier/tools.call` and `vizier/model.ask` must quote it; without one there is nobody to act for, and the call is refused. The token leads to the agent, the asker, the conversation, the chain of plugins so far and what may be used.

- Tools go through `RouterBridge` with `interactive: false`, no client and the chain. The gate skips hooks of plugins in the chain, and hooks started by such a call get no token of their own. Loops can't form.
- In a learning turn or a side chat the catalogue is the one that turn has.
- Hooks that run afterwards go to a bounded queue (4 at once and 64 waiting for each plugin). When it is full, the new one is dropped and recorded.

## R8. Models and spending

**Decision**: a field type `model` holds `{provider, model, effort}`; empty means the agent's chat model. The call is built like triage's: no tools, no agent context. It is recorded as `UsageActivity::Plugin` with a new `plugin` column on usage events. A `plugin_day` row holds calls and cost for the day. One guarded update takes a call only while both are under the limit, so nodes can't race past it. The cost is added when the answer arrives. The day is the server's local day.

**Limit by default**: $1.00 for a plugin that asks models. For models without a price, 200 calls.

**Accepted**: calls already running when the limit is reached may end slightly over it. None starts after.

## R9. Platforms that aren't in the enum

**Decision**: `ChannelPlatform` gains `Plugin(Arc<str>)` and stops being `Copy`. It is stored as `plugin:<id>`. `VizierChannelId` gains `Plugin { platform, chat }`. REST and gRPC keep their enum, with one new value `plugin` and a field beside it that names which.

**Why**: links, health, usage and readers are keyed by this type. Reusing it keeps `platform_links::sender` the only way a person is recognised. Changing the proto enum to text would break clients.

**Rejected**: leaked static text to keep `Copy` (platform names come from requests, so it could grow without limit).

The reader is one `PluginReader` implementing `VizierChannel`, so `ChannelConnections`, backoff, leases and `FatalChannelError` apply unchanged.

## R10. The WebUI

**Decision**:
- Pages, panels, widgets, overlays and result views are frames served by the existing ticket route from the plugin's folder in the package, with a policy that allows that folder only. They talk through a separate message set that shares `lib/uiPage/host.ts`'s parsing and limits.
- The shell draws one layer for widgets and overlays, under everything that is a portal. Sign-in, permission, approval and plugin review routes don't mount it.
- A look is a file of role values. It goes through `lib/themes` like a scheme; corners use the existing radius tokens. **Density needs a new token**, designed in `design/` first.
- Which look, whether it is locked, and the sign-in brand come from one small public route, since sign-in has no session. It returns only what is made the default.
- Actions are drawn by Vizier and registered through `useAction`, so search and shortcuts get them.

**A gateway doesn't run plugins.** A call that concerns an agent goes through `AgentsClient` to the agent's worker, as the agent seam requires. One that doesn't goes to `plugin.{id}.req`, answered by the node holding the lease `plugin.{id}`, because the bus has no queue groups.

## R11. Labels and notes

**Decision**: a table `plugin_mark`, keyed by the reply's history uid, the way reactions are. Labels are filled in on read. Notes reach the agent at the next round boundary, where deliveries are claimed, or else in the next turn's context; a mark says when it was read. Neither starts a turn.

## R12. Needed plugins

**Decision**: `requires.plugins` is checked when an install is reviewed, updated, taken back, turned off or removed, in the transaction that would change it. There is no solver: one version is installed and it either fits or is refused. `in_use` adds needed addons to agents that have the plugin, in dependency order. Readiness is computed from the needed plugins, not stored.

## R13. No feature flag

**Decision**: plugins are part of the engine, switched by configuration (`plugins.enabled`, `plugins.allow_builds`) and `--no-plugins`.

**Why**: there is no new heavy dependency to leave out, and a build without the gate would treat a stored required guard as absent.

## R14. Looks of the review and state

The mockup decides layout and words. Build output and install state are read by polling once a second with an offset: it works the same over the desktop's IPC, and an install is short and rare.
