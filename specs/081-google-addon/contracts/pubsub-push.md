# Contract: Pub/Sub push endpoint

`POST /api/v1/google/push` · public (outside `require_auth`) · JSON only · body cap 64 KiB.

This is the only unauthenticated write path the feature adds. Everything about it is defensive: verify
first, decode second, dedupe third, do real work never.

## 1. Request

Headers Pub/Sub sends:

| Header | Value |
|---|---|
| `Authorization` | `Bearer <OIDC ID token>` |
| `Content-Type` | `application/json` |

Body (wrapped delivery; unwrapped is not supported):

```json
{
  "message": {
    "data": "eyJlbWFpbEFkZHJlc3MiOiJhQGIuY29tIiwiaGlzdG9yeUlkIjoiOTg3NjU0In0",
    "messageId": "2070443601311540",
    "publishTime": "2026-12-03T08:15:02.113Z",
    "attributes": {}
  },
  "subscription": "projects/vizier-prod/subscriptions/gmail-push"
}
```

`message.data` is base64 (URL-safe alphabet, padding tolerated — Gmail documents Base64URL, Pub/Sub says
base64). Decoded, it must be exactly:

```json
{ "emailAddress": "a@b.com", "historyId": "987654" }
```

`message.attributes` is ignored. `deliveryAttempt` may appear when a dead-letter topic is configured; it is
diagnostic only.

## 2. Verification order (each step refuses before the next)

| # | Check | Failure |
|---|---|---|
| V1 | Method is POST, `Content-Type` is `application/json` | 415 |
| V2 | `Authorization` is one `Bearer` token | 401 |
| V3 | Signature verifies against Google's JWKS (RS256, by `kid`; unknown `kid` triggers one cached refresh) | 401 |
| V4 | `iss` is `https://accounts.google.com` (or `accounts.google.com`) | 401 |
| V5 | `aud` equals the configured audience (default: this endpoint's public URL) | 401 |
| V6 | `email` equals the configured push service account **and** `email_verified` is true | 401 |
| V7 | `exp` is in the future (60 s leeway); `iat` is **not** checked for freshness — tokens may be up to an hour old | 401 |
| V8 | Body parses, `message.data` decodes to the two-field payload | 400 |
| V9 | Body ≤ 64 KiB | 413 |

Every failure returns the same body — `{"error":"unauthorized"}` or `{"error":"bad_request"}` — and never
names which check failed. Failures are counted in the shared per-address miss bucket; over budget is 429
with `Retry-After`.

## 3. Outcome and response codes

| Outcome | Condition | Status | Effect |
|---|---|---|---|
| `accepted` | new delivery, mailbox known, ingestion on | **200** | delivery row `accepted`, history sync queued |
| `duplicate` | `(subscription, message_id)` already seen | **200** | nothing; a redelivery is not an error |
| `unknown_mailbox` | decoded `emailAddress` has no connection | **200** | delivery row `unknown_mailbox`; **acked on purpose** so Pub/Sub stops retrying a mailbox that no longer exists |
| `stale` | decoded `historyId` ≤ stored position | **200** | nothing to do |
| `not_configured` | feature compiled off or config incomplete | **404** (route absent) | — |
| `refused` | V2–V7 | **401** | delivery row `refused`, no body read |
| `unavailable` | storage error while recording the delivery | **503** | Pub/Sub retries |

The handler does **no** Gmail call inline: ack deadline is 10 s and cannot be extended per message
(research F5), so work is queued and done by the pump.

## 4. Idempotency

1. `INSERT INTO google_push_delivery(subscription, message_id, …) ON CONFLICT DO NOTHING` — no row means
   the delivery was already handled; answer `duplicate` and stop.
2. The pump then asks Gmail for history from the **stored** position (never the notification's), which
   produces `messageAdded` records.
3. Each message is inserted into `google_mail_event` with `ON CONFLICT(connection_id, message_id) DO NOTHING`;
   no row means another notification already covered it.

## 5. What the endpoint must never do

- Call Gmail before V1–V9 pass.
- Log the address, the decoded payload or the token (an id and an outcome only).
- Return a 4xx for a *known* mailbox's transient failure — that is a 503, so Pub/Sub retries.
- Return 200 before the delivery row is committed; a crash after 200 without a row would lose the mail.
