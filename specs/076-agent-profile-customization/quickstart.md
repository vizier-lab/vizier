# Quickstart: verify 076 end to end

## Setup

- **Agent**: `Research`, an offline `dummyplug` agent (no keys) owned by **alice**, with no profile set.
- **People**: alice (owner); bob (shared with the Full preset); carol (an `agents:manage_all` role); dave (no share).
- **Driving the steps**: `{…}` is a dummyplug request and its reply the echo (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`). `HTTP` rows are REST calls as the named person, through both the network router and the desktop dispatcher.
- **Automated runs**: (T) = `cargo test -p vizier-core profile` and `cargo test -p vizier-core --test dummyplug_e2e profile`, `cargo test -p vizier-http --test agent_profile` and `--test conformance` with re-recorded baselines. (W) = `just web-check`. (UI) = `just run` with `dev.vizier.yaml` in the built-in browser, or `just app-dev`; checked at 1280 px and 375 px, in the default theme and Catppuccin, light and dark.

## 1. An existing agent is unchanged (Story 4)

| Step | Do | Expect |
|---|---|---|
| (T) | store `Research` with no `profile`; `HTTP GET /agents/research` as alice | no `profile` field; `avatar_url` as stored |
| (W) | cells of fixed ids (`research`, `nancy`, `shen`, `ledger`) | identical to the values pinned before this change |
| (UI) | open the rail, the switcher, a chat | ink dots on the page background, same pattern as before |

## 2. Change a profile without interrupting a turn (Story 1)

| Step | Do | Expect |
|---|---|---|
| (T) | `{tools}` then start a long tool call (`sleep`) on `Research` | the turn is running |
| (T) | `HTTP PUT /agents/research/profile` as alice `{"style":"ring","color":"blue","seed":"k3f9zq","avatar_url":""}` | `200`, body echoes the profile |
| (T) | wait for the turn | it finishes with its normal reply; the agent was not restarted (health unchanged, no restart command published) |
| (T) | `HTTP GET /agents/research` as alice | `profile = {style: ring, color: blue, seed: k3f9zq}` |
| (T) | `PUT /agents/research` (the form's save) with an ordinary body that has no `profile` and no `avatar_url` | `200`; then `GET` shows the same `profile` and the same picture as before the save |

## 3. Who may change it (FR-024)

| Step | Do | Expect |
|---|---|---|
| (T) | `PUT …/profile` as bob (Full share) | `403` |
| (T) | `PUT …/profile` as dave (no share) | `403` (Access denied) |
| (T) | `PUT …/profile` as carol (`agents:manage_all`) | `200` |
| (T) | `GET /agents/research` as bob | bob sees alice's profile |

## 4. Refusals

| Step | Do | Expect |
|---|---|---|
| (T) | `PUT …/profile` `{"style":"marble"}` | `400`, nothing stored |
| (T) | `PUT …/profile` `{"color":"teal"}` | `400` |
| (T) | `PUT …/profile` `{"seed":"   "}` and a 65-character seed | `400` each |
| (T) | `PUT …/profile` `{}` | `200`; the profile is cleared (all defaults) |

## 5. Creation (Story 3)

| Step | Do | Expect |
|---|---|---|
| (T) | `POST /agents` with `"profile":{"style":"bauhaus","color":"green"}` | created; `GET` shows that profile |
| (T) | `POST /agents` with no profile | created; no `profile` field |
| (UI) | open New agent | Sigil selected, a color already chosen, Preview shows it |
| (UI) | type a name | the Agent ID follows it and the face in Preview changes with it |
| (UI) | press Reroll, then type | the face no longer changes with the id; "use agent ID" brings it back |
| (UI) | Continue to Review, Create | Review shows the profile (for example "Green sigil"); the new agent appears in the rail with exactly that face |
| (UI) | open New agent, Cancel, open again | a fresh random color; nothing was saved |
| (UI) | at 375 px | the Profile card shows the face itself |

## 6. Config (Stories 1, 2, 4)

| Step | Do | Expect |
|---|---|---|
| (UI) | Config › Identity: pick Blue | the face on the card changes; "Unsaved changes" shows and Save changes enables; the rail and chat are unchanged until it is saved |
| (UI) | press Save changes (no confirmation, the line under the face says nothing restarts) | "Saved"; the rail and the chat header change; a running turn carries on |
| (UI) | edit Description, then pick Magenta, then Save changes | the confirmation says the agent is rebuilt; after it both are saved |
| (UI) | Reroll three times; reload | each shows a different pattern; the last one persists across reload |
| (UI) | "use agent ID" | the original pattern returns |
| (UI) | choose Picture, upload, then another style | the picture is shown while chosen, Color and Reroll are dimmed; choosing a style brings the generated face back |
| (UI) | make `PUT …/profile` fail (stop the server), pick a color | the face returns to the saved one and a toast says it was not saved |
| (UI) | sign in as bob | Config shows no profile controls; the face is alice's choice |

## 7. Theme and size (Stories 5, 6)

| Step | Do | Expect |
|---|---|---|
| (W) | for every preset, light and dark, all eight slots | dots reach 3:1 against the slot (SC-004) |
| (UI) | give an agent Yellow; cycle themes and light/dark | each theme's yellow; dots visible in all |
| (UI) | a live agent, every color, 14 px to 86 px | the live signal is findable |
| (UI) | reduced motion on, change a style | no animation |
| (UI) | keyboard only | styles and colors are one tab stop each, arrow keys move, each option has a name |
