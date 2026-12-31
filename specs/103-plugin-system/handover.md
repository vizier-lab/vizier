# Handover: plugins and admin policy

State on 2027-01-01, branch `103-plugin-system`, draft pull request #292. 72 of 135 tasks in [tasks.md](tasks.md) are done. Everything goes into this one pull request.

Delete this file before merging.

## Where it stands

| Phase | State |
|---|---|
| 1 to 4: setup, policy for addons and MCP servers | Done |
| 5 to 7: install, what a plugin needs, update, go back, turn off, remove, command line | Done, except T031: the table `plugin_day`, added with the phase that uses it |
| 8: writing plugins | Linked folders, script tools and the examples `server` and `words` are done. Open: recent failures on the plugin's page (T061), the guide (T063), `docs/architecture/plugins.md` and the feature map (T064) |
| 9: hooks that guard | **The engine is done and holds end to end.** Open: routes for events and order (T074), design components (T078), hooks page, activity, and denied calls and messages in the chat (T079) |
| 10: hooks that change | The gate already changes things, in order and before the guards. Open: T080 to T086, among them `unchanged_by_plugins`, `tells_agent`, and showing what was changed |
| 11: hooks that use tools and models | Not started. `Running.inbound` still refuses requests from a plugin |
| 12: plugins that need plugins | The review shows them, turning off and version conflicts respect them; no installing together, no starting order |
| 13: WebUI looks, pages, widgets, overlays, actions | Not started, apart from the manifest |
| 14: channels | Not started, apart from the manifest |
| 15: polish | Not started |

## Next

1. The full checks below.
2. T074. Storage is there: `hook_order`, `set_hook_order`, `plugin_events`. Missing are service functions in `service/plugins.rs` and the routes `GET /plugins/{id}/events?before=` and `GET`, `PUT /plugins/hooks`, with REST, gRPC, proto, `GUARDED_OPERATIONS`, API lock, conformance vectors and WebUI types.
3. T078 and T079, then phase 10.

## Checks

Passed on this code:

- all Rust tests of the root workspace, with `vizier-core` under `--all-features` on macOS
- `cargo clippy --workspace --all-targets` at zero warnings
- the WebUI's type check and its 2,640 tests, `scripts/*.test.mjs`, and the agent-state and hook-gate checks

Not run since the plugin work began. Run these next time:

```sh
cd app/src-tauri && cargo clippy --all-targets   # its own workspace, never built with the changes
cd webui && npm run lint:tokens
cd design && npx vitest run && npm run typecheck
cargo test -p vizier-core --no-default-features --features addon-docker   # each flag alone, as CI does
cargo test -p vizier --no-default-features --features role-worker         # each role alone
```

Migration `0039_plugin.sql` and the plugin storage have not been checked against a real PostgreSQL either.

`plugin_command` failed once during a full run on a busy machine and has passed each time since. If it comes back, look at how long it waits for the server.

## How the hooks work

In `crates/vizier-core/src/plugins/`:

- `hooks.rs`: the `Gate`. Changing hooks first, then guards. A guard that changes something sends it round the guards once more; a second change denies. `Gate::default()` is closed and denies everything.
- `asks.rs`: the only place that makes a gate. It adds the guards of a required plugin that is off, broken or not installed on this node as guards that can't be asked, so work stops.
- `masks.rs`: secrets go to a plugin as `⟦secret:1⟧` and come back as they were.
- `ToolContext.gate` is a required field, so a new kind of work has to say where its gate comes from.

The gate is taken with the tools: `build_integrations` in `agents/agent/mod.rs`. Messages are judged in `process.rs::handle_request`, before recall, routing and the title. Tool calls are judged in the two loops of `agents/agent/mod.rs` and in `through_the_gate` in `agents/tools/python/bridge.rs`.

`a_required_guard_is_asked_about_every_kind_of_work…` in `tests/plugins_e2e.rs` does all 16 kinds of work, with the guard up and then broken down. `scripts/103-hook-gate-check.sh` pins the places that dispatch a tool, and runs in the `policy` job.

## Found on the way

- **A title was written from a message no guard had judged**, so a denied message still reached a model. Titles now wait until the message has passed. Found by the test above.
- **A script could hang for good** when it called a tool while its move to the background failed. This was in master too. Fixed in `bridge.rs`: a cancel now ends that wait.

## Good to know

- A required guard is in force from the next start of work. An agent's *own* new connection reaches a running agent by an event a few milliseconds later, as all connections do, so a turn started in that moment may not have its guard yet.
- Turning a required plugin off lifts its policy, once an administrator confirms.
- A guard also judges the report of `execute_python`, which repeats the inputs of the calls inside it. Denying one input therefore usually denies the report too.
- When an overheard message (`SilentRead`) is denied, nobody is told, since nobody asked.
- Tests that use local embeddings download a 90 MB model each. Set `HF_HOME` to one folder to share it.
- `export CARGO_PROFILE_DEV_DEBUG=line-tables-only` keeps the build cache small; use it always or never, since changing it rebuilds everything.
- After an API change: regenerate the proto files (see CLAUDE.md). For the API lock, first restore it from `origin/master`, then run `just api-lock`.
- A new REST route also needs a vector in `crates/vizier-http/tests/conformance/groups/`, a gRPC handler, and an entry in `GUARDED_OPERATIONS`.
- `cargo build -p vizier` builds the WebUI too, so every route named in `routes.ts` has to exist first.
- An integration's settings stay readable after its plugin is removed or changes which fields are secret (`encryption/fields.rs`, `decrypt_found_settings`).

## Where the code differs from the design documents

Still to be written into the contracts and `data-model.md`:

- No `plugin_need` table; needs are read from the manifests. Extra columns: `restarted_at`, `is_update`, `commit_id`, `chosen`, `review`, `node`, `approved_by`.
- No `/check-update` route: an install is started with `update` and ends as `up_to_date` or in review. There is also `GET /plugins/installs`.
- A source kind `upload`, for a file sent through `/files/upload`.
- Going back does not ask for confirmation. Turning off and removing do; the token is `data.confirm`. This lives in `service/plugins.rs`, not in a `confirm.rs`.
- Extra manifest keys `tools.scripts`, `hooks.thoughts` and `hooks.with_sources`; reserved ids `install, installs, hooks, webui, widgets, brand`. Script tools and hooks reserve the input key `settings`.
- `PluginRow`, `PluginReview`, `RequirementRow` and `PluginDifferences` became `PluginFact`, `EntryRow` and the screen's own `Review`. There is no `stores/plugins.ts`; a polling hook does it.
- `vizier plugin install` also takes `--secret`; `off` and `remove` take `--yes`.
- A linked plugin uses its manifest as it is now, and Vizier doesn't build it.
- A reply has a third kind, `thought`, for hooks that ask for thoughts.
- Answers to questions and events from a page are judged as their whole text. A change drops the data that came with them.
- `files[].id` of a message is its position ("1", "2", …). Pictures a tool returns aren't shown to hooks, but go when the call is denied.
- An event that a guard denies isn't shown to the triage model. It goes on as important and untriaged, so that the agent's own run judges it. On a node that runs no plugins this happens to every event of a guarded agent.
- `meta.agent` has no `name`.
