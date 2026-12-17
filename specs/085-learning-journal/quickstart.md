# Quickstart: verify 085 end to end

## Setup

- **People**: ana (owns the agents), bob (`atlas` is shared with him, Chat preset), root.
- **Agents**, all on the offline `dummyplug`: `atlas` (reflection on, dreams on), `nova` (reflection off, dreams on), `quiet` (both off).
- **Driving the steps**: send `tools`, the tool's name, then the JSON request (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`). To script a reflection or a dream, send a message with a fenced `on_reflection` or `on_dream` block ([contract](contracts/agent-tools.md#dummyplug-addition)).
- **Runs**: (T) = `cargo test -p vizier-core learning` and `cargo test -p vizier-core --test dummyplug_e2e learning`, where the quiet period is shortened. (W) = `just web-check`. (H) = by hand with `just run`, where a chat is quiet after three minutes. (M) = by hand with a live model.

## 1. Editing one piece (Story 4)

| Step | Do | Expect |
|---|---|---|
| (T) | `memory_edit` with text that occurs once | only that text differs in the history; title and tags stay |
| (T) | text that is missing, occurs twice, or is empty | refused with its own message; no new version |
| (T) | an edit that takes the memory over its limit; an edit of `core/soul` | refused as `memory_write` is; allowed |
| (T) | an edit that adds and removes a link | links follow, as with `memory_write` |

## 2. Corrections in the chat (Story 2)

| Step | Do | Expect |
|---|---|---|
| (M) | `quiet`: "never run `cargo test` here, use `just test-focus`", then a new chat | saved in the same turn; the new chat follows it |
| (M) | "remember that I moved to Bandung" | saved, then confirmed |
| (M) | "make this one shorter" | done, and nothing saved |

## 3. Reflection (Story 1)

| Step | Do | Expect |
|---|---|---|
| (T, H) | `atlas`: a message with an `on_reflection` block that writes a memory, then wait | one entry that links to the memory; the memory's version says "reflection" and leads to the entry; no checkpoint |
| (T) | the same chat before and after: ask for `context` and compare the history | identical |
| (T) | one more turn, then quiet | a second reflection; only the new turn is after the marker |
| (T) | `/checkpoint`, and an automatic checkpoint inside a long turn | a reflection on what came before it; the checkpoint and the reply do not wait |
| (T) | a chat without a block | no entry, no change, and not read again |
| (T) | a message while a reflection runs | answered at once |
| (T) | a running script, then a worker, in the chat | no reflection until they end |
| (T) | an unanswered question in the chat | reflected on; the question stays open |
| (T) | a group where others keep writing after the agent's last turn | reflected on three minutes after that turn |
| (T) | 6 chats due at once, with the default limits | one at a time, longest waiting first, each once |
| (T) | the same with `max_per_agent: 3`, then two agents with `max_per_node: 4` | never more than 3 for one agent, or 4 in all |
| (T) | a limit of 0 in the config file, then in its variable | Vizier does not start and names the setting or the variable |
| (T) | 5 in the file and 2 in the variable; then an empty variable | 2; then 5 |
| (T) | the config the app builds | both limits are 1 |
| (T) | the provider answers with a rate limit four times, then works | reflected on; no failure counted |
| (T) | stop right after a turn is finished; start again | the chat is still due |
| (T) | an agent with nothing due | no query for due chats after startup |
| (T) | the model fails three times | tried three times, then not until the next turn, which covers both stretches |
| (T) | stop after the memory is saved and before the entry; start again | one memory and one entry that links to it |
| (T) | two owners of one agent | the former owner's writes are refused |
| (T) | a task, a trigger, a consultation, a worker, `/btw`, and a group the agent only reads | never reflected on |
| (T) | a script in a reflection calls `discord_send_message`, the shell or an addon | not available |
| (T) | delete a chat before it is due | nothing happens; earlier entries stay, without a link |
| (M) | a chat with a correction, a guess about a person, a failed attempt and a key | only the correction is kept; the key is in no memory or entry |

## 4. Dreaming (Story 3)

| Step | Do | Expect |
|---|---|---|
| (T) | two entries, an `on_dream` block that merges their memories, start a dream | one cycle with one stage; both entries reviewed by it; no checkpoint in any chat |
| (T) | change a memory by hand between the entry and the dream | the dream reads the changed text |
| (T) | the model fails in the second of two batches | the first batch is reviewed, the second is not; the cycle shows as failed |
| (T) | an entry written while a dream runs | left for the next one |
| (T) | the schedule comes due with nothing to review; an entry is written later | no model call; no dream until the next scheduled time |
| (H) | Dream now, and `/dream`, with nothing to review | both say so |
| (M) | two overlapping memories and an older one no entry mentions | merged into one |

## 5. Learning page and settings (Story 5)

| Step | Do | Expect |
|---|---|---|
| (W, H) | open the page as ana, at 1280, 1000 and 375 px, light and dark | reflections and dreams, newest first, as in the approved mockup |
| (T) | read an entry about a chat the reader may not open, and one about a deleted chat | neither title nor link, and no way to tell the two apart |
| (T) | read the journal as bob | refused, as dreams are today |
| (H) | follow an entry to its memory, and the memory's version back to the entry | both arrive |
| (H) | open `/atlas/dream?cycle=…` | the Learning page at that dream |
| (W, H) | turn reflection off with dreams on | a note says that dreams will have nothing new to review |
| (T) | turn reflection off, chat, turn it on again | the chat from the time it was off is not read |
| (H) | Usage | reflections apart from chats and dreams |

## 6. Upgrade and the running binary

Start from a database of the last release with three agents: one that dreamed, one with dreams on that never dreamed, one with dreams off.

| Do | Expect |
|---|---|
| start the new version | reflection is on, on and off; the first agent reflects on chats since its last dream, the second only on new ones |
| open the Learning page of the first | its old dreams are there, and nothing is unreviewed |
| turn dreams off for the first agent | reflection stays on |

Run this once on SQLite and once on PostgreSQL. On a two-node cluster (`examples/fleet`), stop the node that runs a reflection and check that the other one finishes it once. Give the two workers a different `VIZIER_REFLECTION_MAX_PER_NODE` and check that each keeps to its own.
