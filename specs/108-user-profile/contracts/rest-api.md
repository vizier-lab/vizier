# Contract: REST (and gRPC)

All routes need a signed-in person. gRPC gets the same operations through the same service functions. The API minor rises by one.

## Own profile

**`GET /auth/users/me/profile`**: today's fields plus `display_name`, `bio`, `notes`, `look`, `photo`, `welcome`.

**`GET /auth/users/me`**: also `name`, `look`, `photo`, `welcome`, so the shell needs one request.

**`PUT /auth/users/me/profile`**: every field optional; absent keeps the stored value.

| Field | Meaning |
|---|---|
| `display_name`, `bio`, `notes` | text; `""` clears |
| `look` | the drawn face to keep |
| `avatar` | `"drawn"` or `"photo"`: which one is shown. `"drawn"` deletes the photo |
| `photo_upload` | id of a file the caller just uploaded; needed with `"photo"` unless one is already in use |
| `welcome_done` | `true` ends the new-user step |
| `alias` and the old platform fields | as today |

Answers the saved profile. All or nothing: a refused field changes nothing.

| Status | `code` | When |
|---|---|---|
| 422 | `too_long` | name, bio or notes over the limit, with the limit in the message |
| 422 | `bad_look` | a malformed face |
| 422 | `bad_photo` | not a PNG, JPEG or WebP, not square, or outside 64 to 1,024 px |
| 413 | `photo_too_large` | over 2 MB |
| 422 | `photo_not_found` | no such upload, or not the caller's (told apart to nobody) |

Discard is the client's: it sends nothing.

## Other people

**`GET /people?ids=a,b,c`**: at most 100 ids. Answers the public persons found; unknown ids are left out without an error.

**`GET /people/{user_id}/card`**: `{ person, agents: { total, recent } }`. 404 for an unknown id. `total` is 0 and `recent` empty with none in common.

## Changed elsewhere

- `GET /auth/users` rows gain `name`, `look`, `photo`.
- `GET /shares/people?q=` also matches the start of a display name; results gain `name`, `look`, `photo`. Same permission as today.
- Conversation history: a message's `sender.user_id` is documented.
- `GET /files/{id}`: a profile photo is readable by any signed-in person.

## Inbox stream

```json
{ "type": "person_changed", "user_id": "…" }
```

Sent to everyone after a name, bio or avatar changes and after an account is deleted. Not for notes alone.
