# Quickstart: verifying cleanup end to end

Everything runs offline on a `dummyplug` agent. Ageing is done by moving timestamps back in the SQLite database, because nobody waits 30 days. Automated versions of these checks go in `tests/dummyplug_e2e.rs` and the cleanup unit tests, which run against a fixed `now`.

## Setup

1. Make `dev.vizier.yaml` a copy with no `cleanup` section, then run `just run`.
2. Create agent `dp` on the `dummyplug` provider with learning off.
3. In the WebUI, open two chats with `dp`, **old** and **new**, and send `hello` in each. Dummyplug echoes it.
4. In **old**, attach a small file and send `tools`, then `send_attachment`, then a JSON request that attaches it back. The chat now has a file.
5. Create a task on `dp` that runs every minute, and let it fire twice.
6. Stop the server. Make **old** and the task runs 40 days old:

   ```sh
   sqlite3 <workspace>/vizier.db "UPDATE session_history SET timestamp = timestamp - 40*86400000 WHERE topic = '<old topic id>' OR channel LIKE '%task%';"
   ```

## 1. Off by default (SC-001)

Start the server and wait for a scheduler tick (1 min).

- **Expect**: both chats, the file and the task runs are still there.
- **Expect**: `GET /api/v1/cleanup` shows `settings` with both null and `last_run: null`.

## 2. Turning on deletes nothing at once (SC-002)

Stop the server and add the cleanup section:

```yaml
vizier:
  cleanup:
    conversations: { after_days: 30 }
    files: { after_days: 7 }
```

Restart.

- **Expect**: nothing is deleted.
- **Expect**: `next_runs` is about 30 and 7 days from now.

Restart again.

- **Expect**: `next_runs` is unchanged (the countdown survived).

## 3. Dry run, then the CLI run (Story 6)

1. Run `vizier cleanup --dry-run`.
   - **Expect**: it prints 1 conversation to delete (**old**), the task-run conversations, 1 file. Nothing has changed.
2. Run `vizier cleanup`.
   - **Expect**: the same counts, printed as removed.
   - **Expect**: **old** is gone from the WebUI and its file is gone from the workspace `uploads/`.
   - **Expect**: **new** is untouched, and the task's run list no longer shows the old runs.
   - **Expect**: `GET /api/v1/cleanup` shows `last_run.trigger = "cli"` and `next_runs` unchanged.
3. Run `vizier cleanup` with the server stopped.
   - **Expect**: "vizier is not running", exit 1.

## 4. A busy chat is skipped

1. In **new**, send a dummyplug request that keeps the turn running (a `tools` call to a slow tool).
2. Age **new** as in setup step 6.
3. While the turn is still running, run `vizier cleanup`.
   - **Expect**: `skipped: 1 (a turn was running)`, and **new** is still there.
4. Run it again after the turn ends.
   - **Expect**: **new** is deleted.

## 5. Stream channel trim (FR-007)

With `channel-telegram` built and a dummyplug agent connected to a test bot (or by inserting rows on a `TelegramChannel` session):

1. Age half of the channel's rows by 40 days and run `vizier cleanup`.
   - **Expect**: the old rows, their reactions and their files are gone.
   - **Expect**: the newer rows remain and the channel still answers `hello`.

## 6. Learning holds a chat back (FR-012)

1. Turn learning on for `dp` with a long quiet period, chat in a new topic, and age it.
2. Run `vizier cleanup`.
   - **Expect**: `skipped: 1 (learning not done yet)`.
3. Let the reflection run, then clean up again.
   - **Expect**: the chat is deleted, and its journal entry stays on the Learning page with "the chat was deleted".

## 7. Orphan uploads (FR-009)

1. Upload a file through `/api/v1/files/upload` without sending it, and set its blob's mtime 2 days back.
2. Upload another one now.
3. Run cleanup.
   - **Expect**: the old unsent upload is removed and the fresh one stays.

## 8. Desktop app (Stories 2 and 4)

1. Run `just app-dev`.
2. Settings › Cleanup: both switches are off.
3. Turn on files at 1 day.
   - **Expect**: the next run date is tomorrow.
4. Press "Clean up now".
   - **Expect**: the preview lists the counts. Cancel deletes nothing; confirming shows the result.
5. Restart the app.
   - **Expect**: the settings and next run date are kept.

## 9. Permission (FR-023)

On a server, create a role without `settings:cleanup` and sign in as a person holding it.

- **Expect**: no Cleanup entry in Settings.
- **Expect**: `GET`, `POST /api/v1/cleanup/run` and the other routes answer 403.
- **Expect**: after an upgrade from 0.18.x, the administrator role has the permission and no other role does.

## 10. Invalid config

Set `after_days: 0` and start.

- **Expect**: startup stops with a message naming `vizier.cleanup.conversations.after_days`.
