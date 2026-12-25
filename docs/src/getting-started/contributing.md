# Building from Source

Vizier is one Rust binary that embeds its WebUI. The WebUI and the component library it is built from live in this repository; the website and the test model are git submodules:

| Path | Repository | What it is |
|------|------------|------------|
| `webui/` | (this repository) | The WebUI (React Router, built to `webui/build/client/`) |
| `design/` | (this repository) | The component library and its Storybook catalogue |
| `landing/` | `vizier-lab/landing` (submodule) | The website: landing page, blog and docs (Astro + Starlight) |
| `dummyplug/` | `vizier-lab/dummyplug` (submodule) | The offline test model server |
| `legacy/` | (this repository) | The previous WebUI, kept for reference. It is never built, served or packaged |

## First build

```sh
git clone --recurse-submodules https://github.com/vizier-lab/vizier.git
cd vizier
just install     # submodules, npm install in design/, webui/ and landing/, cargo fetch
just run         # builds the WebUI, then runs vizier with dev.vizier.yaml
just landing     # the website on http://localhost:4321 (docs + design from this checkout)
```

If you cloned without `--recurse-submodules`, run `git submodule update --init --recursive`. A `cargo build` with no `webui/node_modules/` and no pre-built `webui/build/client/` stops with a message saying so.

## Developing the desktop app on Windows

