# Channels

Vizier exposes agents over four channels. The HTTP channel is process-wide and configured in `.vizier.yaml`; Discord, Telegram and [WhatsApp](./whatsapp.md) are **per agent** — each agent owns its own bot token, or its own linked WhatsApp number. Bot tokens are encrypted at rest; back up the workspace key separately — see [Encryption at Rest](./encryption.md).

![Connections → Channels](../images/channels.png)

Add a Discord, Telegram or WhatsApp connection from the agent's **Channels** (agent menu → Connections) page. The sections below explain what each platform needs. An administrator can [turn a platform off for every agent](./install-integrations.md).

### Reading what was said there

A connected channel opens a page with two tabs. **Settings** holds its token or number and the switch. **Conversations** lists every channel or chat the agent has talked in, newest first, to read but not to answer. Search looks through messages, and on Discord and Telegram through channel and server names too; on Discord you can also narrow the list to one server, and pin the ones you check often. Names come from the platform and are looked up as the page opens, so on an agent with hundreds of channels some may be missing from a first search.

Consultations from other agents are listed under **Other agents** on the same page. Someone who may read the agent's platform chats but not manage its connections sees only the conversations.

## HTTP (REST + WebSocket + WebUI)

```yaml
vizier:
  channels:
    http:
      port: 9999
      jwt_secret: "${VIZIER_JWT_SECRET}"
      jwt_expiry_hours: 720           # default 30 days
      ws_idle_timeout_secs: 300       # default 5 minutes
```

| Field | Default | Description |
|-------|---------|-------------|
| `port` | `9999` | Listens on `0.0.0.0:<port>` |
| `jwt_secret` | `${VIZIER_JWT_SECRET}` | Signing secret for login tokens (JWTs) |
| `jwt_expiry_hours` | `720` | Lifetime of login tokens |
| `ws_idle_timeout_secs` | `300` | Idle WebSocket connections are closed after this many seconds (ping/pong keeps them alive) |

CLI overrides: `--port`, `--ws-idle-timeout`. Docker: `VIZIER_PORT`, `VIZIER_WS_IDLE_TIMEOUT`.

What the HTTP channel serves:

| Path | What |
|------|------|
| `/` and static assets | The bundled WebUI (`webui/build/client/`) |
| `/api/v1/...` | REST API — see [REST API](../api-integration/rest-api.md) |
| `/api/v1/agents/{id}/channel/{channel_id}/topic/{topic_id}/chat` | WebSocket chat |
| `/swagger` and `/openapi.json` | Swagger UI / OpenAPI spec |

CORS is fully open (`Any` origin), so a separately hosted frontend can talk to the API directly.

### Authentication

- **Login**: `POST /api/v1/auth/login` → JWT. Send as `Authorization: Bearer <jwt>`.
- **API keys**: created in **Settings → API keys** (or `POST /api/v1/auth/api-keys`). Keys look like `vk_…` and are sent as `Authorization: ApiKey <key>`.
![Settings → API keys](../images/api-keys.png)

