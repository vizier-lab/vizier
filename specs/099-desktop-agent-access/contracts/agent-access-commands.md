# Contract: the app's commands

Called through `webui/app/api/transport/` only. All refuse any window but the main one and the island.

| Command | Takes | Gives |
|---|---|---|
| `agent_access_get` | | `{ browser, companion, level }`; `level` is `null` while it can't be decided |
| `agent_access_set` | any of `{ browser?, companion?, level? }` | the whole record, after it took effect |
| `agent_access_open_settings` | | nothing; puts the island away and brings the main window forward on the page |
| `browser_saved` | | `[{ agent_id, last_used }]`, newest first; `last_used` is Unix milliseconds |
| `browser_forget_signins` | `agent_id` | unchanged |

**Event** `agent-access://changed`, to both windows, with the record.

`agent_access_set` answers after the browsers have closed or the session has ended, so when the switch has moved the use is over. The settings are saved first: if closing fails, the feature is still off.

## Refusals while off

| Call | Answer |
|---|---|
| `browser_call` | `{ "error": "not_allowed: the person turned the web browser off in this app" }` |
| `companion_begin` | `false` |
| `companion_message` | `null`, and the session ends |

`browser_call` checks when a call starts and again before each input. The level is checked where `Allowed` is checked today.

## The page's store

`useAgentAccess`: `{ ready, browser, companion, level }`, filled at start and by the event. Both are `false` until `ready`. Its users: what `browser` and `computer_request` tools are offered on, the island's off state, the settings page, remote mode's list of what it lends.
