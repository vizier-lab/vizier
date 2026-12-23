# Contract: the driver's tools

Client tools, declared only on requests of an app's conversation. A script calls them as `<category>_<name>`. Refusals are results with `status` and `reason`, not errors.

## Category `app`
`guide`, `read`, `write`, `patch`, `remove`, `manifest`, `migrate`, `details`, `save`, `discard`, `query`, `files`, `promote`, `set_badge`.

Inputs and results are those of spec 072's app tools ([contract](../../072-agent-apps/contracts/app-tools.md)), without functions, schedules and requirements. A locked app is declared only `guide`, `read`, `discard`, `query`, `files`.

## Test runs, category `app`
| Name | Does |
|---|---|
| `test_open` | show the saved or staged version in the open app, over a copy of the data |
| `test_read` | outline of the page with element refs |
| `test_act` | click, type, press keys, scroll |
| `test_wait` | wait for text or settling |
| `test_screenshot` | picture, saved to the conversation's files |
| `test_errors` | console messages, exceptions, failed loads, recorded sends |
| `test_close` | end the run |

Input shapes follow the matching `browser_*` tools. `unavailable` when the app is not on screen or the person stopped the test.

## Category `app_page`
The page tools the current version lists, only while the page is open. At most 32.

## Every call
Carries the app id from the conversation, never from the model. The app must belong to the active account.
