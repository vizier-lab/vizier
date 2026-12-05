# Configuration

## Config-less mode

Resolution order for the config file: explicit `-c` → `$VIZIER_CONFIG` → `./.vizier.yaml` → built-in defaults. In the no-file path, the workspace resolves to `$VIZIER_DATA_DIR` or `$HOME/.vizier`, and storage defaults to `sqlite`.

## Config layering

- `.vizier.yaml` (top-level key `vizier:`) is **seed config**, read once by the binary: `cli::config_resolve::resolve` picks the file (`-c`, `$VIZIER_CONFIG`, `./.vizier.yaml`) and calls `VizierConfig::from_path`, or builds the defaults on `$VIZIER_DATA_DIR`/`$HOME/.vizier`; an embedder calls `VizierConfig::with_workspace` instead. Supports `${ENV_VAR}` expansion (`shellexpand`). `dev.vizier.yaml` is the local dev config (already has working keys — don't treat it as a template to copy secrets from).
- There is no YAML `providers` section any more: a leftover one is ignored with a warning naming the env var to set. Provider credentials live in storage (Settings › Providers, `/api/v1/providers`) or env vars. `catalogue.refresh` (default `true`), `catalogue.ttl` (default `24h`) and `catalogue.url` control the catalogue refresh (also `--catalogue-refresh`/`--catalogue-ttl` and `VIZIER_CATALOGUE_REFRESH`/`VIZIER_CATALOGUE_TTL`). Agents are **never** defined in YAML — they're created/updated only through the WebUI/HTTP API and persisted to storage.
- `AgentConfig` no longer carries `discord_token`, `telegram_token`, `tools.discord`, `tools.telegram`, `tools.brave_search` or `tools.mcp_servers` (spec 016): those are integrations. Rows saved before still load (unknown keys are ignored) and drop the keys on their next save.
- `AgentConfig` also carries `chunking` (`ChunkLimits`: `target_size`/`min_size`/`max_size`) and `auto_context` (`chat_passages` default 5, `silent_read_passages` default **0**, `threshold` default 0.6, `size_cap`, `per_document`). `SilentRead` fires for every non-mention Discord guild message and every Telegram group message, so its budget is separate and off by default — its cost would otherwise scale with channel traffic. The automatic-context threshold is provisional and meant to be derived by replaying stored session history.
- CLI flags (`--port`, `--workspace`/`--data-dir`, `--storage`, `--workers`, `--ws-idle-timeout`) override whatever the config file loaded, applied via `VizierConfig::apply_overrides`.
- Docker env vars (`VIZIER_CONFIG`, `VIZIER_DATA_DIR`/`VIZIER_WORKSPACE`, `VIZIER_PORT`, `VIZIER_STORAGE`, `VIZIER_OBJECTS`, `VIZIER_ROLE`, `VIZIER_WORKERS`, `VIZIER_WS_IDLE_TIMEOUT`, `VIZIER_JWT_SECRET`, `VIZIER_EXTRA_ARGS`) are translated to CLI flags by `docker-entrypoint.sh`, which then `exec`s the binary so signals propagate.
