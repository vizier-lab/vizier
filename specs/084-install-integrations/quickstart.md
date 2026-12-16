# Quickstart: verify 084 end to end

## Setup

- **People**: root (administrator); ana and bob (roles with `agents:integrations`, `agents:create`, `agents:shell`); ivy (only `settings:integrations`).
- **Agents**, all on the offline `dummyplug`: `atlas` (ana's: Shell and HTTP on, own server `files`, the `mcp` grant), `nova` (bob's: Shell on, HTTP added but turned off), `steward` (ana's: Metavizier).
- **MCP**: the test servers the existing MCP tests use, one local and one remote that wants a header.
- **Driving the steps**: send `tools`, the tool's name, then the JSON request; the reply echoes the result (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`).
- **Runs**: (T) = `cargo test -p vizier-core install_integrations`, `cargo test -p vizier-core --test dummyplug_e2e install_integrations`, `cargo test -p vizier-http --test install_integrations`. (W) = `just web-check`. (UI) = `just run`, at 1280, 1000 and 375 px, light and dark.

## 1. Switches (Story 1)

| Step | Do | Expect |
|---|---|---|
| (T) | fresh install, and a database from the previous version | every kind on; `tools` on `atlas` is the same as before |
| (T) | root turns Shell off; `tools` on `atlas`, next message | no shell tools |
| (T) | the same with the `IntegrationChanged` event dropped | still no shell tools (the revision) |
| (T) | turn Shell off while `atlas` runs `slow` then a shell command in one turn | that turn finishes with the shell; the next has none |
| (T) | a scheduled run, a trigger run, a monitor check, a subagent, a side chat, a dream and an app function, each after turning off | none has the tools |
| (T) | turn Shell on again | `atlas` and `nova` have it, with the same folder and settings |
| (T) | turn HTTP off and on | still off on `nova` |
| (T) | turn `mcp` off | `files` is gone from `atlas`; its connected global servers still work |
| (T) | turn a channel off, on a fake reader; then with the event dropped | the reader stops; at most 10 seconds in the second case |
| (T) | make storage fail while reading the switches | the turn has only built-in tools; running readers stay; none starts |

## 2. Global servers (Story 2)

| Step | Do | Expect |
|---|---|---|
| (T) | root adds `github` (remote, with a header); read the stored row | the header is encrypted; no agent is connected |
| (T) | ana connects `atlas` | its tools from the next turn, under `github` |
| (T) | connect `nova` too; end one connection | the other keeps working |
| (T) | root changes the address; sends the header back masked | both use the new address; the header is kept |
| (T) | turn it off, then on | gone, then back, with nobody connecting again |
| (T) | delete without and with `confirm` | `409 attached` with the count; then server and connections gone, `disconnected` on both agents |
| (T) | as ana: every route and tool that returns anything about `github`, with the server down and its key in the URL | no address, command, header or variable anywhere, the log included; a fixed reason |
| (T) | add a server with no encryption key configured, then configure one and restart | the header is encrypted, and the server still connects |
| (T) | connect where an own server has the name; create an own server with the name of a connected one; rename `github` onto a taken name | three refusals, with their codes |

## 3. Nobody gets around it (Story 3)

With `shell`, `telegram` and `mcp` off:

| Step | Do | Expect |
|---|---|---|
| (T) | add, turn on and change each, as a person over HTTP and gRPC; `create_integration` and `update_integration` on `atlas`; the Metavizier tools on `steward` | each refused with `turned_off`; nothing stored |
| (T) | turn off and remove, the same ways | allowed |
| (T) | every install-wide operation as ana, ana's API key, and Metavizier acting for root | refused; nothing changed |
| (T) | `atlas`: `connect_global_server`; then take the grant away and call again | works; then refused |
| (T) | upgrade: roles before and after | only the administrator role gained `settings:integrations` |

## 4. Seeing why (Story 4)

| Step | Do | Expect |
|---|---|---|
| (UI) | ana opens the Channels, Addons and MCP pages of `atlas` with one of each off | "Turned off by an admin"; only remove or disconnect is offered |
| (UI) | root opens the same pages | the status leads to the switch in Settings |
| (UI) | new agent, guided and custom, with HTTP and Shell off | neither is offered nor added; the agent is created |

## 5. Many of them (Story 5)

| Step | Do | Expect |
|---|---|---|
| (W) | 50 addons and 100 agents in the component tests | search by a word of the description; filter counts; a switched row stays in place |
| (UI) | open a count, go to an agent; as ivy, the same | the agent's page opens; for ivy, names without links |
| (UI) | keyboard only: filter, search, switch, confirm, open and close the list and the form | focus is never lost; Escape closes |

## 6. The running binary

Run once on SQLite and once on PostgreSQL: start from a database of 0.18.1, do steps 1 and 2 by hand, restart, and check that the switches and servers are as they were. On a two-node cluster (`examples/fleet`), turn a channel and an addon off on one node and check them on the other.
