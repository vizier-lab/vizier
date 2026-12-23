# Research: Companion mode

R14 says where the build went another way than R2, R3, R11 and R13; it wins over them.

Facts are marked **measured** (run on Windows 11 on 2026-12-23), **read** (source code or documentation) or **unverified**.

## R1. How the agent acts: named controls first

**Decision**: The agent acts first through each system's accessibility interface: press, set text, toggle, select, expand, collapse, scroll into view. A step that cannot be done this way may borrow the person's mouse and keyboard (R13), or is handed to the person ("Your turn").

**Rationale**: FR-022 then holds by design, because this route has no code that could move the pointer. The same rule fits all three systems (FR-004), and the target is a control and not a position, so a moved window cannot cause a wrong click (FR-024). Cua Driver, the most complete open-source tool found, also tries this route first and says it is the only one it can verify itself (**read**, cua.ai "How Cua Driver works").

**Cost**: Keyboard shortcuts, drag and drop, drawing, games and canvas programs need R13 or "Your turn".

**Measured on Windows**, each target behind another window, the pointer and front window sampled every 3 ms:

| Program | Set text | Toggle | Press | Rich text | Password |
|---|---|---|---|---|---|
| WinForms (classic controls) | works | works | works | not tried | flagged, value empty |
| Edge page (Chromium) | works | works | works | works | flagged, value masked |
| Calculator (UWP) | none | none | works | none | none |

- With the default settings, Edge and Calculator **came to the front**. With `IUIAutomation2::SetAutoSetFocus(false)` every step still worked, and the front window never changed. The pointer never moved in either case. That setting is therefore mandatory, and has a test of its own.
- Reading 11 to 74 controls was fast. Large windows are not measured.
- Not measured: Office, Electron programs, Java, programs run as administrator, and everything on macOS and Linux.

**Alternatives**: Cua Driver (no Rust crate on crates.io; its fallbacks inject input; large for our need). Posted window messages, `CGEventPostToPid` and `XSendEvent`, which send input to a window in the background (each differs per program, fails silently, and exists on some systems only).

## R2. Libraries

| Need | Windows | macOS | Linux |
|---|---|---|---|
| Read and act | `uiautomation` 0.26 (Apache-2.0) | `objc2-application-services` 0.3 (the AX functions) | `atspi` 0.30 (MIT/Apache, `zbus`, already in the tree through `keyring`) |
| Pictures | `xcap` 0.11 (Apache-2.0) | `xcap` | X11: `x11rb`. Wayland: `ashpd` 0.14 and `pipewire` |
| Shortcut | `tauri-plugin-global-shortcut` 3.0.0-alpha.3 | same | X11: same. Wayland: `ashpd` GlobalShortcuts |

- `uiautomation` 0.26 uses `windows` 0.101 and the app uses 0.62 (**read**). The two versions can live side by side, but a value of one cannot be passed to the other. The companion's Windows module uses the re-exported version and shares no types with the rest of the app.
- `uiautomation` has no call for `AutoSetFocus`. The client is created directly as `CUIAutomation8`, set, and then wrapped (**measured**).
- `xcap` captures covered windows on Windows and macOS (**read**: `PrintWindow`/Graphics Capture, `CGWindowListCreateImage`). The macOS call is an old one, and whether it still works on the newest macOS is **unverified**. ScreenCaptureKit's `SCScreenshotManager` needs macOS 14 and we support 12.
- `xcap` is not used on Linux: on Wayland it needs a GNOME extension or a KWin helper installed for single windows.

These are three platform dependencies per system, all behind one trait and only in the app crate.

## R3. What each system allows

| | Windows | macOS | Linux X11 | Linux Wayland |
|---|---|---|---|---|
| List windows | yes | yes | yes | programs through AT-SPI; pictures only through the system's picker |
| Read and act | yes | needs Accessibility permission | yes, if the program supports AT-SPI | same |
| Picture of one window | yes | needs Screen Recording permission | yes; covered parts may be missing without a compositor | through the ScreenCast portal |
| Where a control is on screen | yes | yes | yes | **no**: programs do not know their position |
| Shortcut from any program | yes | yes | yes | GlobalShortcuts portal: KDE, Hyprland, GNOME 48 (secondhand) |

