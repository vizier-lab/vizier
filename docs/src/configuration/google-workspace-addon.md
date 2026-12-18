# Google Workspace addon

The **Google Workspace** addon connects one Google account to an agent. It lets the agent read and
draft Gmail, read Calendar events, and read Google Drive, Docs and Sheets files — each only when its
switch is on — and it adds the **New Gmail message** trigger kind.

Vizier does not ship its own Google OAuth client and runs no Google Cloud project for this feature.
You bring a client from your own Cloud project; the steps below take about ten minutes. One account
is connected per agent. The client secret and refresh token are encrypted at rest and only ever
shown masked.

## What it does

- **Gmail** (`gmail`, on by default): `google_workspace_gmail_search`,
  `google_workspace_gmail_read_message`, `google_workspace_gmail_read_thread`,
  `google_workspace_gmail_create_draft` and `google_workspace_gmail_reply_draft`. The agent can
  search, read messages and threads, and create or reply with a **draft**. There is no send tool and
  nothing can send mail in this version.
- **Calendar** (`calendar`, off by default): `google_workspace_calendar_list_events` and
  `google_workspace_calendar_free_busy` (read-only).
- **Drive, Docs and Sheets** (`drive`, off by default): `google_workspace_drive_search` and
  `google_workspace_drive_read` (read-only; a Doc is exported as Markdown, a Sheet as CSV, Slides as
  text, and other files can be saved as a session file).
- **New Gmail message** trigger (`google_workspace_gmail`): a new message in a watched label starts an
  unattended run. Polling is the default; push and pull through Google Cloud Pub/Sub are optional.

Every message body and file read from Google is fenced as untrusted data, and the tools' descriptions
say so.

## 1. Create a Cloud project and enable the APIs

1. Open the [Google Cloud console](https://console.cloud.google.com/) and create a project (or pick an
   existing one). The Pub/Sub topic below is easiest in the same project.
2. Under **APIs & Services → Library**, enable the APIs for the services you will switch on:
   - **Gmail API** for Gmail;
   - **Google Calendar API** for Calendar;
   - **Google Drive API**, **Google Docs API** and **Google Sheets API** for Drive, Docs and Sheets
     reads (all three are needed for the Drive switch's exports).
3. Only if you want push or pull delivery, also enable **Cloud Pub/Sub API** and create the topic and
   subscription in [Pub/Sub later](#optional-push-and-pull-through-pubsub).

Nothing is enabled for a service you keep switched off, and those scopes are never requested.

## 2. Configure the OAuth consent screen

Under **APIs & Services → OAuth consent screen**:

1. Choose **External** for a personal Gmail account, or **Internal** for a Google Workspace
   organisation.
2. Fill in the app name, user support email and developer contact. You can keep the app in
   **Testing** while you try it.
3. Add the scopes the switches need. You may add all of them, or only the ones you will use:

   | Switch | Scopes the addon requests when on |
   |---|---|
   | Always (account address) | `openid`, `https://www.googleapis.com/auth/userinfo.email` |
   | Gmail | `https://www.googleapis.com/auth/gmail.readonly`, `https://www.googleapis.com/auth/gmail.compose` |
   | Calendar | `https://www.googleapis.com/auth/calendar.readonly` |
   | Drive, Docs and Sheets | `https://www.googleapis.com/auth/drive.readonly`, `https://www.googleapis.com/auth/documents.readonly`, `https://www.googleapis.com/auth/spreadsheets.readonly` |
   | Pub/Sub pull (advanced) | `https://www.googleapis.com/auth/pubsub` |

4. While the consent screen is in **Testing**, add the Google account you will connect as a **test
   user**. Google expires refresh tokens issued by a Testing app after **7 days**, so for long-lived
   use either publish the app or use an Internal (Workspace) app.
5. **Publishing and verification.** Google classifies the Gmail read/compose and Drive read scopes as
   **restricted** and the Docs/Sheets scopes as **sensitive**; the Calendar scope's classification is
   shown in your own Cloud console. For personal use, Testing (with yourself as a test user) or an
   Internal app is the usual path. If other people will use your client, Google's app verification
   and, for restricted scopes, its security assessment apply — that is the cost of bringing your own
   client, and nothing in Vizier depends on it. Until the app is verified, Google shows the usual
   "unverified app" warning; use **Advanced → continue** only for a client you created yourself.

## 3. Create the OAuth client

Under **APIs & Services → Credentials → Create credentials → OAuth client ID**:

- **Server edition:** choose **Web application**. Under **Authorized redirect URIs** add exactly
  `{base_url}/api/v1/integrations/oauth/callback`, for example
  `https://vizier.example.com/api/v1/integrations/oauth/callback`. The server's `base_url` must be
  set to the same address (`vizier.base_url` in the config file, `VIZIER_BASE_URL`, or `--base-url`).
  Without a `base_url` the Connect action refuses with "a public base URL is required".
- **Desktop app edition:** choose **Desktop app**. The desktop uses a loopback redirect
  (`http://127.0.0.1:<port>/api/v1/integrations/oauth/callback`) served by its own in-process
  server; no second listener is started and you do not need to register a fixed port.

Copy the **client ID** and **client secret**. Treat the secret as a password: it can be rotated in the
Cloud console and replaced in Vizier by pasting the new value and saving.

## 4. Add the addon and connect

1. Open the agent, then **Connections → Addons**, and add **Google Workspace**.
2. Paste the **OAuth client id** and **OAuth client secret**. Turn on the services you want (Gmail is
   on by default; Calendar and Drive are off). Leave **Optional checks** folded unless you need them:
   **Pull a Pub/Sub subscription** and **Allow sending mail** (the latter is recorded but does
   nothing in this version; there is no send tool).
3. Save the addon. Its card then shows **Connect**.
4. Press **Connect**. Vizier opens Google's consent screen in a new browser tab/window naming only the
   scopes of the switches you turned on. Approve it; the callback page says "Google Workspace is
   connected. You can close this window." The card polls the integration until it is `running` (or
   `needs_attention`) and then shows the connected account address.

After connecting you can press **Connect** again at any time to reconnect, replace the account or grant
a newly switched-on service's scopes. Removing the addon removes its tools; the stored client and
refresh token go with it.

## 5. The service switches

Switching a service on after a connection does **not** silently widen the grant. On the next save
Vizier notices that the new scopes are not in the account's `granted_scopes`, marks the addon
**Needs attention** with the reason `consent_required`, and offers only the services already granted
until you press **Connect** again. That Connect asks for the new service's scopes only (the previously
granted ones stay), and clears the mark when it returns.

