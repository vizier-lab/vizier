# Quickstart: verifying file handover

Runs offline on `dummyplug` agents. A helper is scripted by its request text, as in
`specs/064-consult-agents/quickstart.md`. "Run" means sending
`{"tool": "execute_python", "arguments": {"intent": "…", "code": "…"}}`.

## Setup

1. `just run`, with dummyplug agents `alpha` and `beta` owned by `admin`.
2. As `admin`, open a chat with `alpha` and attach `notes.txt` containing `hello`, and a second file
   `other.txt`.

Below, `LIST` is the request text that makes a helper list its files:
`{"tool": "execute_python", "arguments": {"intent": "list", "code": "list_session_files()"}}`.
`SEND` is the same with the code `send_session_file(filename='notes.txt')`.

## 1. Send to a subagent (Story 1)

Run:

```python
r = spawn_subagents(tasks=[{"task": LIST, "files": ["notes.txt"]}, {"task": LIST}])
wait_subagents(ids=[s["id"] for s in r["subagents"]])
```

**Expect**: the first result lists `notes.txt` and not `other.txt`; the second lists no file. The
first worker's stored request shows the attachment.

## 2. Send to a consulted agent (Story 1)

Run the same with `consult_agent(consultations=[{"agent": "beta", "request": LIST, "files": ["notes.txt"]}])`.

**Expect**: `beta` lists `notes.txt` only. Its record has `alpha` as sender and the `file_id` of the
original.

## 3. Refusals

- `files: ["nope.txt"]` on the second of two tasks. **Expect**: `unknown_file` naming `nope.txt`,
  and `list_subagents` shows no new worker.
- Eleven names in one message. **Expect**: `invalid_input`.
- Consult an agent the person may not use, with a file. **Expect**: `unknown_agent`.

## 4. Return a file (Story 2)

1. Consult `beta` with `SEND` and `files: ["notes.txt"]`, then wait. **Expect**: `files` names
   `notes.txt`, and `alpha` still has one record of it, with the person as sender.
2. Have `beta` attach a different file that is also called `notes.txt`. **Expect**: it arrives as
   `notes (2).txt`, and the original still reads `hello`.
3. Consult without waiting and let the turn end. **Expect**: one `[Consultation update]` with the
   `files added` line, and the file is in `alpha`'s conversation.
4. Have `beta` attach an artifact. **Expect**: `alpha` gets a session file, and its `list_artifacts`
   is unchanged.
5. Have `beta` attach a file, then clear that file's record before its turn ends (integration test
   only). **Expect**: the text arrives, with the file in `files_missing`.
6. Stop a helper that has attached a file but not answered. **Expect**: no file arrives.

## 5. Ask with a file (Story 3)

Have a worker call `ask_main_agent(question='ok?', files=['notes.txt'])`, then reply with
`files: ["other.txt"]`. **Expect**: the asking summary has `files`; after the reply the worker lists
`other.txt`.

## 6. Restart and migration

1. Start a build from `master`, hire a worker, stop it, then start this build on the same data.
   **Expect**: a clean start, and the old worker is listed without files.
2. Restart after a helper has answered with a file but before delivery. **Expect**: one delivery and
   one copy of the file.
3. Run the storage tests against PostgreSQL as CI does.

## 7. Lifetimes

Consult with a file, then delete `alpha`'s conversation. **Expect**: `beta`'s copy goes with the
consultation, and the upload is removed once nothing refers to it. Repeat with the same upload held
by another conversation. **Expect**: the upload stays.

## Automated

```sh
cargo test -p vizier-core
cargo test -p vizier-core --test dummyplug_e2e
UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync
cargo clippy --workspace --all-targets
just web-check
```
