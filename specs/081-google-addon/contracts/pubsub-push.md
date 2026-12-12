# Contract: a Pub/Sub push, and a pull

Two ways the same notification arrives. Both decode to `{ emailAddress, historyId }` and both end in
a history read — the notification is never the event.

## 1. The push request

```http
POST /api/v1/hooks/{trigger_id} HTTP/1.1
Authorization: Bearer <OIDC JWT>
Content-Type: application/json

{
  "message": {
    "data": "<base64url of {\"emailAddress\":\"…\",\"historyId\":\"…\"}>",
    "messageId": "1353…",
    "publishTime": "2026-12-12T08:31:02.114Z"
  },
  "subscription": "projects/p/subscriptions/gmail"
}
```

`message.data` is base64 (standard, padded; accept URL-safe and unpadded too). `messageId` is
Pub/Sub's, not Gmail's.

## 2. The token

Header `alg=RS256`, `kid`. Claims checked, in this order, all before the body is looked at:

| Claim | Check | On failure |
|---|---|---|
| signature | RS256 over `header.payload` with the key whose `kid` matches the cached JWKS (`https://www.googleapis.com/oauth2/v3/certs`) | reject |
| `iss` | `https://accounts.google.com` **or** `accounts.google.com` | reject |
| `aud` | equals the trigger's `push_audience`, or `{base_url}/api/v1/hooks/{trigger.id}` when unset | reject |
| `email` | equals the trigger's `push_service_account` (case-insensitive) | reject |
| `email_verified` | `true` | reject |
| `exp` | in the future, with 60 s leeway | reject |
| `iat` | not more than 1 h in the past (Google's own tokens may be that old) | reject |

Reject = `Intake::Reject` = the hook's existing `404` body and miss counter. Nothing is recorded,
nothing is logged beyond `trigger = <slug> reason = <fixed code>` — never the token, the claims or
the body.

Keys: an `Arc<Jwks>` with `Mutex<Option<(fetched_at, keys)>>`, refreshed at source start, after 6 h,
and when a `kid` is unknown (once, with a 30 s floor between attempts). No cache and no matching
key ⇒ reject (fail closed); Pub/Sub redelivers later.

`authenticates_without_body` runs signature + issuer + audience + email + exp from the header alone
(no body needed), so an oversized body is `413` only for a sender that is already authenticated.

## 3. What a valid push does

1. decode `message.data`; `emailAddress` must equal the addon's connected account;
2. `Intake::Ignore { reason: "pubsub notification", delivery_id: Some(message.messageId) }`;
3. wake the source (`Notify::notify_one`).

The answer is `202 {event_id, outcome}` at once (or `duplicate` for a redelivered `messageId`). The
run never starts from the push; the source's history read produces the events.

Why `Ignore` and not `Fire`: the notification has no content, so a `Fire` would either run with an
empty payload or duplicate the event the history read creates. `Ignore` still records the delivery
id, which is what dedups a redelivery.

## 4. Watch

`POST https://gmail.googleapis.com/gmail/v1/users/me/watch`

```json
{ "topicName": "projects/p/topics/gmail", "labelIds": ["INBOX"] }
```

Options: `labelFilterBehavior` (`include`/`exclude`) rather than the deprecated `labelFilterAction`.
Response `{ historyId, expiration }` — `expiration` is epoch **milliseconds as a string**. Stored in
the trigger's state as `watch_expires_at` with the topic it was made for.

Renewal: when `watch_expires_at - now < 24 h` (and at start when missing), one `watch` call per
trigger, daily in practice. `POST …/stop` on deactivate, deletion, mode change away from push, or
addon removal. A failed renewal is a trigger-level error with backoff — not a connection problem.

## 5. Pull

`POST https://pubsub.googleapis.com/v1/{subscription}:pull`

```json
{ "maxMessages": 10 }
```

`returnImmediately` is not sent (it is deprecated); the call long-polls briefly. Each message:
decode `message.data` the same way, read the history, then

`POST https://pubsub.googleapis.com/v1/{subscription}:acknowledge` `{ "ackIds": […] }`

only after the admissions returned. A failed history read acks nothing: the messages come back after
the ack deadline (default 10 s), which is the desired retry.

**Scope.** Pulling is an API call, so it needs `https://www.googleapis.com/auth/pubsub`, which push
does not (Pub/Sub pushes outward; receiving needs no scope). Rather than widen every grant, the
addon has a fourth, advanced switch `pubsub_pull` (default off) whose only effect is that scope and
the pull mode. Without it, `delivery = pull` is refused on save and `auto` resolves to poll. A
person who wants pull grants it once; everyone else never sees the scope.


## 6. Failure table

| Situation | Answer | Recorded | Attention |
|---|---|---|---|
| unknown/inactive trigger, wrong path | `404 not_found` | no | no |
| bad signature / issuer / audience / email / exp | `404 not_found` | no | no |
| body > 512 KiB, authenticated | `413` | no | no |
| body not JSON | `415` | no | no |
| valid, first time | `202 accepted` | ignored event | no |
| valid, same `messageId` | `202 duplicate` | no | no |
| storage down | `503` | no | no |

## 7. Tests this contract implies

- each claim wrong in turn → identical `404` body and headers;
- a signature made with the right `kid` but another key → `404`;
- an unknown `kid` → one JWKS refetch, then `404` if still unknown;
- a token 59 minutes old → accepted; 61 minutes → refused;
- duplicate `messageId` → `202 duplicate`, one ignored event, no run;
- a valid push with no cached JWKS at boot → `404`, then accepted after the refresh;
- pull acks only after admission (stub: history read fails → no ack call);
- no token or body text in any log line (scan).
