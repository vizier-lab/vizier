# Quickstart: verify 080 end to end

## Setup

- **Install**: a fresh `just run` with an empty database, then the same install with agents. Offline: `dummyplug` is the provider, and no key is needed.
- **People**: alice (admin); bob (role with `agents:create`, without `agents:integrations`); carol (Chat on `talos` only).
- **Agents**, for the "with agents" steps: `talos` (alice's, dummyplug), `scout` (alice's, set up to fail: a model the provider does not offer), `bobs` (bob's).
- **Driving a turn**: in a conversation, send `tools`, then a tool name, then its JSON (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`). `ask_question` and the sensitive ask are driven this way to create Waiting items.
- **Runs**: (T) = `cargo test -p vizier-core overview`, `cargo test -p vizier-core --test dummyplug_e2e home`, `cargo test -p vizier-http --test overview`. (W) = `just web-check` (vitest covers the draft, `toInput` and the handoff store). (UI) = `just run`, at 1280 px and 375 px, light and dark, mouse and keyboard.

## 1. First run (Story 1)

| Step | Do | Expect |
|---|---|---|
| (UI) | sign in as alice on an empty install | Home shows step 1, Connect a model; no dots, no Recent |
| (UI) | pick a provider and enter a wrong key | "That key didn't work" with the provider's reason; nothing saved (`GET /providers` unchanged) |
| (UI) | pick dummyplug | step 2 opens Guided page 1 |
| (UI) | finish Guided with a name only | the agent builds with progress shown, then its chat opens; its turn limit is `60m` |
| (UI) | bob on an empty install where a provider exists | step 2 directly |
| (UI) | carol on an empty install | the note saying who can create agents; no setup controls |

## 2. Guided and Custom (Stories 2 and 5)

| Step | Do | Expect |
|---|---|---|
| (UI) | New agent → Guided; set picture, three abilities, dreams | each page keeps its answers moving back and forth |
| (UI) | page 3, turn on "Change its own connections", untick all three | it turns itself off |
| (UI) | as bob | the self-management row and addon abilities are not offered |
| (UI) | Guided → "Custom" | Custom opens with everything Guided had |
| (UI) | Custom: add Brave Search with a key, create | the agent, then the addon; the key is masked afterwards |
| (T) | the create routine with an addon that the server refuses | the agent exists; the addon error is shown; nothing else rolled back |
| (W) | `toInput` of a new draft | `prompt_timeout` is `60m`; `avatar_url` and `profile` are sent |
| (UI) | `/?new=1`, `/agents/new`, `/?new=1&step=models` | the choice, Custom, Guided's matching page |

## 3. Home (Story 3)

| Step | Do | Expect |
|---|---|---|
| (T) | alice: `ask_question` in her web chat with `talos`; a sensitive ask in another; `scout` fails | `GET /overview/waiting` returns three items, newest first |
| (T) | carol: the same call | none of alice's items; no failed agent |
| (T) | `ask_question` in a Telegram chat with `talos` | not in Waiting |
| (UI) | Home as alice | Waiting shows 3 (2 at 375 px) and "+N more" past that |
| (UI) | answer the question in its chat, come back | it is gone without reloading |
| (T) | `GET /overview/recent` with a dream, a scheduled task, a side chat and a subagent run on `talos` | none of them listed; the web conversations are, newest first |
| (UI) | a reply arrives while Home is open | the row shows Working, then moves to the top, bold while unread |
| (UI) | type on Home, attach a file, press Enter | `talos`'s new conversation opens with the message and file sent once |
| (UI) | the same while offline | the message stays in the box |
| (T) | `GET /overview/activity?all=false` with 8 agents | 6 agent rows, no All row; without `all`, today's response |
| (UI) | Home with 1 agent; with 8 | one row of dots; six rows |
| (UI) | reload Home with throttling | greeting and box usable within 1 s, lists after |

## 4. Config (Stories 4 and 6)

| Step | Do | Expect |
|---|---|---|
| (UI) | `/talos/config`: change only the color | the bar says saving doesn't restart; after saving, a running turn continues |
| (UI) | change the model | the bar says it restarts; save; `talos` answers on the new model |
| (UI) | turn on self-management, save | `GET …/integrations/grants` shows it on; no restart |
| (UI) | as someone allowed to edit config but not integrations | the row is read only |
| (UI) | change something, then click Home; then reload | asked both times; Stay keeps the change |
| (UI) | `/talos/config?tab=models` | scrolls to Models |
| (UI) | add an addon from the catalogue; turn it off; remove it | the same as the Addons page |
| (UI) | the Addons page's switches | still apply at once, and Config shows the same state |

## 5. Face panel (Story 7)

| Step | Do | Expect |
|---|---|---|
| (UI) | upload, crop, then switch back to a generated face | saved face shows in the rail and chat without a reload |
| (UI) | Escape, outside press and the close button on the panel | each closes it |