Turning a service off removes its scopes from the next consent request and removes its tools from the
next turn.

## 6. When the addon needs attention

The card, the dialog and the API carry a durable attention mark with one of four fixed codes. The
sentence beside it is fixed; Google's error text is never echoed. The addon's tools are withheld
while attention is set (or, for `consent_required`, only the services lacking consent). Press
**Connect** after fixing the cause.

| Reason | What it means | What to do |
|---|---|---|
| `invalid_grant` | Google refused the grant during refresh or an API call — it was revoked, expired (Testing apps expire after 7 days) or the password changed | Press **Connect** and sign in again |
| `consent_required` | A service was switched on whose scopes were not granted | Press **Connect** and approve the new scope |
| `account_mismatch` | The token belongs to an account different from the connected one | Press **Connect** with the intended account |
| `client_rejected` | Google refused the OAuth client id or secret | Check the client id/secret in the dialog, fix them, and press **Connect** |

A transient failure — a 403 quota refusal, 429, 5xx or a network error — is not attention; the tool
call reports `rate_limited`/`transient` and the trigger backs off.

## 7. The New Gmail message trigger

On the agent's **Triggers** page, create a trigger with kind **New Gmail message**. Its settings:

| Setting | Default | Meaning |
|---|---|---|
| Labels to watch | `INBOX` | Gmail label ids or names, one per line; at least one |
| Gmail query filter | empty | Gmail search syntax, combined with the labels |
| Include the body | off | Include the message body (plain text or converted HTML), capped at 8 KiB |
| Mark messages read | off | Not available in this version: turning it on is refused, because no modify permission is requested |
| Delivery | `auto` | `auto`, `push`, `pull` or `poll`; see below |
| Pub/Sub topic | empty | `projects/P/topics/N`; required for `push` and `pull` (under **Optional checks**) |
| Pub/Sub subscription | empty | `projects/P/subscriptions/N`; required for `push` and `pull` |
| Push audience | empty | Audience Google signs for; defaults to `{base_url}/api/v1/hooks/{trigger id}` |
| Push service account | empty | Service-account e-mail that signs the push; required for `push` |
| Seconds between polls | `300` | Poll interval, at least `60` |

**`auto` resolves in this order:** if `base_url` is set and a topic, subscription and push service
account are set, the trigger uses **push**; otherwise, if a topic and subscription exist and the addon's
**Pull a Pub/Sub subscription** switch has the `pubsub` scope, it uses **pull**; otherwise it
**polls**. An explicit mode is checked when you save it and falls back to polling if its setup
disappears.

