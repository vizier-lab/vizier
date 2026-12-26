# Quickstart: checking the feature

Agent `plug` on the `dummyplug` provider, unless a step says otherwise. Dummyplug's words are sent as messages: `tools`, a tool name, then its JSON; `context` shows what the turn was told. In a call, a recogniser stub that returns fixed words stands in for speech; the automated tests use it.

## Automated

```sh
cargo test -p vizier-core live_voice
cargo test -p vizier-http --test live_voice_frames --test live_voice_session --test live_voice_barge_in
cargo test -p vizier-grpc --test proto_in_sync
(cd app && cargo test)
just web-check
```

## 1. Voice does what chat does

1. Desktop app, a chat with `plug`. Type `tools`: the list has `browser_open` and `computer_request`.
2. Start a call and say "tools". **Expected**: the same list.
3. Say "context". **Expected**: the notes of the typed `context`, plus "How to answer".
4. Choose another model for the chat, without ending the call, and say a sentence. **Expected**: the message's details name that model.
5. Attach a file and quote a line of a reply. Say a sentence. **Expected**: both are on the spoken message and gone from the box. Text typed there is still there.
6. Attach a file, then only cough. **Expected**: the file stays.
7. Take over the agent's browser, then say a sentence. **Expected**: the browser is the agent's again. Cough instead: it stays yours.
8. Repeat 2 and 4 in the island.
9. Repeat 2 in a web browser. **Expected**: the list of a typed `tools` there, without `browser_open`.
10. Remove the right to choose models while a call runs with one chosen, and say a sentence. **Expected**: the reason is shown, nothing is sent, the call goes on.

**Live provider**: ask, in a call, for something behind a sign-in. **Expected**: the agent says aloud that it needs you to sign in.

## 2. The switches

1. New install, an agent without addons. **Expected**: both on, level Borrow the mouse, and `tools` lists the browser.
2. Turn the browser off while the agent has a page open. **Expected**: it closes at once; `tools` no longer lists it; `browser_open` sent from an old reply answers `not_allowed`.
3. Turn Companion off with the island open. **Expected**: the island closes.
4. Choose Look and point during a session. **Expected**: a click is refused without a question.
5. Sign in to a server account. **Expected**: the same switches, and the page names the server.
6. Damage `desktop.json` and start. **Expected**: both off.

## 3. Saved browsers

1. Browse with two agents, open the page. **Expected**: both listed, "Used today".
2. Forget one. **Expected**: signed out and gone from the list; the other still signed in.
3. Turn the browser off. **Expected**: the list stays and Forget works.
4. Delete the other agent, wait for the sweep. **Expected**: its folder is gone.

## 4. The island while off

With Companion off, open it from the message box, the tray, the keys and search. **Expected**, each time: "Companion is off". Turn on goes on to choosing what to share. Closing leaves it off.

## 5. Updating

1. With the last release: two agents, one with both addons, signed in to a site, and Click and type switched off. Update.
2. **Expected**: both features on, level Look and point, still signed in after ten minutes (the sweep has run).
3. Connections and New agent show neither addon. The agent, and an agent file exported before, load.
4. The last release's app on a new server, and the new app on the last release's server: both can browse.

## By eye

The page against the mockup, in both themes and at 390 px; Tab and Space through every control.
