# Contract: `react_to_message`

Direct tool (called by the model itself, not from a script), offered in personal conversations.

## Description (read by the model)

> Put an emoji on a message your person sent, or take yours back. Use it when a reaction says
> something on its own: you saw it, you are on it, it is done, it is good news. Do not react to
> every message, and do not react in place of an answer they need. After reacting you may carry on
> working, reply, or end your turn with no text if the reaction is the whole answer.

## Input

| Field | Type | Meaning |
|---|---|---|
| `emoji` | string, required | one emoji |
| `remove` | bool, default false | take back your own reaction |
| `sent_at` | string, optional | the `sent_at` of the message, as its frontmatter shows it; omit for the message that started this turn |

## Output

Always a result, never a thrown error.

| `status` | When | Also |
|---|---|---|
| `ok` | added, removed, or already so | `sent_at`, `emoji`, `removed` |
| `no_message` | `sent_at` omitted and no person's message started the turn | `message` |
| `not_found` | no message of theirs in this conversation has that `sent_at` | `message` |
| `not_an_emoji` | empty, over 64 bytes, or holds letters or spaces | `message` |
| `unavailable` | not a personal conversation | `message` |
| `failed` | the write failed or was refused by the fence | `message` |

Several calls in a turn are allowed. The tool does not end the turn.
