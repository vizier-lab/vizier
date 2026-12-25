# Quickstart: checking remote mode

The offline `dummyplug` provider is used throughout; no step needs a live model. To call a tool, send `tools`, then the tool's name, then the JSON request ([protocol](../008-dummyplug-provider/contracts/dummyplug-protocol.md)).

**Setup**: `just run`, an agent on `dummyplug` with the Web browser connection on, `just app-dev` signed in to that server as the same person, and the server's WebUI open in a phone-sized browser.

## 1. First, before building: a locked screen (research R12)

With today's app. In the desktop app, have the agent run a script that, for five minutes, repeats `browser_open`, `browser_read`, `browser_act` (click) and `browser_screenshot` on a local test page and prints the time of each. Lock the screen after the first round. Repeat with the display asleep.

Expected on Windows, macOS and Linux (X11 and Wayland): every call succeeds, none takes more than twice as long as before the lock, and the pictures are not blank. Record the results in research.md R12.

## 2. Lending the browser (story 1)

1. In the app, open a chat, press Remote mode, then Turn on. The button is green and the chat is marked.
2. On the phone, open the chat. The line reads "Using <computer>'s web browser".
3. On the phone, send `context`. The reply holds the connected note.
4. On the phone, call `browser_open` with `{"url":"https://example.com"}`. The reply has the page's title, and both devices show the picture.
5. Repeat step 4 with the app on another chat, with its window closed to the tray, and with the screen locked.
6. Call `browser_wait` for a text that never appears, and press Stop on the phone. The browser is idle within 1 s.

## 3. What is not lent (story 2)

1. For an agent with Companion too, the panel lists it as "Only at this computer". On the phone, `tools` has no `computer_*` function.
2. Turn remote mode off. On the phone, `tools` has no `browser_*` function.
3. Turn it on, start a long `browser_wait` from the phone, and turn it off. The call ends with `remote_off`, and a second call in the same script does too.
4. Send a message with an unscoped API key to the same conversation, and run a scheduled task of the agent: neither has `browser_*`.

## 4. Offline (story 3)

1. Disconnect the computer's network. Within 60 s the phone's line says it is offline. `context` holds the offline note.
2. Reconnect. The line returns by itself, and `browser_open` works.
3. Cut the network during a `browser_act`. The call ends with `host_lost`, and the page shows one click, not two.

## 5. A step at the computer (story 4)

1. From the phone, call `browser_ask_person` with `{"reason":"To see prices","need":"sign_in"}`. The phone offers only Skip this step; the app offers Take over.
2. Press Skip. The next turn starts with the decline.
3. Ask again, take over in the app and hand back. The phone shows the result.

## 6. Other cases

- A second app on another computer: Turn on asks before replacing, and the first computer's button goes off.
- Quit the app with remote mode on: it asks. Open it again: remote mode is off everywhere.
- End the app's process: the phone says offline. Open the app and the chat: the line disappears.
- This computer: the same steps 2 to 5 through web access on the local network. With web access off, the panel says so.
- Awake: `pmset -g assertions`, `powercfg /requests` or `systemd-inhibit --list` names Vizier only while remote mode is on.

## Automated

```sh
cargo test -p vizier-core client          # two links, borrowers, revoking, notes
cargo test -p vizier-core --test dummyplug_e2e
cargo test -p vizier-http --test topic    # client_host frames, refusals
cargo test -p vizier-http --test api_lock
cargo test -p vizier-grpc --test proto_in_sync
just web-check
just app-test                             # tests/remote_mode.rs: app host, second client, both backends
```

## Results

**2026-12-25, macOS (Apple silicon), dummyplug, light and dark.** The `vizier` binary with the WebUI in a phone-sized Chromium; the computer was a script that spoke the `client_host` and client tool frames by hand.

- Step 2.2, 2.3, 2.4: the line, the connected note, and a lent `browser_open` marked `lent`. Passed.
- Step 4.1, 4.2: the offline line and note after the beats stop, and the line back after a reconnect. Passed.
- Step 5.1, 5.2: the card names the computer and offers only Skip this step; `declined` reaches the computer. Passed.
- Turning off takes the line away. Passed.

**Not walked**: everything in the app's own window (the button and panel, the sidebar mark, the questions before quitting or switching account, a real page in the agent's browser), and step 1. The window could not be driven by a script there: the system's policy disallows remote debugging. Those parts have component and store tests only.
