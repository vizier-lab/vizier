# Research: Passing files to subagents and consulted agents

Findings come from reading the code on this branch. No external research was needed.

## D1. Share the upload blob, not the bytes

**Decision**: a handed-over file is a new `session_file` record in the receiver's conversation with
the same `file_id`.

**Rationale**: uploads are written once under a fresh id, and tools that "overwrite" a session file
upload a new blob and repoint the record. The receiver therefore keeps what was sent (FR-006).
`SessionFiles::clear`, `clear_before`, `delete_blobs` and the orphan sweep all check references
across conversations and agents before deleting a blob, so lifetimes are already right (FR-012).

**Limit accepted**: `get_session_file_path` gives a shell a materialized copy keyed by `file_id`,
which the tool describes as read-only. A shell that writes to it anyway changes what other shells
see at that path; the stored blob does not change. This already applies between turns.

**Alternatives**: download and upload again per receiver (doubles storage, slow for large files);
letting the helper read the delegator's conversation (breaks FR-003).

## D2. Record first, then send as a normal attachment

**Decision**: after the rows are opened, the engine calls `add_session_file` on each helper's
conversation, then sends the request with `attachments` pointing at `/api/v1/files/<file_id>`.

**Rationale**: `store_session_file` already recognises an attachment the conversation holds and does
not store it twice. `admit_attachments` then adds the `# Attached Files` note, shows the files in
history and labels them with the sender, here the delegating agent. The journaled request keeps the
attachments, so a restart replays correctly. The dummyplug provider already strips the note.

**Failure**: a record that cannot be written settles that helper as failed with the reason, as a
request that cannot be sent does today.

**Race**: `clear_before` may run during a turn and only removes old files. If it deletes the blob
between lookup and record, reading the file fails with an error in the helper. This is a
millisecond window on expired files, so no lock is added.

**Alternatives**: attachments alone (admission would copy the bytes, and a file cleared before the
helper starts would be lost); records alone (the helper is never told).

## D3. Validate every name before anything starts

**Decision**: the tool resolves all names against `ctx.session` first. Unknown names return
`unknown_file` listing them; more than 10 for one message returns `invalid_input`. For
consultations, access is checked before files.

**Rationale**: FR-008, and the consultation contract that either every entry starts or none does.
Typed `Refusal` values avoid adding to the current matching on error text.

## D4. Returned files are what the helper attached

**Decision**: `TurnEnd::Replied` carries the response's `attachments`. No new "return a file" tool.

**Rationale**: helpers already have `send_session_file` and `send_attachment`, and the turn already
collects their attachments. They are lost only because `process.rs` passes on the text alone.

- A session file is recorded by its `file_id`.
- An artifact is read and uploaded, giving the delegator a copy and no access to the artifact.
- One that cannot be prepared goes into `missing` with a reason, and the text still arrives.

A detached script launched by a helper has its own attachment list and is not part of the answer.
That behaviour is unchanged.

## D5. Settle and record in one transaction

**Decision**: files are prepared before settling. `settle_subagent` then writes the outcome, the
names and the `session_file` rows of the hiring conversation in its one fenced transaction. The
`session_file` broadcast follows the commit, so open pages see the files.

**Rationale**: only the cause that moves the row out of `running` writes files. A timed-out or
stopped helper leaves none, a replayed turn adds none twice, and a delivery after a restart finds
both names and files (FR-013). The fence stays on the helper's agent, which owns this transition;
`session_file` writes are not fenced today and are not themselves in-flight work.

An artifact uploaded for a settle that then loses is an unreferenced blob, removed by the existing
orphan sweep.

**Alternatives**: copy after settling (a crash loses files, and a wait may return before they
exist); copy when read (three read paths would have to agree on who copies).

## D6. Names in the receiving conversation

**Decision**: extract the free-name loop of `add_session_file` into a helper that runs on an open
transaction, under the same conversation key. If the conversation already holds the `file_id`, that
record is kept untouched and its name is returned.

**Rationale**: FR-007 on both backends without a second copy of the logic. A helper returning a
file unchanged does not duplicate it or relabel the person's upload as the agent's.

## D7. One JSON column

**Decision**: `subagent.outcome_files`, written by every ask and settle and shown while the row is
`asking` or `answered`.

**Rationale**: the row holds only the newest outcome today, and files belong to that outcome. No
query filters on them, so a table is not warranted.

## D8. Files with a question

**Decision**: `ask_main_agent` and `ask_consulting_agent` take `files`. Files already queued by the
send tools in that turn go with the question too.

**Rationale**: asking ends the turn, so queued files would otherwise be lost silently (FR-009).
The queue is emptied only once the question is recorded.

## D9. The limit of 10

**Decision**: one constant for a delegated message. In a helper's conversation the send tools refuse
an eleventh file while the agent can still act; an ask counts named and queued files together.

**Rationale**: an answer cannot be refused after the turn has ended. Elsewhere the send tools keep
no limit.

## D10. What is exposed

**Decision**: `SubagentSummary` gains `files` and `files_missing`, omitted when empty.

**Rationale**: tools, session frames and the REST reads share this type, so the agent's result and
the API stay the same. The API shape changes, so the proto and the WebUI types are regenerated.
