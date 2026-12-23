# Checks

Automated in `app/src-tauri/tests/`: a headless engine with a `dummyplug` agent, a socket that declares the app tools and answers them with the app host. Run with `just app-test`. Run each story once on This computer and once against `just run` as a server account.

The agent is driven with `tools`, a tool name, then the JSON request (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`).

| # | Send in the app's chat | Expect |
|---|---|---|
| 1 | `execute_python` calling `app_write(path="index.html", content=…)`, `app_migrate(...)`, `app_save()` | version 1 on disk; the server has no app data |
| 2 | `app_query(sql="insert …")` then a select | rows returned; page updates |
| 3 | `context` | client context names the app, version and tables |
| 4 | a page tool with the page open, then closed | result, then `unavailable` |
| 5 | `app_test_open`, `app_test_act` on a delete button, `app_test_errors`, `app_test_close` | errors reported; real data unchanged |
| 6 | app tools from an ordinary conversation | not offered |
| 7 | stage a change, lock the app, `app_save` | refused |

Also check by hand: server stopped, the page and data still work; switching accounts hides the apps; a test run is visible, can be stopped and leaves the app on the saved version; removing an account warns, then deletes its folder; a test run cannot act outside the app's frame; a workspace with old apps opens and its conversations load.

Engine: `cargo test --workspace`, clippy at zero in both workspaces, `rg -i 'subapp|apps::' crates` shows only the #82 leftovers.

Elements: a page using every element in both themes against [page-elements.html](page-elements.html); other WebUI screens unchanged; `node --test scripts/ui-kit-reference.test.mjs`.
