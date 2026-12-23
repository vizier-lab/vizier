# Checks: Companion mode

## Automatic

`just app-test`, `just web-check`, `cargo test --workspace`, and clippy at zero in both workspaces.

- **Rules, with the `Fake` desktop**: every row of the error table in [contracts/tools.md](contracts/tools.md); no action before control; Stop during a queue of actions; send/delete asked by either check; no borrowing before its own permission, none after a refusal, and nothing held down after a stop; passwords never in an outline; ending clears everything.
- **Windows only, `app/src-tauri/tests/companion_windows.rs`**: starts a small test window and a second one in front. Sets text, toggles and presses in the one behind, while the pointer and front window are sampled. Any change fails the test. Runs only with `COMPANION_DESKTOP=1`, because it needs a real desktop.

## With a `dummyplug` agent

Switch **Computer** on for the agent, open the island, share a window. Send `tools`, the tool's name, then the JSON request. Run once on This computer and once against `just run` as a server account.

| # | Send | Expect |
|---|---|---|
| 1 | `computer_look {}` with nothing shared | `not_shared` |
| 2 | share a window, `computer_look {"picture": true}` | its controls, and a picture in the conversation's files |
| 3 | `computer_point` on a ref | the mark is drawn; a click on it reaches the program |
| 4 | `computer_act` with `"effect": "none"` | the control question; after **Allow this session** it is done, and the next one does not ask |
| 5 | `computer_act` with `"effect": "deletes"` | a question for that step; **Keep** gives `declined` |
| 6 | `computer_act` with `"effect": "none"` on a button named Delete | still asked |
| 7 | `computer_ask_step`, then do the step | `done` without pressing anything in the island |
| 8 | `computer_input` after `cannot_act`, twice | the borrowing question once; the notice in the island; pointer and front window back afterwards |
| 9 | `computer_input` on a control that `computer_act` was never tried on | refused |
| 10 | `context` | names what is shared |
| 11 | `computer_look` from the main window, a channel or a task | not offered |
| 12 | end the session, open the conversation | all calls and pictures are there |

## By hand, on every system

**The maintainer checks all three.** On Windows the platform code also has automatic tests on real windows; the island itself has only been seen in Storybook. On each: `just install-app`, then `just app-debug` and `just app-run`. Please note the system's version, and on Linux whether the session is X11 or Wayland (`echo $XDG_SESSION_TYPE`).

Takes about 15 minutes. For each line: works, does not, or what happened instead.

1. The shortcut opens the island over another program, and again with the main window closed.
2. The island stays on top, is not in the taskbar or Dock, and typing goes to it at once.
3. Share a window. It is outlined, and the tray shows a green dot.
4. Cover that window with another and ask what is in it. The answer is right, and the picture shows none of the covering window.
5. Ask where a button is. The mark is on it, follows the window when it moves, and lets a click through.
6. Allow control and ask for text to be filled in, while you type in another program. Your typing is not interrupted, your pointer does not jump, no window comes forward.
7. Press Stop during it. Nothing more happens.
   Then ask for something that needs a keyboard shortcut, allow borrowing, and move the mouse during it. It stops at once. Let the next one finish: your pointer and window are back where they were.
8. Share the entire screen. Vizier itself is not in the picture.
9. Hide the island during work. It comes back when done, without taking the keyboard.
10. Try each program on the list below: can it be read, pointed in, acted in, and does it need borrowing?

**macOS**: before step 3, both permissions are asked for with a reason, and work once allowed. Say whether a restart was needed. Then build again and say whether they were lost. Also try a window on another Space.

**Linux**: do it once under X11 and once under Wayland if you can. On Wayland also say whether the shortcut can be set, whether the system's picker appears, and what happens at step 5.

### Programs

| Program | Windows | macOS | Linux |
|---|---|---|---|
| Chrome or Edge | | | |
| Firefox | | | |
| VS Code | | | |
| Slack or Discord | | | |
| Spreadsheet (Excel, Numbers, LibreOffice Calc) | | | |
| Word processor (Word, Pages, LibreOffice Writer) | | | |
| File manager | | | |
| System settings | | | |
| Mail program | | | |
| Text editor that comes with the system | | | |
