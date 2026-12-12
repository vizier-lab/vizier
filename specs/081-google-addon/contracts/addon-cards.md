# Contract: Add-on cards (the Gmail panel)

`POST /api/v1/google/addon` · public · JSON in, `RenderActions` JSON out.

Google calls this URL directly (`addOns.gmail.contextualTriggers[0].onTriggerFunction`), so it carries
Google's `authorizationEventObject.systemIdToken` and, for the message in view, `userOAuthToken`.

## 1. Request we rely on

```json
{
  "commonEventObject": { "hostApp": "GMAIL", "platform": "WEB", "timeZone": { "id": "Asia/Jakarta" } },
  "authorizationEventObject": {
    "systemIdToken": "eyJhbGciOi…",
    "userOAuthToken": "ya29.…",
    "userIdToken": "eyJhbGciOi…"
  },
  "gmail": { "messageId": "18c…", "threadId": "18c…", "accessToken": "ya29.…" }
}
```

Also accepted, for the other triggers: `gmail.composeAction` object fields (`to`, `subject`, `body`) for a
compose trigger, and nothing at all for the homepage trigger.

| Field | Use |
|---|---|
| `systemIdToken` | proves the caller is the add-on deployment (verify `aud` = endpoint, `email` = deployment's service account) |
| `userOAuthToken` / `gmail.accessToken` | the person's own token; used for `users.getProfile` (to identify the mailbox) and for the card's Gmail read/write |
| `gmail.messageId`, `gmail.threadId` | the message in view |
| `commonEventObject.timeZone.id` | display only |

Card actions arrive as a second request with `commonEventObject.parameters`; the values the cards set are
`action` (`summarize` \| `draft` \| `ask` \| `refresh` \| `link` \| `open_draft`), `turn` (a turn id),
`agent` (an agent id) and `q` (the free-text question, from a text input).

## 2. Response shape

The only envelope used:

```json
{ "renderActions": { "action": { "navigations": [ { "pushCard": { "card": { /* Card */ } } } ] } } }
```

A card is:

```json
{
  "cardId": "vizier.context",
  "header": { "title": "Archivist", "subtitle": "Acme renewal — Dana Whitfield", "imageUrl": "…" },
  "sections": [ { "widgets": [ { "textParagraph": { "text": "…" } } ] } ],
  "fixedFooter": { "primaryButton": { "text": "Summarise", "onClick": { "action": { "function": "https://…/addon", "parameters": [ { "key": "action", "value": "summarize" } ] } } } }
}
```

Rules: at most 6 widgets per card is our own cap (Google allows 100); every `textParagraph` is capped at
2,000 characters with an ellipsis; images are only from the deployment's own public icon URL; no HTML.

## 3. The six cards

### C1. Not linked

Shown when `users.getProfile` resolves to an address with no connection.

- Header: "Vizier", subtitle "Not connected".
- One paragraph: what linking gives, one sentence.
- One text input + button: **Link this mailbox** → a code and the URL `<base>/connect/google#<code>`.
- Footer: **Open Vizier** (link).

No Gmail content is read before this card's action completes (FR-008).

### C2. Contextual (message open)

- Header: agent name + subject; subtitle `from` name.
- Section: last 3 messages of the thread (sender + first line), the agent's category hint.
- Buttons: **Summarise**, **Draft a reply** (opens a text input for the instruction), **Ask** (text input).
- Footer secondary: "Decision: drafts only".

### C3. Working (a turn is running)

- Paragraph: "Archivist is reading the thread…" + the question asked.
- Footer: **Refresh** with `action=refresh&turn=<id>`.
- If the add-on budget is about to expire, this card is returned immediately rather than waiting.

### C4. Answer

- Paragraph: the answer, truncated to the card cap, with a "show the rest in Vizier" link when cut.
- Footer: **Ask again**, **Draft a reply**; if a draft was made, **Open draft**.

### C5. Draft ready

- Paragraph: the draft's first 300 characters + "unsent, in this thread".
- Footer: **Open draft** (`openLink` to the Gmail deep link), **Regenerate** (`action=draft` with the same
  instruction; updates the same draft, never a second one).

### C6. Homepage

- Header: "Vizier", subtitle: the agent and its mailbox state.
- Section: up to 5 threads with activity, each a `decoratedText` with subject + when, opening that thread.
- Footer: connection state line ("watching, renewed 2 h ago" / "needs authorisation" / "not connected").

### C7. Compose

- Only when `mode=panel` or `ingest`; the compose trigger calls with the draft's current fields.
- Paragraph: "Vizier can draft this from the thread below."
- Button: **Draft with Vizier** → returns an `UpdateDraftActionResponse` for the **active** draft when the
  person is editing one, otherwise a `ComposeActionResponse` that creates a draft (never a send).

## 4. Errors

A card never contains a model error, a stack trace, a URL with a token, or mail content that was not asked
for. A failed action renders C3 with one sentence ("Vizier could not answer just now") and a **Try again**
button, and the failure is recorded on the connection.

## 5. Identity mapping

`users.getProfile` (called with the request's user token) → `emailAddress` → `google_mailbox.email` →
`integration` → agent and owning person. The mapping is re-read on every request (no cache), so unlinking
applies to the next card. A card request never trusts a person or agent id sent by the client.
