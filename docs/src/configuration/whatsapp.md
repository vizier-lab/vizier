# WhatsApp

> **This is not Meta's official API.** Vizier links to a WhatsApp account as one of its devices, the
> way WhatsApp Web does, using the [`whatsapp-rust`](https://github.com/oxidezap/whatsapp-rust)
> library. Using it may break WhatsApp's terms of service, and WhatsApp can suspend the number.
> Use a spare number, not the one you cannot afford to lose.

The agent reaches out to WhatsApp, so no public address or webhook is needed. A connection belongs
to one agent, an agent has at most one, and a phone number can be connected only once.

## Setting up

1. Get a number with WhatsApp installed and signed in on a phone.
2. On the agent's **Channels** page, choose **Add connection** → **WhatsApp**, and fill in:
   - **Phone number**: the account to link, with its country code (`6281234567890`).
   - Under **Show advanced**, both optional:
     - **Only answer these numbers**: one per line, with country codes. Left empty, the agent
       answers **anyone** who writes to the number. Use it when the number is also your own
       WhatsApp, so the agent does not reply to your contacts. Do not list the linked number
       itself: the agent ignores what its own account sends.
     - **Read group chats**: off by default.
3. The card shows an eight-character code. On the phone, open **WhatsApp › Linked devices ›
   Link a device › Link with phone number instead** and type it.
4. The card changes to *Reading*. Message the number (from an allowed number, if you listed any).

Over the API, create `{"kind": "whatsapp", "name": "WhatsApp", "settings": {"phone_number": "…",
"allowed_numbers": ["…"], "groups": false}}` with `POST /api/v1/agents/{id}/integrations`;
`allowed_numbers` and `groups` are optional, and an empty or missing list (or `"*"`) answers anyone. The
integration's status is `pairing` with the `code` and `expires_at` until the phone is linked. Only
people who may edit the connection are sent the code: everyone else, and the agent's own
integration tools, see the status without it.

Pairing is by code only; there is no QR code.

## When the agent answers

- **Direct messages** from an allowed number: always.
- **Groups**: ignored unless *Read group chats* is on. Then a message from an allowed number that
  mentions the account or replies to it is answered, and their other messages are read silently.
  Messages from numbers that are not allowed are ignored, in groups too.
- **Never**: the account's own messages (including "message yourself"), status updates,
  broadcast lists, newsletters, edits, and messages more than 10 minutes old when they arrive.
  A message sent while vizier was stopped for longer than that is not answered.
- **Chat history** from before pairing is not downloaded.

## Commands

Typed as ordinary messages.

| Command | Description |
|---------|-------------|
| `/ping` | Health check |
| `/connect` | Connect your WhatsApp account to your Vizier user; direct message only (see [Connected Accounts](./channel-identities.md)) |
| `/new` | Start a fresh session |
| `/session [topic_id]` | List sessions or switch (`DEFAULT` = default topic) |
| `/abort` | Abort the current response |
| `/checkpoint` | Checkpoint with handover summary |
| `/lobotomy` | Checkpoint without handover |
| `/thinking` | Toggle thinking output and the activity trail |
| `/queue <text>` | Run the message as a new turn after the current one |
| `/skills`, `/<skill> [input]` | List and run the agent's skills |

WhatsApp has no command menu, so skills are not listed as you type; send `/skills`.

## What to expect compared with Discord and Telegram

| | Discord / Telegram | WhatsApp |
|---|---|---|
| Text, images and files | yes | yes (images, documents, audio and video in; images and documents out) |
| Command menu | yes | no, type the command |
| Skills | yes | yes, by typing |
| Background results posted back | yes | yes |
| Typing indicator | yes | yes |
| Reactions seen by the agent | yes | no |
| Question cards (`ask_question`) | yes | not offered; the agent asks in its reply |
| Side chats (`/btw`) | yes | no |
| `/clear_files` (two steps, then `confirm`) | yes | yes |
| Tools to send or react on its own | yes | no |
| Streaming replies as they are written | no | no |

Replies longer than 4,096 characters are split. Files over 50 MB are not downloaded.

## Health and re-pairing

The connection's state shows on the Channels page, in agent health and in `vizier agent ps`.

- **Pairing**: waiting for the code to be entered. An expired code is replaced; after three unused
  codes the connection is marked failed.
- **Failed, "unlinked"**: the device was removed on the phone. Its keys are deleted.
- **Failed, "temporarily banned"**: WhatsApp restricted the number.
- **Failed, "needs an update"**: WhatsApp refused the client version; upgrade vizier.

To pair again, switch the connection off and on. Changing the phone number discards the old device.
Deleting the connection removes its keys from vizier; also remove the device on the phone under
**Linked devices**.

## Security

The linked device's keys can read and send as the account. They are stored in vizier's database,
[encrypted at rest](./encryption.md) like other credentials: back up the encryption key separately.

Someone who is allowed to message the agent can use everything the agent can do. With no allowed
list, that is anyone who has the number: give it out with care, or list the numbers to answer.

Owners and `agents:manage_all` holders can read the agent's WhatsApp conversations in the WebUI;
someone it is shared with needs the `platform_chats` grant (the Full preset).