- **WebSocket**: pass the JWT as `?token=<jwt>` (browsers can't set headers on WS upgrades).

### First run

On a fresh database `GET /api/v1/auth/setup-status` returns `{ "needs_setup": true }` and the WebUI redirects to `/onboarding`, which calls `POST /api/v1/auth/setup` to create the first user. That user is assigned the built-in `superadmin` system role, and the WebUI then opens Home, whose setup guide covers connecting a provider and creating the first agent.

## Discord

Add a **Discord** connection on the agent's **Channels** (agent menu → Connections) page and paste the bot token (create the bot in the Discord developer portal and invite it to your server). Over the API: `POST /api/v1/agents/{id}/integrations` with `{"kind": "discord", "name": "…", "settings": {"token": "…"}}`. The bot connects at once and reconnects whenever the token changes; a rejected token marks only that connection as failed until you replace it.

**When the bot responds**

- Direct messages: always
- Guild channels: only when **@mentioned**. Un-mentioned guild messages are still delivered to the agent as `silent_read` requests, so the agent can follow the conversation; it replies unprompted only with probability `silent_read_initiative_chance` (default `0`).
- Message attachments are downloaded and attached to the request as session files.

**Slash commands** (registered globally by the bot):

| Command | Description |
|---------|-------------|
| `/ping` | Health check |
| `/connect` | Connect your Discord account to your Vizier user; the reply is private (see [Connected Accounts](./channel-identities.md)) |
| `/new` | Start a fresh session (new topic) in this channel |
| `/session [topic_id]` | List sessions, or switch to `topic_id` (`DEFAULT` for the default topic) |
| `/abort` | Abort the agent's current in-flight response |
| `/checkpoint` | Save a checkpoint with a generated handover summary and start fresh context |
| `/lobotomy` | Save a checkpoint **without** a handover — clean break |
| `/thinking` | Toggle streaming the model's thinking output and the activity trail (tool calls) into the channel |
| `/btw message:<text>` | Ask a side question: answered in the channel, visible to everyone, not remembered (see [Side chats](#side-chats-btw)) |
| `/queue message:<text>` | While the agent is working: run the message as a new turn after the current one, instead of adding it to the turn in progress (see [Messages sent while the agent works](#messages-sent-while-the-agent-works)) |

## Telegram

Add a **Telegram** connection the same way, with the token from @BotFather (`"kind": "telegram"`). Same lifecycle as Discord.

**When the bot responds**

- Private chats: always
- Groups: when @mentioned or addressed as `/<bot_username>`; other messages are `silent_read`.

**Commands** (plain-text `/command` messages):

| Command | Description |
|---------|-------------|
| `/ping` | Health check |
| `/connect` | Connect your Telegram account to your Vizier user; direct message only (see [Connected Accounts](./channel-identities.md)) |
| `/new` | Start a fresh session |
| `/session [topic_id]` | List sessions or switch (`DEFAULT` = default topic) |
| `/abort` | Abort the current response |
| `/checkpoint` | Checkpoint with handover summary |
| `/lobotomy` | Checkpoint without handover |
| `/thinking` | Toggle thinking output and the activity trail (tool calls) |
| `/btw <text>` | Ask a side question: not saved, and deleted after 2 minutes of inactivity (see [Side chats](#side-chats-btw)) |
| `/queue <text>` | While the agent is working: run the message as a new turn after the current one (see [Messages sent while the agent works](#messages-sent-while-the-agent-works)) |

## WhatsApp

An agent can be linked to a WhatsApp number as one of its devices. It is unofficial and has limits Discord and Telegram do not: read [WhatsApp](./whatsapp.md) before using it.

## Who sent a message

The agent reads a Discord or Telegram message as sent by the person's Vizier username when their account is [connected](./channel-identities.md), and as `Unregistered User` otherwise, with the platform id and names alongside.

## Messages sent while the agent works

A message you send while the agent is in the middle of a turn **joins that turn**: the agent reads it at its next step (once the tools it is running return, before it decides what to do next) and carries on with it in mind, so a correction such as "no, keep the old token format" lands while it still matters. The turn ends with one reply that answers both. Several messages sent during one step are read together, in the order you sent them.

If the agent is already writing its final answer and takes no further step, your message is not lost: it runs as a turn of its own right after, exactly as before.

To line up a separate task instead, so it waits for the current turn to finish and runs as a new one:

| Where | How |
|-------|-----|
| WebUI (desktop) | **Ctrl+Enter** (**⌘↵** on macOS) instead of Enter. The composer says so while the agent works and you have typed something. |
| WebUI (any size, including a phone) | `/queue <message>` |
| Discord | `/queue message:<text>`, or type `/queue <text>` |
| Telegram | `/queue <text>` |

`/queue` sent while the agent is idle simply starts a turn. `/queue` on its own is answered with how to use it. A skill named `queue` gets no `/queue` command of its own; run it with `/skill queue`.

In the WebUI, a waiting message has a dashed outline and a **Send now** button, whether you sent it with Enter, Ctrl+Enter or `/queue`. Left alone, a plain message is read when the step the agent is on ends. **Send now** has the agent read the message at once, in the same turn:

- A script that is running moves to the background and carries on. The agent is told so along with your message, and gets the script's result when it ends. It has 10 minutes from when it started, or the agent's tool timeout if that is longer.
- A script that needs the turn itself (it is waiting for your answer or using your client's tools, or has already asked you questions) is cut off instead. The agent is told it was interrupted and may run it again. Anything it had already changed stays changed.
- A script in the background can no longer ask you anything or use your client's tools.
- Stop, or `/abort`, also stops every script **Send now** moved, and its result is not delivered. Scripts the agent put in the background itself and subagent workers keep running.
- When a script is cut off, a command in a Docker shell, or a call to an MCP server or client tool, may still finish on its side.

Other queued messages keep their order. A queued `/skill` has no such button, because a skill always starts its own turn. Once the agent reads a message mid-turn, the turn is drawn as its work before your message, your message, its work after, then the reply, the same on reload and in every tab.

Not affected: `/abort` (stops the turn and drops anything waiting), side chats, checkpoints, `/skill` and `/<skill>` commands, recorded voice messages and answers to the agent's questions all keep their place in line. Scheduled tasks, dream cycles and subagent workers have no person in them, so nothing steers them. Messages the agent only reads silently (group messages not addressed to it, Workspace posts that don't mention it) are unchanged.

## Side chats (`/btw`)

`/btw` asks the agent you are talking to a quick, off-the-record question without disturbing the conversation. The agent answers as itself, with the conversation so far as context, then **forgets the exchange**: nothing is written to the conversation's history, title or memory, and the agent has no tools in a side chat, so it cannot act. A side chat is one aside with follow-ups, and ends when you close it or it goes idle. In the WebUI it is a single question and its answer, with no input of its own, under a **/btw** pill above the message box. The answer stays up while you carry on typing. Closing it (**×**, Escape or the pill again) discards it, pill and all, as does leaving the conversation; opening another pill keeps it to come back to.

What "not saved" means depends on the channel:

| | WebUI | Discord | Telegram |
|---|---|---|---|
| Start | `/btw <question>` in the composer | `/btw message:<text>` | `/btw <text>` |
| Who sees it | Only you, in a small floating window | **Everyone in the channel** | Everyone in the chat, until it deletes itself |
| Follow up | Not offered: another `/btw` is a new side chat | Reply to one of its answers | Reply to one of its answers |
| Ends | You close the window (`esc`) | 5 minutes idle, or a restart | 2 minutes idle |
| What remains | Nothing | The messages stay in the channel; the bot forgets the exchange | Nothing: the messages are deleted |

- **Discord asides are public.** Discord cannot reply to a private (ephemeral) message, so the answer is posted in the channel and stays there. Every message the bot posts in a side chat starts with a small marker line so people can tell it is not remembered. Replies to those messages are never passed to the agent as ordinary messages: from the person who started the aside they are follow-ups, from anyone else they are ignored, and after the aside ended they get "This side chat has ended". Want it private? Use the WebUI, or `/btw` in a direct message with the bot.
- **Telegram deletes after 2 minutes of inactivity**, within about 15 seconds of the deadline. Your `/btw` message, your follow-ups and every reply in the exchange are deleted. In a **private chat** the bot can delete both. In a **group** the bot can delete its own messages, but it can delete other people's only if it is an **administrator with the *Delete messages* right**; without it, your own messages stay and the bot says so. Telegram will not let a bot delete a message older than 48 hours.
- **Restarts.** A restart ends every live side chat. On Telegram the bot keeps a small list of chat and message ids waiting for deletion (no text, no names) so that messages are still deleted after a restart; the list is emptied as it goes and is removed with the agent.
- **Limits.** Each question is at most 4,000 characters, and on Discord and Telegram a whole side chat (every question and answer so far) at most 32,000. A full side chat refuses new questions: start a new one. Each person can ask 5 side-chat questions per minute, counted per platform account; the sixth is refused before it reaches the agent.
- **Usage is still counted.** Each answer is a model call, so its tokens show in the agent's usage, under the conversation it was asked beside. The question and answer text are not stored. If you export traces with content capture on, see [Observability](./observability.md#side-chats).
- **Timing.** A side chat waits behind a turn already running in the same conversation, like any message, and fails like any turn if the agent takes longer than its prompt timeout.

The same call is available to other clients as [`POST /agents/{id}/btw`](../api-integration/rest-api.md#side-chat).

## Questions and sensitive input

An agent can ask the people in a conversation structured questions, and ask the person in a WebUI conversation for a credential. The limits and the redaction guarantee are in [Questions and Sensitive Input](./questions.md); this is how each channel shows them.

| | WebUI | Discord | Telegram |
|---|---|---|---|
| Questions | a card in the conversation | one message of buttons, selects and a text-entry form | one message per question, each with an inline keyboard |
| Choose one | radio buttons | buttons (up to 5 options), a select menu (up to 25) | one button per option |
| Choose several | checkboxes | a select menu that allows several | toggle buttons (☐/☑) and **Done** |
| Yes / no | two buttons | two buttons | two buttons |
| Free text | a text field | a button that opens a form | reply to the question's message |
| Submitting | **Submit** / **Dismiss** | **Submit** (sets of several questions) / **Dismiss** | **Submit** (sets of several questions) / **Dismiss** on the last message |
| Sensitive input | a masked dialog | **never offered** | **never offered** |

- **Anyone who can see the conversation can answer.** The first answer wins; a second press on a set that has been answered, dismissed or withdrawn is refused with a short private notice (Discord) or callback notice (Telegram) and starts no turn.
- **Who answered** is recorded as the platform identifies them and shown on the closed question: the message is edited into a record of the answers, and its buttons go.
- **A set a platform cannot hold** (more than four questions on Discord, more than ten on Telegram, a choice with more than 25 options, or text too long for one message) is posted as a **reply form** instead: the questions numbered with their ids, and one line to write per question. Reply to that message with one `id: value` line per question; a wrong line refuses the whole reply and says why, and the set stays open. Nothing is dropped.
- **Answers are text.** An answer is never read as markup or a mention: Discord messages are sent with mentions switched off, and Telegram messages carry no parse mode.
- **A half-made answer is held in memory.** If vizier restarts while someone is part-way through a set of several questions, their ticks are lost but the set is not: its controls still work.
- **Sensitive input never goes through Discord or Telegram.** Those servers would keep the value, so the tool is not offered to an agent in a channel conversation at all; an agent that needs a credential there is told to ask for it another way.

## Sessions and topics

A session is `(agent, channel, topic)`. Each Discord channel / Telegram chat / WebUI `channel_id` has a default topic plus any number of named topics created with `/new`. History is per session. See [Agents → Checkpoints](./agents.md#checkpoints) for how long sessions are compacted.

## Managing tokens at runtime

- **WebUI**: the agent's **Channels** (agent menu → Connections) page
- **API**: `POST|PUT|DELETE /api/v1/agents/{id}/integrations[/{integration_id}]`

Changing a connection never restarts the agent or interrupts a conversation: the old bot connection is dropped and the new one established in the background. A bot token is used by one agent only, and an agent has at most one connection per platform. The token can also be [one of the agent's secrets](./secrets.md#using-a-secret-in-a-connection), `${secret:NAME}`: replace the secret and the bot reconnects with the new token within a few seconds.


## Clearing session files

`/clear-files` on Discord and `/clear_files` on Telegram and WhatsApp remove the current conversation's
transient session files. Both are two-step: send the command to see the count, then
`/clear-files confirm` (or `/clear_files confirm`) within 60 seconds. A clear is refused while a
turn is running or queued. Artifacts are unaffected, and there is no automatic collection.
