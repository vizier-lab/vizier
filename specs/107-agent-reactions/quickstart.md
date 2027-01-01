# Quickstart: check Agent Reactions offline

Setup: `just install`, `git submodule update --init dummyplug`, `just dummyplug`, `just run`, and an
agent on the `dummyplug` provider. Open a WebUI chat with it.

1. Send `tools`: `react_to_message` is listed.
2. Send `{"tool": "react_to_message", "arguments": {"emoji": "👀"}}`: 👀 appears on that message at
   once, then the echoed result. The trail has no step for it. Reload: still there.
3. Send `{"tool": "react_to_message", "arguments": {"emoji": "🎉"}, "quiet": true}`: 🎉 appears, no
   reply, no agent header, the chat is idle, the log shows one attempt and no error.
4. Take the `sent_at` of message 2 from the history API and send
   `{"tool": "react_to_message", "arguments": {"emoji": "👀", "remove": true, "sent_at": "…"}}`: gone.
5. Send a side chat: nothing changes in either.
6. Send `{"say": "working", "delay_ms": 5000, "tool": "react_to_message", "arguments": {"emoji": "✅", "sent_at": "<that of message 3>"}}`
   and another message meanwhile: the named message gets ✅ and the follow-up is read.
7. Run a scheduled task that sends `tools`: the tool is absent.

Both themes: compare with `design/mockups/agent-reactions.html`.
