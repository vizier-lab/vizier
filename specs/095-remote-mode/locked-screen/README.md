# Does the browser work with the screen locked?

Today's app, no remote mode needed. Run it once per system: macOS, Windows, Linux on X11, Linux on Wayland.

1. Have an agent on the `dummyplug` provider with the Web browser connection on, a tool timeout of 10 minutes and a prompt timeout of 15. The app must run on the computer that is tested.
2. `node serve.mjs`
3. `node message.mjs` prints one line. Send it to the agent in the desktop app.
4. Wait for a few rounds marked `unlocked`, then lock the screen before the 40 seconds are over.
5. After five minutes unlock, and press Ctrl+C in the terminal with `serve.mjs`.
6. Send `{"tool":"execute_python","arguments":{"code":"result = [(f['filename'], f['size']) for f in list_session_files()['files']]"}}`. The page is noise, so a real picture is several hundred kilobytes and a blank one is a few. Open one of the last ones too.
7. Repeat with the display asleep instead of locked (macOS: `pmset displaysleepnow`).

It passes when every row says `ok`, no round is incomplete and no picture is blank. `frames` near 0 means the page is no longer drawn, which is fine as long as the rest passes. Copy the summary into R12 of [research.md](../research.md).