A poll pass reads Gmail history from the stored cursor (from a new trigger's first pass, which records
the current position without replaying old mail), takes at most 10 new messages and at most 100 API
calls, and admits each message once with delivery id `gmail:<message id>`. A payload carries the
account, message and thread ids, From/To/Subject/Date, labels, snippet, attachments as name and size,
and the body only with **Include the body**. It never carries raw MIME or attachment bytes, and the
run receives it fenced as untrusted data. If Gmail no longer accepts the cursor (history can expire in
hours), Vizier resets to the current position and the next payload carries
`"resync": "history_expired"`; it does not invent or back-fill missed messages.

If the addon is revoked during a pass, the trigger stops and the integration is marked
`needs_attention`; reconnecting lets the trigger resume from the same cursor.

## Optional: push and pull through Pub/Sub

Polling needs no Cloud Pub/Sub setup, but a pass runs on its interval. Push gets a run started as soon
as Gmail notifies; pull fetches without needing a public URL.

### Push

1. In the same Cloud project, create a Pub/Sub **topic**, for example
   `projects/my-project/topics/gmail-push`.
2. On the topic's **Permissions**, add `gmail-api-push@system.gserviceaccount.com` with the
   **Pub/Sub Publisher** role. Gmail needs this grant to publish notifications.
3. Create a **push subscription** on that topic:
   - endpoint: `{base_url}/api/v1/hooks/{trigger id}` — the trigger page shows the trigger's address;
   - enable **Authentication** with a service account in the same project. Note that account's e-mail
     as **Push service account** in the trigger;
   - the audience is the endpoint URL by default (or a custom value, which must match the trigger's
     **Push audience**). Google sends an OIDC JWT in the `Authorization: Bearer …` header.
4. In the trigger's settings set **Delivery** to `push` (or `auto`), the **Pub/Sub topic**,
   **Pub/Sub subscription** and **Push service account**, then save. The addon must be connected and
   `base_url` must be set. The source registers Gmail's `users.watch` on the topic on activation/start.

Vizier verifies every push: RS256 signature against Google's JWKS
(`https://www.googleapis.com/oauth2/v3/certs`), issuer (`accounts.google.com` or
`https://accounts.google.com`), audience (the trigger's **Push audience**, or the hook URL by default),
exact service-account e-mail, `email_verified`, expiry and Google's one-hour token-age limit. Any
failure — and a push when no keys are cached yet (fail closed) — is answered with the same `404` an
unknown hook gets, and nothing is recorded; Pub/Sub retries. A valid notification is decoded, checked
against the connected account, recorded as an ignored delivery (`pubsub notification`) and wakes the
source; the history read produces the run, never the notification itself, so a notification never
starts an empty run and a replay is a duplicate.

### Pull

1. Create a **pull subscription** on the topic instead of a push one.
2. On the addon, open **Optional checks**, turn on **Pull a Pub/Sub subscription** and press
   **Connect** so the `pubsub` scope is granted.
3. Set the trigger's **Delivery** to `pull` (or `auto` with no push service account), and give the
   topic and subscription. Vizier calls `subscriptions.pull` (up to 10 at a time), reads history and
   acknowledges only after the messages are admitted; if the history read fails, nothing is
   acknowledged and Pub/Sub redelivers.

## Limits and behaviours to know

- **Watch:** a Gmail watch lasts at most **7 days**. Vizier renews it when under 24 hours remain
  (roughly daily) and stops it when the trigger is deactivated or stops using push. A failed renewal
  is a trigger error with backoff, not an integration attention mark.
- **History cursor:** may be valid from hours to at least a week; a `404` resyncs from the current
  mailbox position as described above.
- **Per pass:** at most 10 messages, 8 KiB of body per message, 100 API calls. The poll floor is 60
  seconds; the default is 300 seconds.
- **Quotas:** Gmail allows 6,000 units/minute/user (1,200,000/minute/project); typical costs are
  `users.watch` 100, `history.list` 2, `messages.list` 5, `messages.get` 20 (60 for a full body). A 403
  quota refusal pauses the pass with backoff and never marks the integration as needing attention.
  Calendar allows 10,000 requests/minute/project and 600/minute/user; Drive allows 325,000
  units/minute/user.
- **Duplicates:** a message id is remembered for 24 hours by the delivery table and as
  `gmail:<message id>` across push, pull and poll, so one Gmail message starts at most one run per
  trigger.
- **Secrets:** client secret and refresh token are encrypted at rest (see
  [Encryption at Rest](./encryption.md)), masked in every API response and never logged; access tokens
  live in memory only and are not written to disk. One account is connected per agent.

## Builds without it

The addon and its trigger sit behind the `addon-google-workspace` flag of `vizier-core`, on in every
release build. See [Build Flavours](./build-flavours.md).
