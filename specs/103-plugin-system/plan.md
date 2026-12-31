# Implementation Plan: Plugin System and Admin Policy

**Branch**: `103-plugin-system` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md) | **Mockup**: [mockup.html](mockup.html)

## Summary

- **Policy** is an overlay that `effective::in_use` applies when it decides what an agent may use. Agents' own rows are never rewritten.
- **A plugin is an integration kind** that can come and go. Its program speaks MCP with a few added requests; short ones are embedded scripts.
- **Hooks run in one gate** that every way of working has to pass, separate from today's streaming hooks.
- **WebUI parts** are sandboxed frames, served the way agent pages are.

It is one spec and one pull request, built in six phases.

## Technical Context

**Language/Version**: Rust 2024 (workspace), TypeScript with React 19

**Primary Dependencies**: rmcp 3.5.1, monty 1.0.0, reqwest, tar, flate2, zip, all present. `semver` becomes a direct dependency (already in the lock file). System `git` for Git sources, as for skills

**Storage**: SQLite and PostgreSQL through `SqlStorage`; packages in the blob store; prepared copies in `{workspace}/plugins/` ([data-model.md](data-model.md))

**Testing**: `cargo test`, a test plugin built with the workspace, `tests/plugins_e2e.rs` with dummyplug, `just web-check`, [quickstart.md](quickstart.md)

**Target Platform**: Linux, macOS and Windows; server, cluster and desktop app

**Project Type**: existing multi-crate app with a WebUI

**Performance Goals**: at most 50 ms of Vizier's own time for each hook; nothing measurable without plugins

**Constraints**: a required guard has no gaps and fails closed; nothing runs before approval; shared secrets never leave; an upgraded install behaves as before

**Scale/Scope**: about 12 tables, 25 routes, 12 screens; hundreds of agents, tens of plugins

No open questions: [research.md](research.md) settles each unknown.

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean | Pass. MCP, the sandbox, the frame route, the revision and the blob store are reused; one small dependency |
| II. Trait extensibility | Pass. `PluginKind` and `PluginReader` implement existing traits; the three ways to run are one `PluginLink` trait. Listing types take owned text for all kinds |
| III. Self-contained | Pass. Nothing is needed until someone installs a plugin that needs it |
| IV. Portability | Pass with care: process trees and the environment list are per system, kept in `process/` |
| V. Errors and tracing | Pass |
| Feature flag | None, on purpose: no optional dependency, and a build without the gate would ignore a required guard (R13) |
| Design before UI | Mockup exists. Components go to `design/` with stories first; density needs a token designed there |
| API carries its proto | In the same commit as each route |
| E2E with dummyplug | [quickstart.md](quickstart.md) |
| Compatibility entries in #82 | None expected: old rows read as "available" and "no plugin" |

Re-checked after design: no new violations. The two exceptions are under Complexity Tracking.

## Design

1. **Policy** (`integrations/policy.rs`). `in_use` reads policies with the switches and servers and lays them over (R1). `service.rs` asks `policy::check_change` before each write. Global secret references resolve for policy values only. If policy can't be read, work doesn't start (R2).
2. **Kinds** (`integrations/kind.rs`, `mod.rs`). Owned text, a changeable set, two field additions (`sent_to`, type `model`). A mechanical change on its own, with no change in behaviour (R3).
3. **Plugins** (`plugins/`). `service` is the only writer and holds permissions and confirmation; `install` runs fetch, review, build and check; `package` unpacks and fingerprints; `manifest` parses. `host` keeps each node's running plugins in line with storage, as `ChannelConnections` does for readers, on the revision and the change event.
4. **Links** (`plugins/link/`). `PluginLink::request(call, method, params)` with three implementations: local, remote, script. Restart with growing pauses comes from `agents/supervisor.rs`.
5. **Gate** (`plugins/hooks.rs`). Built with the tool snapshot, held in a required field of `ToolContext`, called at the points in R6. It owns order, time limits, failing closed, masks for secrets and events.
6. **Calls back** (`plugins/callback.rs`). Tokens, declared tools through `RouterBridge`, models with the day's limit (R7, R8).
7. **Needed plugins** (`plugins/needs.rs`). Pure functions over manifests: fits, missing, circle, who breaks. Used by install, service and `in_use` (R12).
8. **WebUI**. A store for what plugins add, a layer in the shell, one frame host shared with agent pages, and the screens in the mockup.
9. **Channels**. `ChannelPlatform::Plugin`, one reader, everything else unchanged (R9).

