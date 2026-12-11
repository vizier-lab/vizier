# Data model: Home as a Starting Page, and Simpler Agent Setup

Nothing new is stored. Every shape below is built on request from data already kept, or lives only in the browser.

## Waiting item (server, read only)

One thing that needs the person, from `GET /overview/waiting`.

| Field | Type | Notes |
|---|---|---|
| `kind` | `question` \| `secret` \| `failed` | |
| `agent_id` | string | |
| `title` | string | the first question's prompt; the ask's label; or "{Agent} stopped" |
| `detail` | string? | number of questions, the ask's purpose, or the agent's last error |
| `href` | string | the conversation (question, secret) or the agent's Config (failed) |
| `at` | timestamp | when it was asked, or when the agent failed |

- **Sources**: open question sets, open sensitive asks, agents whose health is `failed`.
- **Who sees what**: questions and asks only in the person's own WebUI or app conversations, on agents they can still view. Failed agents only for those allowed `EditConfig`.
- **Order and size**: newest first. The server returns up to 10; Home shows 3, or 2 on a phone (FR-002), with "+N more" when there are more.
- **Ends when**: a set is answered or dismissed, an ask is answered, declined or ends, or the agent runs again.

## Recent conversation (server, read only)

From `GET /overview/recent`. The same fields as today's `ConversationItem`, plus the agent:

| Field | Type | Notes |
|---|---|---|
| `agent_id` | string | |
| `channel`, `kind`, `title`, `place`, `last_activity`, `latest_topic` | as `ConversationItem` | built by the shared code in `service/conversations.rs` |
| `working` | bool | a turn is running |
| `href` | string | where the row opens |

- **Included**: the person's WebUI conversations, and platform chats on agents where they may read platform chats.
- **Left out**: scheduled runs, dreams, triggers, subagents, consultations, side chats, app conversations, and conversations already listed under Waiting.
- **Order and size**: newest activity first, 5 rows. Unread is read on the client from the notifications store.

## Activity rows (server, read only)

Today's `Activity`, read with `all=false`: up to six agent rows, no "All N" row.

## Agent draft (browser only)

What Guided and Custom fill in, kept while moving between them and thrown away on cancel.

| Part | Type | Notes |
|---|---|---|
| `form` | `AgentForm` | today's form; `promptTimeout` defaults to `60m` |
| `addons` | list of `{ kind, name, settings }` | added before creation, created after the agent |
| `selfManage` | `{ addon, channel, mcp }` booleans | all `false` by default |
| `origin` | `guided` \| `custom` | where Cancel and Back return |

Validation is `problems(form, …)` as today, plus each addon's declared required fields.

- **Moving between them**: Guided → Custom carries everything. Custom → Guided is not offered, because Custom can hold settings Guided has no field for.
- **On create**: the agent, then the self-management grants that are on, then each addon in order. A failure after the agent exists is shown on that piece, and the agent stays.

## Config page state (browser only)

| Part | Notes |
|---|---|
| `saved` / `form` | as today; Save is shown while they differ |
| `grants` / `savedGrants` | self-management; saved with `setGrant` per changed family |
| `restarts` | `configChanged(form, saved)`: the save bar says whether saving restarts the agent |

Leaving with unsaved changes asks first, through `useBlocker` and `beforeunload`.

## Handoff from Home (browser only)

`{ agentId, topicId, text, attachments, spoken }`, held in memory until that conversation's socket opens, then sent once and cleared. It is not kept across reloads.
