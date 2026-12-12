# HTTP contract

All routes are under `/api/v1`, need a signed-in person, and use the usual `APIResponse<T>` envelope. Access is decided in `vizier_core::service`. Every new route is in the OpenAPI document, and the WebUI reaches them only through `webui/app/api/`.

## `GET /overview/waiting` (new)

**Response** `200`: `WaitingItem[]`, newest first, at most 10.

```json
[
  { "kind": "question", "agent_id": "talos", "title": "Which folder should I use?", "detail": "2 questions", "href": "/talos/chat/k3x9", "at": "2026-12-12T09:14:00+07:00" },
  { "kind": "secret", "agent_id": "ledger", "title": "GitHub token", "detail": "to read the repository", "href": "/ledger/chat/a81", "at": "…" },
  { "kind": "failed", "agent_id": "scout", "title": "Scout stopped", "detail": "the model refused the key", "href": "/scout/config", "at": "…" }
]
```

- A question or secret from another person's conversation, or on an agent no longer visible, is never returned.
- `failed` is returned only to people allowed to edit that agent's config.
- No secret value or answer is ever in the response.

## `GET /overview/recent` (new)

**Query**: `limit` (1–10, default 5).

**Response** `200`: `RecentConversation[]`, newest activity first.

```json
[
  { "agent_id": "talos", "channel": "http__u1__", "kind": "web", "title": "Trip to Kyoto", "place": null, "last_activity": "…", "latest_topic": "k3x9", "working": true, "href": "/talos/chat/k3x9" }
]
```

- The same visibility rules as `GET /agents/{id}/conversations`.
- Conversations that are in `/overview/waiting` are left out.

## `GET /overview/activity` (changed)

**New query**: `all` (bool, default `true`). With `false`, no "All N" row is made, and up to six agent rows come back. When the parameter is left out the response is the same as today.

## Live updates

No new frame. When a question set or sensitive ask opens or closes in a person's conversation, the server publishes `InboxEvent::Stale { user: Some(that person) }`, which their inbox stream delivers as `resync`. Home re-reads both lists on `resync` and `notification`, on `setup` frames that end in `ready` or `failed`, and every 30 s while visible.

## Used as they are

| Call | Used for |
|---|---|
| `POST /providers/{id}/test` with the unsaved credentials | the first run's key check, before saving |
| `PUT /providers/{id}` | saving the key once it works |
| `POST /agents` (`avatar_url`, `profile`, `prompt_timeout`) | creating, picture included |
| `PUT /agents/{id}/integrations/grants` (`setGrant`) | self-management, in creation and in Config |
| `POST /agents/{id}/integrations` | addons added during creation |
| `PUT /agents/{id}`, `PUT /agents/{id}/profile` | Config's Save, as today |
| `GET /notifications/chats` | unread marks on Recent |
