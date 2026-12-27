# Quickstart: checking fewer rounds

Run `just install` first. Dependencies are not installed in this worktree.

## 1. Baseline

**Uses a live model.** Do this on today's build, before any change, and again after steps 5 and 6 of the plan, with the same model.

| Task | Where |
|---|---|
| A. Fill in five fields and save | a small HTML form in the browser |
| B. Fill in a 4 × 3 table | a spreadsheet |
| C. Open a dialog, change two options, confirm | any native program |
| D. Open a menu, go to a page, change a setting, go back | System Settings or similar |

Run each three times in a new chat, with click and type and borrowing allowed. Keep the exact prompts, model and results in `measurements.md` in this folder. For each run note:

- **rounds**: `ToolCall` entries of the turn, counted once per model answer;
- **screen calls and failures**: `ClientToolCall` entries of the category `computer`, and their outcomes in `client_tool_call`;
- **time**: first to last entry of the turn, less the time questions were open.

Read counts, times and error codes only, never the text of windows. Also list the codes of failed `look` calls.

## 2. Automated

```sh
cargo test --manifest-path app/Cargo.toml companion
cargo test -p vizier-core custom_tools
cargo test -p vizier-grpc --test proto_in_sync
just web-check
```

## 3. With a dummyplug agent

Automated in `app/src-tauri/tests/companion.rs`, against the made-up desktop, on this computer and through a server account. Send `tools`, then `execute_python`, then the request.

| Script | Expect |
|---|---|
| `computer_do` with three steps, no look first | one control question, all three done, `changes` in the reply |
| a second step naming nothing | an error with the step done, the step that stopped and those not run |
| two controls of the same name | `ambiguous` with both refs; nothing pressed |
| last step presses "Delete rows", declined | asked once; earlier steps stay done |
| `computer_act` with `do='click'` | pressed |
| a control that ignores background actions, borrowing allowed | done, `borrowed: true`, no new question |
| the same, borrowing not allowed | `cannot_act`; no question |
| "Send now" while a step's question is open | question gone, nothing done, the next call works |
| "Send now" in the middle of a list, then `computer_look` | no further step ran; the look has `cut_off` with the steps done and not run, and a second look has not |

Functions: save one that calls `computer_do` in the Companion chat. Then list functions over the API (`lent_tools` has it, `needs_attention` is null), save an edit as a person (accepted), and call it in an ordinary chat (the "only in some conversations" message).

## 4. By hand, on real windows

- macOS: tasks A to D. Press Stop, then in another run "Send now", in the middle of a list: nothing more happens on screen.
- Windows: `cargo test --manifest-path app/Cargo.toml --test companion_windows -- --ignored`, and one dialog that opens as a window of its own.
- A password field on the page: its value is never in `changes`.
