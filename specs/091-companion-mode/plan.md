# Implementation Plan: Companion mode

**Branch**: `091-companion-mode` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

## Summary

A second window of the desktop app, the island, shows the same WebUI chat at the top of the screen and offers the agent `computer_*` client tools for what the person shares. A new module in the app crate, `companion/`, holds the session, enforces the rules and reaches the system through one trait with an implementation for Windows, macOS and Linux. The agent acts on named controls through the accessibility interfaces, which leaves the person's mouse and keyboard alone. Where a program does not allow that, it may borrow them, with a permission asked once per session. The engine gains only the Computer connection. Decisions: [research.md](research.md).

## Technical Context

**Language/Version**: Rust (edition as the workspaces set), TypeScript/React 19

**Primary Dependencies**: Tauri 3 alpha with CEF. New, in the app crate only and per system: `uiautomation`, `xcap`, `objc2-application-services`, `atspi`, `x11rb`, `ashpd`, `pipewire`, `tauri-plugin-global-shortcut` ([research R2](research.md))

**Storage**: none new. The session is in memory, the shortcut is in `desktop.json`, pictures go to the conversation's files

**Testing**: `cargo test` in both workspaces, `just app-test`, `just web-check`; end to end with a `dummyplug` agent and by hand per system ([quickstart.md](quickstart.md))

**Target Platform**: the desktop app on Windows, macOS 12 and later, and Linux (X11 and Wayland)

**Project Type**: desktop app over an engine library

**Performance Goals**: island ready within 1 s of the shortcut (SC-002); nothing done more than 0.5 s after Stop (SC-005)

**Constraints**: simulated input only through `borrow`, with its own permission; rules enforced in Rust, not in the page; no engine code beyond the connection; the same behaviour on every system except where the system prevents it

**Scale/Scope**: one session, 400 controls per read, 7 tools, 3 systems

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean by default | Pass, with the new dependencies justified below. No second chat, no stored approvals |
| II. Trait-based extensibility | Pass: one `Desktop` trait with three real implementations; the connection is one `IntegrationKind` |
| III. Self-contained | Pass: nothing external, nothing downloaded |
| IV. Portability | Pass: all system code is behind the trait in `companion/platform/`. The server and its `Cross.toml` targets are untouched. The Linux app build needs `libpipewire-0.3-dev` and `libclang-dev`: added to `install-app`, the README and both workflows in the same change |
| V. Errors and logging | Pass: `Fail` codes as the browser has; `tracing` without screen content |
| Design before UI code | **Open**: the main states are approved. Not drawn yet: the request to borrow the mouse and keyboard and the notice while it lasts, permission requests, "not possible on this system", server needs an update, an unavailable shortcut |
| End to end with dummyplug | Pass: scripted in quickstart.md |
| Zero clippy warnings, both workspaces | Required at each phase, on Windows here and through CI for macOS and Linux |

Re-checked after design: unchanged.

## Project Structure

```text
app/src-tauri/src/companion/      new
  mod.rs session.rs               the session and its states
  rules.rs                        what may be done, and what is asked first
  outline.rs                      controls, refs, passwords left out
  tools.rs commands.rs            the tools' shapes; the windows' commands
  overlay.rs                      outlines, marks and the agent's cursor
  window.rs shortcut.rs           the island's window; shortcut and tray
  platform/{mod,windows,macos,x11,wayland,atspi,fake}.rs
app/src-tauri/capabilities/companion.json
app/src-tauri/src/{shell,settings}.rs
crates/vizier-core/src/integrations/kinds/computer_use.rs
webui/app/routes/companion.tsx
webui/app/screens/companion/      the island: choosing, ready, working, questions
webui/app/lib/clientTools/computer.tsx
webui/app/stores/companion.ts     header button, request card, banner
design/src/components/Island/     with stories
docs/src/app/companion.md, docs/architecture/companion.md, docs/feature-map.md
```

## Phases

Each ends in a working state with tests passing. Phases 1 to 5 end with a commit the maintainer can build and check on macOS and Linux; the next phase does not wait for that, but fixes from it come first.

0. **Prove the risky parts, and mock up the rest.** On Windows: the island stays on top, off the taskbar, and comes back without taking focus; the small overlay windows let clicks through; ten everyday programs are measured for reading and acting; a borrowed step stops when the person moves the mouse or types, and puts everything back. For macOS and Linux: a small test program, built from the same code, that prints what the system allows, for the maintainer to run. Mock up the missing states. *Decision point*: if few programs can be acted in, story 2 ships after story 1.
1. **Island and session.** Window, shortcut, tray, conversation, voice, and the `shell.rs` changes in [research R5](research.md). The Computer connection. Nothing is seen yet.
2. **See and point, on all three systems** (story 1). Trait, three implementations, picker, outlines, marks, permissions.
3. **Act, on all three systems** (story 2). Control, send/delete questions, "Your turn", Stop, the agent's cursor.
   Then **borrowing** (research R13) as the last part of the phase, so it is known by then how often it is needed.
4. **Between chat and island** (story 3). Header button, request card, banner, what the conversation shows afterwards.
5. **Server accounts and voice** (stories 4 and 5): older servers, saved-where notice, lost connection.
6. **Finish.** Program list filled in, user documentation, architecture note, feature map.

## Risks

- **Programs with poor accessibility.** Not known yet for Office, Electron, macOS and Linux. Phase 0 measures it. Borrowing covers many of the rest, at the price of interrupting the person.
- **Something still takes focus without borrowing.** Seen on Windows with the default setting, and fixed there by one switch. macOS and Linux may have their own cases, which only the maintainer's checks can find.
- **Wayland.** No marks on native Wayland windows, and window pictures need the system's picker each session.
- **macOS permissions are lost with every update** until builds are signed ([#132](https://github.com/vizier-lab/vizier/issues/132)).
- **Borrowed input reaches the wrong place.** A window can open between the check and the click. Checking before each event makes this rare, not impossible; steps are kept short, and send and delete questions still apply.
- **Slow feedback.** I cannot run macOS or Linux here. CI proves that they compile, and nothing more. No result there is reported as working before the maintainer has said so.

## Complexity Tracking

| Addition | Why needed | Simpler option refused because |
|---|---|---|
| One accessibility library per system | There is no common one that acts on other programs | Pictures and simulated clicks alone would take the person's mouse |
| Separate capture code on Linux | Wayland allows pictures only through its portal | `xcap` needs an extension or helper installed for single windows there |
| Small native overlay windows | Page transparency is not available on Linux in this runtime | One transparent page over the screen would work on two systems only |