Only the desktop app (`app/`) is supported on Windows; the server is Linux, macOS and Docker. The `just` recipes `install-app`, `app-dev`, `app-build` and `app-test` run from PowerShell, no WSL needed. They need [just](https://github.com/casey/just) 1.38 or newer (the `[working-directory]` recipe attribute).

Install the system prerequisites once. `just` does not install or check them:

```powershell
# C++ compiler and Windows SDK (Rust's MSVC target needs them); may show an admin prompt
winget install --id Microsoft.VisualStudio.2022.BuildTools --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install --id Kitware.CMake      # builds whisper.cpp and Chromium's wrapper library
winget install --id Ninja-build.Ninja  # the generator Chromium's wrapper is built with
winget install --id LLVM.LLVM          # libclang, for bindgen
[Environment]::SetEnvironmentVariable('LIBCLANG_PATH', 'C:\Program Files\LLVM\bin', 'User')
winget install --id Rustlang.Rustup    # then: rustup default stable-x86_64-pc-windows-msvc
winget install --id OpenJS.NodeJS      # Node 22 or newer
winget install --id Casey.Just
```

Open a new terminal afterwards so `PATH` and `LIBCLANG_PATH` are picked up. The app brings its own Chromium, so no WebView2 runtime is needed. Build from a *Developer PowerShell for VS 2022*, where Ninja finds the compiler.

```powershell
git clone --recurse-submodules https://github.com/vizier-lab/vizier.git
cd vizier
just install-app   # tauri-cli, cargo fetch, npm ci in design/ and webui/
just app-dev       # the app in a window with hot reload
just app-build     # the installer: app\target\release\bundle\nsis\Vizier_<version>_x64-setup.exe
just app-test
```

Troubleshooting: `could not find libclang` means `LIBCLANG_PATH` is unset in this terminal; a path-too-long error means `git config --global core.longpaths true` is needed; the first build compiles a large dependency tree and takes a while. If Windows blocks the build scripts (error 4551, "An Application Control policy has blocked this file"), Smart App Control is on: turn it off in Windows Security → App & browser control.

`just app-dev` builds in debug mode, which keeps a console window; `just app-build` is a release build, linked as a GUI program, so it opens none (`app/src-tauri/src/main.rs`). A release app therefore has no console to hand down, and every child the engine starts — the workspace shell's PowerShell, `git`, MCP servers, the timeout `taskkill` — sets `CREATE_NO_WINDOW` through `crates/vizier-core/src/process.rs`. A new spawn must do the same, or it flashes a window over the app.

## Workspace layout

The Rust code is a Cargo workspace of four crates under `crates/`. A bare `cargo build` or
`cargo run` builds the server, because `crates/vizier` is the workspace's default member.

| Crate | What it is | Put here |
|-------|------------|----------|
| `vizier-derive` | Derive macros | A new derive |
| `vizier-core` | The agent engine as a library: agents, tools, memory, storage, providers, scheduler, `VizierRuntime`. It has no web framework, command-line or terminal-UI dependency | A new tool, provider, storage backend, integration kind or channel reader |
| `vizier-http` | The REST/WebSocket server, authentication, OpenAPI and the embedded WebUI | A new route or payload |
| `vizier-fleet` | The Fleet roles (`gateway-http`, `gateway-grpc`, `worker`, `channels`, `control`): one piece of the server that can run on its own node. Experimental: the roles are skeletons built on the bus contract in `vizier-schema` and do not run on their own yet. See [Fleet](../fleet/bus-contract.md) | Role logic: leader election, placement, leases, role wiring |
| `vizier` | The command-line binary: `run`, `shutdown`, `onboard`, `skill`, `agent`, config-file resolution, logging | A new CLI flag or subcommand |

Dependencies point one way: `vizier` → `vizier-http`, `vizier-fleet` → `vizier-core` → `vizier-derive`. The
`policy` CI job fails when a crate declares a dependency that belongs to a layer above it, and when one
Fleet role reaches into another's module.

`vizier-core` runs without the optional parts of the server. Its feature flags (`channel-discord`,
`channel-telegram`, `provider-media`, `addon-docker`, `addon-documents`, `utoipa`, `telemetry`; `full` turns them all on, see [Build Flavours](../configuration/build-flavours.md))
are off by default, so an app that embeds the engine pays for what it uses. The binary has its own
`role-*` flags (one per Fleet role; `role-all` is the default), so
`cargo test -p vizier --no-default-features --features role-worker` builds and tests it alone. Its stable API is
`VizierRuntime` with the config, schema, auth and transport types; the other modules are visible
only because `vizier-http` and `vizier` need them, and are not part of the API. To try the engine
without the server, run `cargo run -p vizier-core --example headless -- --workspace /tmp/ws` with
the `dummyplug` test model running (`cd dummyplug && npm start`).

The desktop app (`app/`, its own Cargo workspace) is distributed through GitHub Releases only; it is not a crate on crates.io. See [Install the Desktop App](../app/installation.md).

For quick iteration, run matching tests in one crate with
`just test-focus vizier-http dummyplug_provider_tests`. Run the full checks below before a PR.

Check your change the way CI does:

```sh
cargo clippy --workspace --all-targets
cargo test --workspace
cargo test -p vizier-core --no-default-features   # the engine alone
```

Clippy is kept at zero warnings, advisory groups included: fix the ones your change introduces.

If you added, changed or removed a REST operation or payload type, regenerate the gRPC proto and
commit it, `field-numbers.lock` included, in the same change:

```sh
UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync
```

A new operation also needs its handler in `crates/vizier-grpc/src/services/`.

## Working on the website

Docs are authored in `docs/src/`, next to the code. `SUMMARY.md` is the sidebar: pages for the server edition, the desktop app edition and the experimental features sit in their own groups, and a page that applies to one edition says so in a note at its top. Screenshots are PNGs in `docs/src/images/`, referenced as `![alt](../images/name.png)`; take them from the WebUI in its dark theme at about 1360×840. The website syncs all of it at
build time; `just landing` starts it on http://localhost:4321. Blog posts live
in `landing/src/content/blog/`. The site is deployed to www.vizier.rs from the
[`landing`](https://github.com/vizier-lab/landing) repository, and a vizier
release dispatches a deploy with the release tag.

The design system's Storybook catalogue is published with the same site, at
[www.vizier.rs/design](https://www.vizier.rs/design). A push to vizier master
that touches `design/` dispatches a landing deploy, which builds the catalogue
from vizier's `design/` at that ref.

## Working on the WebUI

```sh
just run                    # vizier on :9999
cd webui && npm run dev     # the WebUI on http://localhost:5173, proxying /api to :9999
```

A change that needs a new or changed component is made in `design/` first (with a story), then used in `webui/`. Both are folders of this repository, so the component, the screen and any server change go in one branch and one pull request. `just web-check` runs what the CI `web` job runs.

## Testing without a model: dummyplug

`dummyplug` is a local Node.js OpenAI-compatible chat server for exercising agents, channels, sessions and tools without a live model. Start it with `just dummyplug` (requires Node.js 22), then set an agent's provider to `dummyplug` (shown as **dummyplug (testing)**) and any model name. Its default URL is `http://127.0.0.1:9998/v1`; override it with `DUMMYPLUG_URL` or save a `base_url` through Settings → Providers. It is optional: Vizier and other providers work when the server is stopped, while dummyplug turns report a connection error.

The separate server reads the latest user message and replies by these rules, first match wins:

| Send | Reply |
|------|-------|
| `tools` (any case) | A list of every tool available to the agent, including MCP tools (named `<server>_<tool>`) |
| An exact tool name, e.g. `memory_write` | The tool's description, its required/optional arguments, and a sample request in a `json` code block |
| `{"tool": "<name>", "arguments": { ... }}` (optionally fenced) | Runs the tool through the normal tool path (hooks, history, UI), then replies with a **Tool result** (`<name>`) block holding its output. Malformed JSON or an unknown tool gets an error reply and runs nothing. |
| Anything else | 1–3 paragraphs of random lorem ipsum |

Example:

````text
> memory_read
**`memory_read`** — read one whole memory by `(bundle, path)`

```json
{
  "tool": "memory_read",
  "arguments": { "bundle": "core", "path": "soul" }
}
```

> {"tool": "memory_read", "arguments": {"bundle": "core", "path": "soul"}}
**Tool result** (`memory_read`):
"# Core\n\n## Operating Framework ..."
````

Scheduled tasks, dream cycles and other non-interactive prompts fall into the last rule, so they complete normally. Token usage is always reported as zero.

## Test fixtures

Sample files that tests read (for now the Office addon's Word and Excel files) live in a dedicated folder at the repository root, `fixtures/<feature>/`, with a `README.md` saying what each file is and, when a script writes them, how to run it. Commit them: tests compile them in, so a missing file fails the build instead of skipping a test. See `fixtures/office/` and [the Office addon](../configuration/office-addon.md).

## Releasing

Releases are dispatched from the **Release, Build & Publish** workflow with a
version (`0.13.3`, `0.14.0-rc.1`). It bumps the workspace version, refreshes the
model catalogue, regenerates `CHANGELOG.md`, commits the bump to `master` and tags
it, then builds the binaries, publishes to crates.io and the container registries,
and dispatches the website deploy. `dry_run: true` runs everything except the push,
the tag, the GitHub release and the publishes.

`master` requires a pull request, so the bump commit is pushed with a token that may
bypass the ruleset. The built-in Actions app cannot be a bypass actor on a
repository ruleset ("Actor GitHub Actions integration must be part of the ruleset
source or owner organization"), so the job reads `RELEASE_TOKEN`: a fine-grained
token owned by a person on the ruleset's bypass list, with **Contents: read and
write** on this repository. Create one under Settings › Developer settings ›
Personal access tokens › Fine-grained tokens, then store it:

```sh
gh secret set RELEASE_TOKEN --repo vizier-lab/vizier
```

Without it the workflow falls back to `GITHUB_TOKEN` and the push to `master` is
rejected with GH013. A failed run deletes its tag and GitHub release, so dispatching
again with the same version is safe.

