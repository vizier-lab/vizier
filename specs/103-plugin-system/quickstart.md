# Quickstart: checking it end to end

An agent `talos` on `dummyplug` (send `tools`, a tool name, then JSON), and a second one, `iris`, owned by someone else. Plugins under `examples/plugins/` are used throughout; `guard`, `shorten`, `alerts` and `directory` need no other software. `echo_channel` and `server` are the test program built with the workspace.

## A. Policy
1. Add `BRAVE_API_KEY` under Global secrets. Set Brave Search to *On by default*, key *Locked*.
   → `talos` lists `brave_search_web` in its next turn. The address is locked too.
2. As `iris`'s owner, open Addons. → "Managed by your administrator". No response holds the key or its name.
3. Turn it off on `iris`. → gone there, still on `talos`.
4. Require it. → on again on `iris`; `DELETE`, turning off and `update_integration` from a script all answer `set_by_administrator`.
5. Create a third agent. → it has the addon in its first turn.
6. Require global server `wiki`, then stop the server. → turns run on without its tools.

## B. Plugins
1. `vizier plugin install ./examples/plugins/server`. → the review shows the script text; no file of the plugin's marks a run before approval.
2. Approve and turn on. → `talos` calls its `server_echo` tool and gets its own settings back, `iris` hers.
3. The same as a `.tar.gz` and from a local Git repository.
4. A manifest that needs program `no-such-program`. → blocked; made optional, it isn't.
5. A build that ends with code 2, one that reads stdin, and one that never ends. → failed, with the reason; the installed version still answers.
6. Update to a version with one more permission, then go back. → shown as new; back in under 30 seconds, without a build.
7. `kill -9` the program five times. → restarts with growing pauses; other agents aren't affected.

## C. Hooks
With `guard` (denies tools whose input has `4929`, refuses messages with it, removes `secret-word` from replies) required:
1. `write_tmp` with `{"name":"a","content":"4929"}`. → `denied: card number`; the turn goes on.
2. The same from a script, a detached script, a subagent, a scheduled task, a monitor check, a spoken message, a reflection and a dream. → denied each time, one event each. Send `4929` in a side chat → refused, and no event is kept.
3. Have the agent reply with `secret-word`. → absent in the page, in stored history and in the notification. The same for narration beside a tool call.
4. Send `4929` while a turn runs. → the sender is told; the turn never reads it.
5. Stop the plugin. → actions are blocked, "Data Guard isn't answering". `--no-plugins`: the same.
6. With `shorten` as well, call its tool. → the event of `guard` shows the rewritten input. The chat shows asked, ran and by whom. With `unchanged_by_plugins=True` it runs as asked and is still guarded.
7. `remember` (runs after a search, writes a memory, asks a model). → the agent isn't held up; the memory names the plugin; usage shows it. Limit of 1 call: the second is refused.

## D. Needed plugins
1. Install `alerts` without `directory`. → blocked, offers it. Review and approve it, return, approve.
2. Require `alerts` on `iris`. → `directory`'s helper works there; the check said so before.
3. Remove `directory`. → `needs_confirming` names `alerts`. Confirm. → `alerts` is off.
4. Two plugins that want `directory` `^1` and `^2`; two that need each other. → refused, both named.

## E. WebUI
Harbour look as default and locked; its page, widget, overlay and action, in light, dark, on a phone and in the desktop app. By keyboard only: move, collapse and hide the widget; reload; it stays. Open an approval over it. Make the page loop forever: the rest works. From the page's console: `parent.document`, `fetch('/api/v1/auth/users/me')` and an undeclared message all fail.

## F. Channel
`echo_channel` on `talos`: a message is answered with its attachment; an unlinked person is "Unregistered User" though the plugin claims a name; after `/connect`, they are known.

## With a real model
Only C7's judgement (what is worth remembering) and the confidence label.

## Automated
`tests/plugins_e2e.rs` covers A3 to A5, B1 to B7, C1 to C7, D1 to D4 and F. PostgreSQL runs the storage tests. Hook coverage (C2) is one table-driven test: a new kind of work without a row fails it.
