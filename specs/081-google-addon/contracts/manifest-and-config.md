# Contract: manifest, configuration, and the setup page

Three artifacts, one source of truth: the operator's own Cloud project.

## 1. Configuration (`vizier.google`)

Read once at startup (seed config, like every other section); secrets come from `${ENV}` expansion, never
from a file committed to the repository.

```yaml
vizier:
  google:
    enabled: true
    distribution: own_client        # own_client | private_listing | public_listing (reported, not enforced)
    mode: ingest                    # panel | ingest — the deployment's ceiling
    public_url: https://vizier.example.com
    client_id: 1234567890-abc.apps.googleusercontent.com
    client_secret: ${GOOGLE_CLIENT_SECRET}
    pubsub:
      topic: projects/vizier-prod/topics/gmail-push
      audience: https://vizier.example.com/api/v1/google/push
      service_account: vizier-push@vizier-prod.iam.gserviceaccount.com
    limits:
      max_messages_per_sync: 500    # 1..500, Gmail's own page size cap
      body_max_bytes: 1048576       # per message, before conversion
      reconcile_secs: 900           # 60..86400
      push_body_limit: 65536        # fixed by the contract; listed for the setup page
    endpoints:                      # defaults are Google's; overridden only by tests and local emulators
      api_base: https://gmail.googleapis.com
      token_url: https://oauth2.googleapis.com/token
      jwks_url: https://www.googleapis.com/oauth2/v3/certs
```

Rules:

| Rule | Failure |
|---|---|
| `enabled: true` requires `client_id`, `client_secret`, `public_url` | startup logs one error and the feature reports `off`; **Vizier still starts** |
| `mode: ingest` requires `pubsub.topic`, `pubsub.audience`, `pubsub.service_account` | the feature reports `panel`, ingestion routes stay absent |
| `public_url` must be `https` unless the host is `localhost` (tests) | startup refuses the section, reports `off` |
| `client_secret` must never be serialised into the config API, logs or `/utils/capabilities` | redacted like a provider key |

Environment variables are read through the existing `${VAR}` expansion; no new CLI flags. Docker users set
`GOOGLE_CLIENT_SECRET` in the container environment.

## 2. Add-on deployment manifest

`deploy/google/addon-manifest.template.json`, with `{{PUBLIC_URL}}` and `{{LOGO_URL}}` substituted by
`scripts/google-manifest.mjs` (or by hand) before it is pasted into the Marketplace SDK's **HTTP
Deployments** form.

```json
{
  "oauthScopes": [
    "openid",
    "email",
    "https://www.googleapis.com/auth/gmail.addons.current.message.readonly",
    "https://www.googleapis.com/auth/gmail.addons.current.action.compose"
  ],
  "addOns": {
    "common": {
      "name": "Vizier",
      "logoUrl": "{{LOGO_URL}}",
      "homepageTrigger": { "runFunction": "{{PUBLIC_URL}}/api/v1/google/addon", "enabled": true }
    },
    "gmail": {
      "contextualTriggers": [
        { "onTriggerFunction": "{{PUBLIC_URL}}/api/v1/google/addon" }
      ],
      "composeTrigger": {
        "draftAccess": "METADATA",
        "actions": [
          { "label": "Draft with Vizier", "runFunction": "{{PUBLIC_URL}}/api/v1/google/addon" }
        ]
      },
      "homepageTrigger": { "runFunction": "{{PUBLIC_URL}}/api/v1/google/addon", "enabled": true }
    }
  },
  "httpOptions": { "authorizationHeader": "SYSTEM_ID_TOKEN" }
}
```

Scope sets:

| Mode | Add-on manifest scopes | Server OAuth client scopes |
|---|---|---|
| `panel` | the four above | the four above (no restricted scope) |
| `ingest` | the four above | the four above **plus** `https://www.googleapis.com/auth/gmail.modify` |

`gmail.modify` is never in the manifest: the add-on itself never needs it, and keeping it out of the
manifest keeps the add-on's own review surface small.

`draftAccess: METADATA` is the minimum that lets the compose trigger see the draft it is extending; `NONE`
would make C7 (compose) impossible. `httpOptions.authorizationHeader: SYSTEM_ID_TOKEN` is the default and
is stated explicitly so an operator cannot silently switch to `NONE`.

## 3. What the setup page must print

`docs/src/configuration/google-addon.md` and the integration form's help panel must list, with this
deployment's values substituted:

1. Create a project, enable **Gmail API** and **Cloud Pub/Sub**.
2. OAuth consent screen: user type **Internal** (own client) or **External** (listing); add the scopes above.
3. Create an OAuth client of type **Web application** with redirect URI
   `{{PUBLIC_URL}}/api/v1/google/connections/oauth/callback`.
4. Create topic `{{TOPIC}}`; grant `roles/pubsub.publisher` to
   `gmail-api-push@system.gserviceaccount.com` (a domain-restricted sharing policy can block this and needs
   an exception).
5. Create a service account for push, grant it `roles/iam.serviceAccountTokenCreator` to the Pub/Sub service
   agent, and create a **push** subscription with the endpoint `{{AUDIENCE}}`, authentication **on**, and
   that service account.
6. Register the add-on: Marketplace SDK → HTTP Deployments → paste the manifest → visibility **Private**
   (own domain) or **Unlisted**; install for yourself.
7. Paste client id/secret and the topic/audience/service account into `vizier.google` and restart.

The page also states, in one paragraph each: what a restricted scope means for a public listing (annual
assessment), that Vizier never sends mail, and that shared/delegated mailboxes are not supported in v1.

## 4. Capability reporting

`GET /utils/capabilities` is the machine-readable version of the above:

| Field | Values |
|---|---|
| `google_addon` | `off` (not built, not configured, or config invalid) · `panel` · `ingest` |
| `google_distribution` | `own_client` · `private_listing` · `public_listing` · `null` when `off` |

No field names a host, a project id or a topic: the capability report is readable by any signed-in person.
