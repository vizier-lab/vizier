# Quickstart: Google Workspace Add-on for Gmail (073)

Two audiences: an operator setting it up for real, and a developer proving it works offline. The second is
the constitution's e2e gate and must pass before the feature is called done.

## A. Operator setup (real Cloud project, ~30–45 min)

Assumes `vizier run` already works and the deployment is reachable over public HTTPS.

1. **Project** — create one in the Google Cloud console. Enable **Gmail API** and **Cloud Pub/Sub**.
2. **OAuth consent** — user type **Internal** (recommended, research D1) or **External**. Add the scopes for
   the mode you want:
   - panel: `openid`, `email`, `…/auth/gmail.addons.current.message.readonly`,
     `…/auth/gmail.addons.current.action.compose`
   - ingestion: the same **plus** `…/auth/gmail.modify`
3. **OAuth client** — type *Web application*, redirect URI
   `https://<your-host>/api/v1/google/connections/oauth/callback`. Note the client id and secret.
4. **Topic** — create `gmail-push`, then grant `roles/pubsub.publisher` to
   `gmail-api-push@system.gserviceaccount.com`. (A domain-restricted sharing policy on the project can block
   this grant; the fix is an organisation policy exception.)
5. **Push subscription** — create a service account `vizier-push`; grant it
   `roles/iam.serviceAccountTokenCreator`; create a **push** subscription on the topic with:
   - endpoint `https://<your-host>/api/v1/google/push`
   - authentication **on**, service account `vizier-push@…`
   - audience `https://<your-host>/api/v1/google/push` (or leave it unset: it defaults to the endpoint)
6. **Configure Vizier** (`contracts/manifest-and-config.md` §1), then restart:

   ```yaml
   vizier:
     google:
       enabled: true
       mode: ingest
       public_url: https://<your-host>
       client_id: <id>.apps.googleusercontent.com
       client_secret: ${GOOGLE_CLIENT_SECRET}
       pubsub:
         topic: projects/<project>/topics/gmail-push
         audience: https://<your-host>/api/v1/google/push
         service_account: vizier-push@<project>.iam.gserviceaccount.com
   ```

7. **Install the add-on** — render the manifest and register it:
   ```sh
   node scripts/google-manifest.mjs \
     --public-url https://<your-host> \
     --logo https://<your-host>/integrations/kinds/gmail/icon > /tmp/addon.json
   ```
   Marketplace SDK → **HTTP Deployments** → paste `/tmp/addon.json` → visibility **Private** (your domain,
   recommended) or **Unlisted** → save → install for yourself in Gmail.
8. **Connect** — Vizier → Settings → Integrations → Google → **Connect Google account** → approve → pick the
   agent. The card reads "watching" with an expiry.
9. **Prove it** — send the mailbox an email from another account. Expect: one notification in Vizier, one
   conversation for the thread, and — with `policy: draft` — one draft in Gmail, unsent.
10. **Prove the panel** — open any message in Gmail, open the Vizier add-on, press **Summarise**, then
    **Draft a reply**.

## B. Developer verification (offline, dummyplug)

No Google account and no network. A local stub stands in for Gmail, the token endpoint and the JWKS, and a
signed push is posted by hand. Everything else is the real binary.

### B0. Build and configure

```sh
cargo build -p vizier --features vizier/addon-gmail        # or the binary's full feature set
cp /tmp/vizier-073.yaml .                                  # the file below
```

```yaml
vizier:
  google:
    enabled: true
    mode: ingest
    distribution: own_client
    public_url: http://localhost:9999
    client_id: test-client
    client_secret: ${GOOGLE_CLIENT_SECRET}
    pubsub:
      topic: projects/test/topics/gmail-push
      audience: http://localhost:9999/api/v1/google/push
      service_account: push@test.iam.gserviceaccount.com
    endpoints:
      api_base: http://127.0.0.1:9911
      token_url: http://127.0.0.1:9911/token
      jwks_url: http://127.0.0.1:9911/jwks
```

### B1. Start the stub and Vizier

```sh
cargo run -p vizier-core --example google_stub -- --port 9911 &   # tests' fake: JWKS, history, messages, drafts
GOOGLE_CLIENT_SECRET=test cargo run -p vizier -- run -c /tmp/vizier-073.yaml
```

The stub prints the mailbox it serves (`dana@acme.com`), the key id it signs with, and every call it
receives, so every assertion below is checkable from its log.

