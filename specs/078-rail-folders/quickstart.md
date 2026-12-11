# Quickstart: verify 078 end to end

## Setup

- **Agents**: `nancy`, `orion`, `vesta`, `kite`, `shen`, offline `dummyplug` agents (no keys), all visible to **alice**. A sixth, `moss`, is visible to **bob** only.
- **People**: alice and bob, both signed in. `just run` with `dev.vizier.yaml` for the UI steps; the desktop app (`just app-dev`) for the apps steps (apps exist only there).
- **Driving the steps**: `HTTP` rows are REST calls as the named person, through the network router and the desktop dispatcher. `{…}` rows are dummyplug §3 requests and their §4 echo (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`), used only to prove an agent inside a folder is the same running agent.
- **Automated runs**: (T) = `cargo test -p vizier-core rail` (storage and service), `cargo test -p vizier-http rail` (handlers), `cd design && npm test -- railDrag`, `cd webui && npm test -- rail`. (UI) = by hand in the browser, both themes.

## 1. The order follows me (Story 1)

| Step | Do | Expect |
|---|---|---|
| (T) | `HTTP GET /auth/users/me/rail` as alice with nothing saved | `{"arrangement": null}` |
| (T) | `HTTP PUT … {"agents":[{"type":"tile","id":"shen"},{"type":"tile","id":"nancy"}]}` as alice | `200`; `agents` is `shen, nancy`; `apps` is `[]` |
| (T) | `HTTP GET` as alice from a second client | the same arrangement |
| (T) | `HTTP GET` as bob | `null`: alice's change is not bob's |
| (T) | as alice `PUT {"apps":[{"type":"tile","id":"notes"}]}` | `agents` still `shen, nancy` (a section left out is kept) |
| (T) | as alice `PUT {}` | `422 rail_empty_update` |
| (T) | delete alice's user; read the table | no row (cascade) |
| (UI) | in browser A drag `shen` above `nancy`; open browser B (or the desktop app) signed in as alice | B shows `shen` first, after a reload |
| (UI) | create an agent `moss2` | its tile is at the end of the agents, nothing else moved |

## 2. Adopting the old browser order (FR-004)

| Step | Do | Expect |
|---|---|---|
| (UI) | with nothing saved, set `localStorage['vizier.rail.order'] = ["kite","orion","app:notes"]`, reload | the rail shows `kite, orion`, then the other agents by name; `GET /auth/users/me/rail` now returns agents `kite, orion` and apps `notes`; the localStorage key is gone |
| (UI) | block `PUT /auth/users/me/rail` (offline), repeat | the key stays; unblock and reload: adopted |
| (UI) | with an arrangement already saved, set the old key again, reload | the saved one wins, the old key is left unread |

## 3. Make a folder (Story 2)

| Step | Do | Expect |
|---|---|---|
| (UI) | press `shen`, move the pointer over the middle of `nancy` | `nancy` is ringed with a `+`; nothing has changed yet. Moving off without letting go changes nothing |
| (UI) | let go | one folder tile in `nancy`'s place showing both faces; no name asked; `GET` shows a folder entry with `["nancy","shen"]` |
| (UI) | hold `shen`'s tile over the gap between two tiles, and over the top quarter of one | a line, no ring; letting go reorders |
| (UI) | drag an agent over an app tile (apps on) | no cue; it settles in the agents section |
| (UI) | start creating an agent and try to drag its busy tile | it does not move |
| (T) | `PUT` with a folder that is empty, one listing a tile twice, an id over 128 characters, and 1001 entries | each `422 rail_invalid` |
| (T) | `PUT` a folder of one tile | `200` |

## 4. Open and use a folder (Story 3)

| Step | Do | Expect |
|---|---|---|
| (UI) | make a folder of `orion`, `vesta`, `kite`; click it | it opens in place; the three are full tiles under a chevron; reload: it is closed |
| (UI) | click `vesta` | the chat opens; `vesta`'s tile carries the marker; close the folder: the marker is on the folder tile |
| {…} | in `vesta`'s chat send `{"tool":"write_memory","arguments":{"title":"inside folder","content":"x"}}` | the reply echoes success (the agent runs as it does outside a folder) |
| (UI) | an unread reply for `kite` | the closed folder's badge shows 1; open it: the badge is on `kite` |
| (UI) | hover the closed folder; right-click `vesta` | tooltip `3 agents`; `vesta`'s menu lists its pages plus "Move out of folder" |
| (UI) | a folder of five agents | the tile shows three faces and `+2` |
| (UI) | change `orion`'s profile color (spec 077) | the mini inside the closed folder changes with it |

## 5. Rearrange (Story 4)

| Step | Do | Expect |
|---|---|---|
| (UI) | drag `shen` onto the folder | it joins, at the end |
| (UI) | in the open folder drag `kite` above `orion` | line, then moved; reload: kept |
| (UI) | drag `kite` out of the container into the list | the container turns dashed, a line shows the place, `kite` lands there |
| (UI) | drag the folder onto `nancy`, and onto another folder | no cue; dropping reorders only |
| (UI) | focus `vesta` in the folder, Alt+↓ | it moves one place down inside the folder and stays focused; the live region says so |
| (UI) | right-click the folder, Ungroup | its tiles are back in the list in order where it was; the agents are untouched and still running |
| (UI) | drag the last tile out of a folder | the folder is gone |
| (UI) | press `Escape` mid drag | nothing moves, nothing saved |

## 6. When things change under it

| Step | Do | Expect |
|---|---|---|
| (UI) | delete `kite` while it is in a folder | it drops out of the folder; an emptied folder disappears; reload: still gone |
| (UI) | stop sharing `moss` with bob while it is in his folder | it leaves his rail and folder; the rest are unchanged |
| (UI) | start the server without apps (a web install) with apps saved in a folder | no apps section; the arrangement of apps is unchanged (`GET`); with apps on again the folder is back |
| (UI) | stop the server, drop a tile, wait | the rail shows the drop at once; then the person is told it could not be saved and the rail returns to the last saved arrangement |
| (UI) | two windows: move a tile in each | the later one wins, no error; reload shows it |
| (UI) | resize to a phone width | the lists show the same order, folders as groups that open and close, no dragging |

## 7. Checks that finish the work

- `cargo clippy --workspace --all-targets` clean (Linux/WSL), `cargo test --workspace`.
- `just web-check` (typecheck, token lint with no new findings, vitest).
- Run the binary (`just run`): the table is created on an existing SQLite database, and on PostgreSQL by the migration; `vizier storage migrate` carries the table over.
- Light and dark, against [mockups/rail-folders.html](mockups/rail-folders.html).
- #82's checklist has an entry for the adoption of `vizier.rail.order`.
