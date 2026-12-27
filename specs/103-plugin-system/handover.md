# Handover: plugins and admin policy

State on 2026-12-27, branch `103-plugin-system`, draft pull request open. 56 of 135 tasks in [tasks.md](tasks.md) are done (57 with the draft pull request, T005). Everything goes into this one pull request.

Delete this file before merging.

## Where it stands

| Phase | State |
|---|---|
| 1 to 4: setup, policy for addons and MCP servers | Done |
| 5: install a plugin that adds tools | Done, except T031: the tables `plugin_hook_order`, `plugin_event` and `plugin_day`, added with the phases that use them |
| 6: what a plugin needs | Done |
| 7: update, go back, turn off, remove, command line | Done |
| 8: writing plugins | Next. `examples/plugins/server` exists; no test installs it, and there is no guide |
| 9 to 11: hooks, changing hooks, tools and models | Not started. The manifest reads hooks and the review shows them; nothing runs them |
| 12: plugins that need plugins | The review shows them, turning off and version conflicts respect them; no installing together, no starting order |
| 13: WebUI looks, pages, widgets, overlays, actions | Not started, apart from the manifest |
| 14: channels | Not started, apart from the manifest |
| 15: polish | Not started |

**A plugin with a guard can be installed today, but its guard does nothing.** The pull request must not merge before phase 9.

## Do first

The full checks were not run after the last merge of master. Run them before writing new code:

```sh
cargo test --workspace --no-fail-fast
cargo clippy --workspace --all-targets          # must be at zero warnings
cd app/src-tauri && cargo clippy --all-targets  # its own workspace, not built since the changes
just web-check
cd design && npx vitest run && npm run typecheck
cargo test -p vizier-core --no-default-features --features addon-docker   # one flag alone, as CI does
```

What did run:

- Before the merge: `plugins_e2e`, the `plugins::` and `encryption::` unit tests of `vizier-core`, and `crates/vizier/tests/plugin_command.rs`. All passed.
- After the merge: the WebUI's type check and its tests, `scripts/*.test.mjs`, and the agent-state check. One WebUI test, `app/viewer/main.test.tsx`, failed while Rust was compiling and passed when run alone. Most likely it was slow; look again if it comes back.
- Not since the plugin work began: the full `vizier-core` and `vizier-http` suites, `dummyplug_e2e`, PostgreSQL, the desktop app, single-feature builds, the design tests.
- No Rust test ran on the merged code.

## Then

Go on with phase 8 (T059): linked folders. `PluginSource::Link` is accepted and run in place, but nothing watches for changes, and `vizier plugin install` has no `--link` yet. After that, phase 9 is the one that matters most.

## Where things are

`docs/feature-map.md` has the entry points. In `crates/vizier-core/src/plugins/`:

- `manifest.rs`, `package.rs`, `fetch.rs`, `review.rs`, `requirements.rs`: reading a package. Nothing here runs anything of it, except `requirements::check`, which is for after the approval.
- `install.rs`: the steps of an install, as states in storage. `build.rs`: building.
- `host.rs`: keeps what runs in line with storage. `Running.inbound` is `Nothing` for now: requests from a plugin to Vizier are refused until phase 11.
- `kind.rs`: a plugin as an addon. `test_plugin.rs`: the plugin used in tests, which is the test binary itself.

For the hooks: `RouterBridge::dispatch_to` in `agents/tools/python/bridge.rs` is the one place nested tool calls go through. `ToolContext` is built in several places without defaults.

## Where the code differs from the design documents

Still to be written into the contracts and `data-model.md`:

- No `plugin_need` table; needs are read from the manifests. Extra columns: `restarted_at`, `is_update`, `commit_id`, `chosen`, `review`, `node`, `approved_by`.
- No `/check-update` route: an install is started with `update` and ends as `up_to_date` or in review. There is also `GET /plugins/installs`.
- A source kind `upload`, for a file sent through `/files/upload`.
- Going back does not ask for confirmation. Turning off and removing do; the token is `data.confirm`. This lives in `service/plugins.rs`, not in a `confirm.rs`.
- Extra manifest keys `tools.scripts`, `hooks.thoughts` and `hooks.with_sources`; reserved ids `install, installs, hooks, webui, widgets, brand`.
- `PluginRow`, `PluginReview`, `RequirementRow` and `PluginDifferences` became `PluginFact`, `EntryRow` and the screen's own `Review`. There is no `stores/plugins.ts`; a polling hook does it.
- `vizier plugin install` also takes `--secret`; `off` and `remove` take `--yes`.

## Good to know

- An integration's settings stay readable after its plugin is removed or changes which fields are secret (`encryption/fields.rs`, `decrypt_found_settings`).
- After an API change: regenerate the proto files (see CLAUDE.md). For the API lock, first restore it from `origin/master`, then run `just api-lock`; otherwise it takes this branch's own unreleased version for a released one.
- A new REST route also needs a vector in `crates/vizier-http/tests/conformance/groups/`, a gRPC handler, and an entry in `GUARDED_OPERATIONS`.
- `cargo build -p vizier` builds the WebUI too, so every route named in `routes.ts` has to exist first.
- The build cache grows by tens of GB. `target/debug/incremental` can be deleted when nothing is compiling.
