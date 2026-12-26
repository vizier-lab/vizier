# Draft: pull request

Label: `full-ci` (`app/` is built for macOS and Windows).

**Title**: `feat(app): switch the web browser and Companion in the app's settings`

## What changes

The agents' web browser and Companion are features of the desktop app now, not addons of an agent. **Settings › Agent access** has one switch for each, for every agent and account on that computer, and says how far Companion may go. It lists the agents with a saved browser and forgets one at a time. A live voice call can do what the chat can: the browser, Companion, attachments, quotes and the chosen model.

## Release note

> **The web browser and Companion are now on for every agent in the desktop app.** They used to be addons you added to an agent. Turn either off in **Settings › Agent access**. Agents still see only the windows you share, and ask before they click, type or borrow your mouse. If you had limited what Companion may do, the app keeps the lowest limit you had set. Sites your agents are signed in to stay signed in.

## Compatibility: entries for #82

To add to the issue once agreed:

- [ ] The addon kinds `web_browser` and `computer_use` (`crates/vizier-core/src/integrations/kinds/`): they do nothing, and stay for stored agents, agent files and older apps. Remove them with their reserved ids.
- [ ] `APP_FEATURE_KINDS` in `webui/app/lib/integrations.ts`: hides the two kinds, which a server may still list.
- [ ] Companion's first level read from the old addons (`first_level` in `app/src-tauri/src/agent_access.rs`).
- [ ] Spoken sentences without extras: a voice client that doesn't send its tools, notes and model with each sentence (`crates/vizier-http`, live voice frames).

## Checked

- `cargo test --workspace`, `cargo test` in `app/`, the WebUI and design tests, clippy in both workspaces (macOS).
- The page and the island in a browser, against a real server and with a stand-in for the desktop shell: both themes, 390 px, keyboard, a failed save.

## Not checked

- The walk-throughs of `quickstart.md` in the real desktop app: the live call, the switches, saved browsers and their sweep, the tray and the global keys, and the update from the last release.
- That browsing moves the time of an agent's profile folder on macOS, Windows and Linux ("Used today" relies on it).
- The live-provider step of the call.