### B2. Seed a connection (no browser)

```sh
curl -s -X POST localhost:9999/api/v1/google/oauth/start -H "Authorization: Bearer $TOKEN" \
  -d '{"mode":"ingest","agent_id":"<agent>"}' | jq -r .data.url   # → go through the stub's /authorize
curl -s "http://127.0.0.1:9911/authorize?state=<state>&code=test"   # stub completes the callback
curl -s localhost:9999/api/v1/google/connections -H "Authorization: Bearer $TOKEN" | jq
# expect: watch_state "watching", email "dana@acme.com", history_kind null
```

### B3. The push path

```sh
curl -s -X POST localhost:9999/api/v1/google/push \
  -H "Authorization: Bearer $(python3 scripts/google-test-token.py)" \
  -H 'Content-Type: application/json' \
  -d '{"message":{"data":"'$(printf '{"emailAddress":"dana@acme.com","historyId":"901"}' | base64 -w0 | tr '+/' '-_' | tr -d '=')'","messageId":"m-1","publishTime":"2026-12-03T09:00:00Z"},"subscription":"projects/test/subscriptions/gmail-push"}'
# expect: {"status":200,...} and one google_push_delivery row, outcome "accepted"

curl -s -X POST localhost:9999/api/v1/google/push … -d '<same body>'      # same messageId
# expect: 200 with duplicate; still ONE delivery row, ONE event, no second turn

curl -s -X POST localhost:9999/api/v1/google/push -d '{"message":{"data":"…","messageId":"m-2",…}}'   # no Authorization
# expect: 401, and the stub received no Gmail call
```

### B4. The agent side, with dummyplug

With an agent on the `dummyplug` provider and the Gmail integration attached:

| Step | Send | Expect |
|---|---|---|
| T1 | `tools` | the catalogue lists category `gmail` with `gmail_read_thread`, `gmail_search`, `gmail_list_labels`, `gmail_create_draft` |
| T2 | `gmail_create_draft` | the sample request is echoed, and the stub's log shows one `POST /gmail/v1/users/me/drafts` with `threadId` set |
| T3 | `gmail_create_draft` again, same request id | the stub shows `PUT /drafts/{id}`, and `google_draft` still has one row |
| T4 | `gmail_read_thread` | the echoed result contains the stub's message text, and `attachments[0].name` is `terms.pdf` with **no** bytes |
| T5 | `gmail_create_draft` with a thread id not matching `in_reply_to` | result `{"status":"thread_mismatch"}` |

### B5. The card path

```sh
curl -s -X POST localhost:9999/api/v1/google/addon \
  -H "Authorization: Bearer $(python3 scripts/google-test-token.py)" \
  -d '{"gmail":{"messageId":"18c1","threadId":"18c0"},"authorizationEventObject":{"userOAuthToken":"test"}}' | jq .
# expect: C2 contextual card, header title = the agent's name, subtitle contains the subject
```

Then `{"commonEventObject":{"parameters":[{"key":"action","value":"summarize"}]}, …}` → C3 (working) with a
`turn` id; the same request with `action=refresh` → C4 (answer), and **no second turn started** (the stub and
the conversation show one).

### B6. Health and failure

| Step | Action | Expect |
|---|---|---|
| H1 | Stop the stub, wait for a renewal tick | connection `failed`, one error, no crash; Vizier still serves the WebUI |
| H2 | Revoke in the stub (`POST /revoke`) and renew | `needs_authorisation`, exactly one notification, no further calls |
| H3 | Reconnect | history reconciled from the stored position; the stub's `messagesAdded` gap is ingested once |
| H4 | Set the stored `history_id` to `0` and ask for a resync where the stub answers 404 | one full sync, `history_kind = full`, `recovered_count` > 0, then incremental |
| H5 | Send a push with `historyId` lower than stored | 200 `stale`, cursor unchanged |
| H6 | Send a push for `nobody@acme.com` | 200 `unknown_mailbox`, no retry loop, no error status |

### B7. What must never appear

```sh
RUST_LOG=trace cargo run … 2>&1 | grep -E "terms.pdf|Renewal terms|dana@" # only ids and addresses in the
# connection card API are acceptable; no subject, no body, no token anywhere
```

`cargo test -p vizier-core --no-default-features --features addon-gmail` must pass on its own (flag rule),
and `cargo test --workspace` must be unaffected when the flag is off.