## Delivery

| Phase | Stories | Contents | Done when |
|---|---|---|---|
| 1. Policy | 1, 2 | overlay, refusals, addon and server screens, owner's view | quickstart A |
| 2. Packages and tools | 3, 4, 8, 9 | owned kinds, manifest, install, build, host, links, updates, command line, guide | quickstart B |
| 3. Hooks | 5, 10, 11 | gate, events, order, changes shown in chat, calls back, limits, labels and notes | quickstart C |
| 4. Needed plugins | 12 | needs, review states, confirming | quickstart D |
| 5. WebUI | 6 | frames, layer, looks, pages, widgets, overlays, actions | quickstart E |
| 6. Channels | 7 | platform, reader, set-up | quickstart F |

All six are commits on this branch and merge together, so no release has only some of them. The phases are the order of work: each ends with its quickstart section passing, clippy at zero and the web checks green. Phase 3 is done in two halves: the gate with guards, then changes and calls back.

To keep one large pull request reviewable:
- Changes without new behaviour (owned kind text, `ChannelPlatform` losing `Copy`, moving process trees) are commits of their own.
- Each commit builds and passes its tests, and generated files (`.proto`, `field-numbers.lock`) go with the route that caused them.
- Master is merged in at the end of each phase.
- The pull request is a draft from phase 1, is labelled `full-ci`, and its description lists the commits of each phase.

## Risks

| Risk | What we do |
|---|---|
| A new kind of work bypasses the gate | A required field on `ToolContext`, one table-driven test over all kinds of work, a script in CI |
| Guards add waiting to every step | Time shown on each plugin's page; tool points filtered by name before anything is sent |
| One shared plugin mixes agents' settings | Settings only in the request; the test plugin answers with what it got while many agents call at once |
| `ChannelPlatform` losing `Copy` touches 26 files | Its own commit without behaviour changes |
| Builds differ between nodes | State for each node is shown; work needing a guard is blocked on a node without it |
| A long-lived branch drifts from master, above all in migration numbers and `process.rs` | Merge at each phase; number migrations again before the final merge |
| The unsandboxed trust is misread | Wording fixed in the mockup; test with someone new to it (SC-006) |

## Project Structure

```text
specs/103-plugin-system/   spec, mockup, plan, research, data-model, quickstart, contracts/

crates/vizier-core/src/
├── plugins/               new: mod, manifest, package, install, service, host,
│                          hooks, callback, needs, kind, channel, link/{mod,local,remote,script}
├── integrations/          policy.rs new; effective, service, install, kind, mod, references, resolve
├── agents/                tools/mod.rs (ToolContext), tools/python/bridge.rs, agent/{mod,reflect,side_chat}.rs, steps.rs
├── triggers/triage.rs     the message point
├── process/               process trees and the child environment, moved from the shell
├── schema/                plugin.rs new; integration, commands, session, usage
├── storage/               plugin.rs, connection_policy.rs new; migrations
├── platform_links/, channels/connections.rs
└── agents_client.rs       page and action calls that concern an agent
crates/vizier-core/examples/test_plugin.rs     used by the tests
crates/vizier-core/tests/plugins_e2e.rs
crates/vizier-http/src/api/v1/plugins.rs, install_integrations.rs, ui_frame.rs
crates/vizier-grpc/src/services/plugins.rs; crates/vizier-schema/proto/ (generated)
crates/vizier/src/cli/plugin.rs
design/src/components/     PolicyPick, PluginReview, HookOrder, PluginWidget, ReplyLabel, …
webui/app/{stores/plugins.ts, lib/plugins/, screens/plugins/, screens/shell/PluginLayer.tsx}
examples/plugins/          one for each kind of contribution
docs/architecture/plugins.md; docs/src/configuration/{plugins,policy}.md; docs/src/plugins/ (authors)
docs/feature-map.md
```

**Structure Decision**: plugins are a module of `vizier-core`, not a crate: they need the tool loop, storage and channels, and those need the gate.

## Complexity Tracking

| Exception | Why | Simpler way, and why not |
|---|---|---|
| A plugin's program is shared between agents, against "per-agent isolation" | Fifty agents would mean fifty copies of each guard | One for each agent stays available as `isolation: agent`. Settings travel with each request, and the review says that they are shared |
| Two kinds of hooks in the engine | The streaming ones only report; a guard must deny, fail closed and run where nothing streams | Extending `VizierSessionHook`: its errors fail the turn, and four ways of working have no hooks |