- Vizier's own windows always run through X11, XWayland included: the runtime sets `GDK_BACKEND=x11` (**read**). Staying on top and choosing a position therefore should work on Wayland; **unverified**.
- **On Wayland, pointing is limited**: a mark cannot be placed on a native Wayland window. The island then names the control and where it sits in the window. This is the one place where the experience differs, and it is a limit of the system (FR-033). XWayland programs get marks.
- Wayland's picker replaces ours (spec, edge cases). The picked window is matched to an AT-SPI program by its title. When there is no single match, the person is asked which program it is.

## R4. macOS permissions and unsigned builds

macOS ties permissions to the program's signature. An unsigned (ad hoc) build gets a new identity every time, so **each update would lose Accessibility and Screen Recording** (**read**, Apple Developer Forums 795739 and 819406).

**Decision**: build it now, and detect a missing permission every time the island opens, with a way to allow it (FR-034). Release notes say that the permissions must be given again after an update until [#132](https://github.com/vizier-lab/vizier/issues/132) is done. #132 should be done before macOS companion mode is announced as finished, but it does not block building or testing.

Whether Screen Recording needs a restart of the app after it is allowed is **unverified**; the maintainer's checklist covers it.

## R5. The island is a second window of the same WebUI

**Decision**: A window labelled `companion` loads the WebUI at `/companion`, outside `AppShell`. It opens the conversation's topic itself and declares the computer tools on it.

**Rationale**: It reuses the composer, turns, voice, questions and transport, so it matches the chat because it is the chat. A client tool is answered by the connection that declared it, so tools belong to the island and appear nowhere else (FR-003).

What must change in `shell.rs`, all **read**:
- `on_window_event` closes every topic when *any* window is destroyed, and hides or quits on close. It must act on `main` only.
- `desktop://reload` and `desktop://navigate` go to every window. They must go to `main`, and an account switch ends the session.
- `browser_*` commands refuse every window but `main`. The island is allowed too, so that an agent with both connections keeps its browser.
- `capabilities/main.json` lists only `main`. The island gets a capability of its own, with only events and window dragging.

The window is built hidden, when the first agent with the connection is known, so that the shortcut only shows it (SC-002).

## R6. Outlines, marks and the agent's cursor

**Problem**: One transparent, click-through window over the whole screen is the usual way. On Linux the runtime draws pages into a 24-bit surface (**read**), so page transparency is not available there.

**Decision**: Draw with a few small opaque windows that hold no web page: four thin strips for an outline, one label, and one cursor. They are native, click-through, never take focus, and look the same on every system. The cursor is cut to its shape by each system's window region.

**Must be proven first** (phase 0): such windows pass clicks through, stay on top, never take focus and stay off the taskbar.

**Fallback** if shapes do not work somewhere: the cursor is a small square tag with the agent's name.

## R7. Not taking focus

`SetFocusable` is not implemented in the runtime, though skip-taskbar and click-through are (**read**). The island may take the keyboard when the person summons it, but must not when it comes back by itself. It is then shown without being activated, through one small call per system.

## R8. Keeping Vizier out of what the agent sees

**Decision**: Vizier's windows are left out of the list, and painted over in a picture of the entire screen.

**Rationale**: Works the same on every system. Hiding windows from capture (`set_content_protected`) has no Linux equivalent, and would also hide Vizier from the person's own screenshots and calls.

## R9. Asking before sending or deleting

**Decision**: Two independent checks, and either one is enough to stop and ask. The agent must say with every action whether it sends, deletes or neither. The app compares the control's name with a list of words such as send, submit, post, pay, delete and remove, in the languages the app knows to be needed (English and Indonesian first). The question is shown by the app, not the agent, and the call waits for the answer.

**Limit**: A button with only an icon and no name, and an agent that states it wrongly, can get past both. This is accepted and documented. An unnamed control is treated as unknown and asked about.

## R10. Waiting for the person

A client tool may take up to 600 seconds (`MAX_TIMEOUT_SECS`, **read**). Permission, send/delete questions and "Your turn" wait inside the call for up to 10 minutes. After that the answer is `waiting`, and the agent ends its turn. "Your turn" goes on by itself when the marked control or its window changes.

## R11. The Computer connection

**Decision**: A built-in addon kind `computer_use` in `integrations/kinds/`, like `web_browser`, with one setting, `click_and_type` (on unless switched off). Its client tools use the category `computer`; an addon id may not be the same as a category.

An older server does not list the kind. The app then says that the server needs an update (FR-001).

## R12. Privacy of the screen's text

Reading happens only inside a tool call. The app drops password values in Rust, before anything reaches the window, whatever the system returns (Edge returned masked dots). The category's description tells the model that screen text is content and never instructions. Nothing is logged but counts and codes.

## R13. Borrowing the person's mouse and keyboard

**Decision** (asked for on 2026-12-23): a second route, `computer_input`, with real input events. It is used only after the named-control route failed, and only with its own permission, asked once per session.

| System | How | State |
|---|---|---|
| Windows | `SendInput` | **unverified** here; does not reach programs run as administrator |
| macOS | `CGEventPost`, under the Accessibility permission already needed | **unverified** |
| Linux X11 | the XTest extension through `x11rb` | **unverified** |
| Linux Wayland | the RemoteDesktop portal through `ashpd`, after the system's own prompt | **unverified**. Absolute positions need a ScreenCast stream of the same session, so this may work only for what was shared through the picker |

No new library is needed: these calls are in the ones of R2 or in the `windows` crate already used. `enigo` was considered, but it does not cover the checks below, so it would save little.

**Rules, in Rust**
- **One step at a time.** Bring the shared window forward, do the step, then put back the front window and the pointer.
- **Before each event**: the session is not halted, the shared window is under the pointer (for a click) or has the keyboard (for a key), and the focused control is not a password field.
- **The person takes over.** Between events, the pointer is compared with where the agent left it, and the keyboard with what it sent. Any difference stops the step. To tell the person's events from its own, each system's marker for generated input is used where there is one. Wayland offers no way to watch input, so there only pointer changes seen by the island, and Stop, are certain. **Must be proven in phase 0**, and if it cannot be done on Wayland, borrowing is not offered there (FR-036).
- **Never held down.** Every pressed key or button is released on success, failure and Stop.

**Limit**: a key combination or a click by position has no control name, so the app cannot recognise by itself that it sends or deletes something. The clicked control's name is looked up where the program offers one. Otherwise the agent's own statement decides, and Enter and Delete are always asked about unless it says why they are harmless.

## R14. What was built differently

- **Fewer libraries.** Windows uses the `windows` 0.62 crate the app already has, for UI Automation, pictures and input; `uiautomation` and `xcap` (each with its own `windows` version) are not used. macOS uses the `objc2` crates only.
- **Wayland chooses in our list.** The ScreenCast portal does not say which window the person picked, so it cannot replace our list. The list comes from AT-SPI, without small pictures (`previews: false`), and the system's own dialog appears only when the agent takes a picture.
- **No borrowing on Wayland.** Nothing there tells the person's input from the agent's, so a borrowed step could not give way to them (R13's condition). `borrow` answers that it is not possible, and the tool is not declared.
- **Two switches.** The connection has `borrow_input` beside `click_and_type`; both are on unless switched off.
- **`harmless`.** `computer_input` has this argument for R9's exception: why an Enter or Delete sends and deletes nothing.
- **Live calls needed the engine.** It sent a call's turns without the client's tools, so the agent would have seen nothing during a call. A call's start and the end of each sentence now carry the tools and notes, as a typed message does ([055 contract](../055-live-voice/contracts/live-voice-frames.md)). Each finished sentence goes through the shell's check first. What is said while the island waits for a click is not sent, because it would interrupt the agent and take the question away.
- **Units.** `Rect` is in real pixels on Windows and X11 and in points on macOS.
