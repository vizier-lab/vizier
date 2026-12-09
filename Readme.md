<p align="center">
  <img src="docs/src/images/logo.png" alt="Vizier logo" width="128" height="128">
</p>

<h1 align="center">Vizier</h1>

> **A digital steward for Your Majesty.**\
> AI agents that remember who they are, and who you are. Hosted by you.

Vizier runs many AI agents at once, each with its own provider, tools, memory and identity, and lets you reach them over Discord, Telegram, a REST/WebSocket API and a bundled WebUI. It ships as a single Rust binary for servers and as a desktop app. Storage is embedded SQLite, so it needs no external services.

🌐 **Website and docs:** https://www.vizier.rs (docs source in [`docs/src/`](docs/src/))

## Features

- **Channels**: Discord, Telegram, REST, WebSocket and the WebUI, with slash commands for sessions, checkpoints and aborts.
- **Providers**: every provider in the [models.dev](https://models.dev) catalogue, plus Ollama, llama.cpp, ChatGPT and GitHub Copilot sign-in, AWS Bedrock and your own OpenAI- or Anthropic-compatible endpoints.
- **Memory**: markdown documents organized into per-agent bundles with a link graph, semantic search, version history, and export/import.
- **Tools**: the agent works through a sandboxed Python interpreter that calls its tools as functions (shell, web, scheduler, memory, skills, files, voice, images, MCP servers, sub-agents, consulting other agents, and functions it saves for itself).
- **Skills**: reusable `SKILL.md` packages, global or per agent, installed from a registry, git or a local path.
- **Dream cycle**: scheduled reflection that turns recent conversations into memory.
- **Triggers and tasks**: cron and one-time tasks, webhooks and monitors that start agent runs.
- **Multi-user**: JWT and API keys, roles with granular permissions, agent ownership and sharing.
- **Config-less**: runs with no config file; everything is managed in the WebUI or the API.

## Quick start

```sh
curl -fsSL https://get.vizier.rs | sh    # or: cargo install vizier / cargo binstall vizier
VIZIER_JWT_SECRET=$(openssl rand -hex 32) vizier run
```

Open http://localhost:9999, create the first user, add a provider under **Settings → Providers**, and create an agent. See [Quick Start](docs/src/server/quick-start.md) and the [CLI reference](docs/src/configuration/cli.md).

**Desktop app**: download it from the [latest release](https://github.com/vizier-lab/vizier/releases/latest) (macOS `.dmg` for Apple silicon or Intel, macOS 12 or later; Linux `.AppImage`; Windows `-setup.exe`). It runs the same engine in a window, signs you in automatically and opens no port by default. The builds are unsigned for now; see [Install the Desktop App](docs/src/app/installation.md).

**Docker**:

```sh
docker run -p 9999:9999 -v vizier-data:/data \
  -e VIZIER_DATA_DIR=/data -e VIZIER_JWT_SECRET=$(openssl rand -hex 32) \
  blinfoldking/vizier
```

Images are `blinfoldking/vizier` and `ghcr.io/vizier-lab/vizier`; a sample `docker-compose.yaml` is included. Environment variables are listed in the [CLI reference](docs/src/configuration/cli.md).

**Kubernetes**: each release publishes a Helm chart to `oci://ghcr.io/vizier-lab/charts/vizier`. See the [Kubernetes guide](docs/src/server/kubernetes.md).

## API

REST under `/api/v1` (Swagger UI at `/swagger`) and a streaming WebSocket per conversation. Authenticate with `Authorization: Bearer <jwt>` or `Authorization: ApiKey vk_…`. See [REST API](docs/src/api-integration/rest-api.md); to embed the engine in your own program, see [Building on vizier-core](docs/src/api-integration/building-on-vizier-core.md).

## Development

```sh
git clone --recurse-submodules https://github.com/vizier-lab/vizier.git
cd vizier
just install   # submodules, npm install in design/ and webui/, cargo fetch
just run       # the server with dev.vizier.yaml, WebUI on http://localhost:9999
```

[CONTRIBUTING.md](CONTRIBUTING.md) covers the checks a change must pass and the commit and pull request conventions; [Building from Source](docs/src/getting-started/contributing.md) covers the workspace layout, the WebUI, the desktop app (including Windows), testing offline with dummyplug, and releases. Architecture notes for contributors are in [`docs/architecture/`](docs/architecture/README.md). Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

MIT
