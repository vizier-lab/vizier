# Architecture notes

Contributor-facing notes on how Vizier is built: the invariants, the one place each rule lives, and what a change must keep. They are for people and agents working on the code; the user documentation is `docs/src/` (published at www.vizier.rs/docs). The design history of each feature is in `specs/NNN-*/`.

Read the file for the area you are changing before you change it.

| File | Covers |
|---|---|
| [workspace.md](workspace.md) | Crates, their dependency rules, the WebUI build gotcha, CLI subcommands |
| [runtime.md](runtime.md) | Process startup, `VizierRuntime`, the transport and Fleet bus, row ownership and recovery, `VizierDependencies` |
| [desktop.md](desktop.md) | The Tauri app as a second host, identity, the service layer, the dispatcher, IPC, releases, Windows, the agent's browser |
| [agents.md](agents.md) | The agent seam (`AgentsClient`), `AgentHost`/supervisor, `VizierAgent`, MCP, user-invoked skills, side chats, artifacts and session files, the identity document `core/soul` |
| [tools.md](tools.md) | The `VizierTool` trait, categories, code mode, secrets, durable turns, steering, scratchpad, detached scripts, subagents, pruning, questions, client tools, turn-ending tools, generative UI, custom tools, shared chat, adding a tool or an addon |
| [integrations.md](integrations.md) | Integrations and agent self-management, channel readers, reactions, platform account links |
| [notifications.md](notifications.md) | The notification table, the creation path, setup outcomes, the inbox stream |
| [consultations.md](consultations.md) | Agents consulting other agents |
| [sessions.md](sessions.md) | `list_sessions` / `wake_session` |
| [apps.md](apps.md) | Agent-built apps, kept and run by the desktop app |
| [projects.md](projects.md) | Project mode: a folder an agent works in, its permissions, runs and specs, kept by the desktop app |
| [companion.md](companion.md) | Companion mode: the island, the computer tools, what an agent may do on the person's screen |
| [live-voice.md](live-voice.md) | Spoken calls over the topic socket, scoped API keys |
| [storage.md](storage.md) | SQL and blob backends, memory in the database, passages, version history, encryption at rest |
| [providers.md](providers.md) | The LLM transport, dialects, the catalogue and its sources, Bedrock |
| [scheduler.md](scheduler.md) | Cron and one-time tasks, task runs, dreams |
| [triggers.md](triggers.md) | Webhooks, monitors, triage, delivery |
| [time.md](time.md) | One clock (the host's zone) and the rules for timestamps |
| [observability.md](observability.md) | OpenTelemetry spans and usage accounting |
| [config.md](config.md) | Seed config, config-less mode, overrides |
| [webui.md](webui.md) | The WebUI stack, the phone shell, color themes |
| [landing.md](landing.md) | The website submodule and its deploy |
