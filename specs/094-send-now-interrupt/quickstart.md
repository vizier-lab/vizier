# Quickstart checks (dummyplug)

Agent on the `dummyplug` provider with the shell tool, `just run`, WebUI open.

1. Send `tools`, the Python tool name, then a request whose script runs a shell command `sleep 60 && touch done.txt`.
2. While it runs, send `context` with Enter. Expect "Send now" and no "Waiting for the agent".
3. Press it. Expect within 3 s: the step shown stopped, the message in the same turn, then a reply.
4. After 60 s `done.txt` does not exist and no `sleep` process is left.
5. Repeat with Cmd+Enter in step 2: one press is enough.
6. Repeat without pressing: the step finishes, then the message is read.
7. Press Stop during the script: unchanged, and no `sleep` process is left.
8. Reload: same order and labels.
