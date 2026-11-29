# Contract: Agent tools (category `triggers`)

`list_trigger_kinds`, `create_trigger`, `update_trigger`, `delete_trigger`, `list_triggers`,
`test_trigger`, `list_trigger_runs`, `get_trigger_run_detail` (a run's detail includes its events and
verdicts).

- Every result has a `status`; a refusal is data.
- The agent id is supplied by the system.
- Reading tools need the person behind the turn to hold `view_triggers`, changing ones
  `manage_triggers` (FR-041). A missing permission is a `status`. In a direct message on any chat
  platform the person is the user linked to the sender's account (spec 069); not offered in group
  chats, and refused (`no_person`) when nobody has linked it.
- Every created trigger is inactive and `awaiting_approval`. The agent never sees a webhook's
  secret: the first approval sets a fresh one and returns it to the person approving; approving a later change keeps it.
- An agent has at most 20 triggers; more is a `status`.
- `create`/`update` cannot activate a trigger; changing one returns it to awaiting approval.
- An agent may write triage criteria but not choose its model.
- An agent may lower a trigger's run limit, never raise it or switch it off.
- Not offered in trigger runs, dreams, workers or consultations, except the two run-reading tools
  in dreams (`DREAM_TOOL_NAMES`).
- `get_trigger_run_detail` returns each payload in a fence marked untrusted.

## In trigger runs only

`nothing_to_report {note}`: turn-ending; the run delivers nothing and the note goes into the next
summary. The only trigger tool offered in a trigger run.
- `test_trigger` refuses a trigger awaiting approval (`awaiting_approval`).
