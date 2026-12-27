# Quickstart checks (dummyplug)

Agent on the `dummyplug` provider with the Shell addon, `just run`, WebUI open. Use a new temporary folder `$T` and absolute paths. A "slow script" is an `execute_python` request with:

```python
shell_exec(commands='echo run >> $T/runs && sleep 20 && touch $T/done')
'finished it'
```

| # | Do | Expect |
|---|---|---|
| 1 | Send the slow script, then `hello`, then press Send now | Within 3 s `hello` is read in the same turn; the step says it runs in the background; the composer counts one piece of work |
| 2 | Reload | The same |
| 3 | Wait 20 s | One delivery with `finished it`; `$T/done` exists; `$T/runs` has one line |
| 4 | Open the step's raw result in history | It has `note`, and stands before `hello` |
| 5 | Repeat 1, then send `/abort` | The script shows Cancelled; after 25 s there is no new `$T/done` and no delivery; no `sleep` process is left |
| 6 | Send the slow script and press Stop without Send now | It is stopped, and nothing appears in the background |
| 7 | Run the slow script with `detached: true`, then `/abort` | It keeps running and is delivered |
| 8 | Run `ask_sensitive_input(purpose='test')`, send `hello`, press Send now | The dialog closes; the step shows stopped; `hello` is read |
| 9 | As 8, with `ask_question` followed by a slow command | The questions are withdrawn, the command stops, `hello` is read |
| 10 | Run a slow command followed by `ask_sensitive_input`, press Send now during the command | It moves; its delivery says the tool "is not available any more" |
| 11 | Send the slow script, then `hello`, and do not press | `hello` is read when the script ends |

Checks 1, 3 to 10 are automated in `crates/vizier-core/tests/dummyplug_e2e.rs`; 2 and 11 by hand.
