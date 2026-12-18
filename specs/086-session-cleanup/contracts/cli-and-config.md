# CLI and config contract

## Config file (`.vizier.yaml`)

```yaml
vizier:
  cleanup:
    conversations:
      after_days: 90     # delete chats, trim channels, quiet longer than this
    files:
      after_days: 30     # clear files of chats quiet longer than this; sweep unused uploads
```

- A missing `cleanup` section, or a missing kind, means off.
- `after_days` must be an integer from 1 to 3650. Anything else stops startup with a message naming the field (for example `vizier.cleanup.files.after_days`).
- Unknown keys under `cleanup` are an error, so a typo doesn't silently leave cleanup off.
- The desktop app ignores this section; its settings come from Settings.
- No CLI flags or environment variables override it in this version.

## `vizier cleanup`

```
vizier cleanup [--dry-run] [-c, --config PATH]
```

- The command talks to the running server through the command socket (`CommandRequest::Cleanup { dry_run: bool }`), like `vizier shutdown`.
- With `--dry-run`, it prints the preview with the configured periods and deletes nothing.
- Without `--dry-run`, it runs a cleanup now and prints the result when it ends. `trigger` is `cli`, and `next_runs` doesn't change.

Output, one line each:

```
conversations deleted: 12
messages trimmed: 3,402
conversations with files cleared: 40
files removed: 118 (2.3 GB)
skipped: 2 (a turn was running), 1 (learning not done yet)
```

Exit codes:

| Code | When |
|---|---|
| 0 | Done, or the dry run was printed |
| 1 | No server is running ("vizier is not running") |
| 1 | Both kinds are off in the config ("nothing to clean up: set vizier.cleanup in the config") |
| 1 | A run is already in progress |
| 1 | The server is older and answers "unsupported command" ("this server doesn't support cleanup; upgrade it") |
| 1 | The run finished with errors; the errors are printed after the counts |

## Bus subject `cleanup.cmd` (internal)

- The request is `CleanupCommand { trigger, started_by, settings: Option<CleanupSettings> }`.
- The reply is `CleanupReply::{ Done(CleanupRun), InProgress, NothingToClean }`.
- The scheduler serves it only while the control gate is open.
- The requester waits up to 6 minutes, longer than the 5-minute run budget.
- If no node answers, the requester gets `ServiceError::Unavailable` ("cleanup is not running on any node").
