# Data Model: User Profile

## UserProfile (stored, `user_profile.data`)

Existing fields stay. New ones, all optional and empty for existing accounts:

| Field | Type | Rules |
|---|---|---|
| `display_name` | string or none | at most 60 characters, one line; empty is none |
| `bio` | string or none | at most 120 characters, one line |
| `notes` | string or none | at most 2,000 characters; line breaks kept; the person's own eyes and the agents they talk to only |
| `look` | Look or none | none means the default face |
| `photo` | file id or none | set only by the server; when present the photo is shown, and `look` is kept |
| `welcome` | bool | the new-user step is still due; false for existing accounts |

The shown name is `display_name`, or the username.

## Look

| Field | Values |
|---|---|
| `hair`, `eyes`, `eyebrows`, `mouth`, `head`, `nose` | a part name, required |
| `glasses`, `beard`, `earrings`, `freckles`, `hair_accessories` | a part name or none |
| `ground`, `hair_color`, `skin` | `#rrggbb` |

The server checks form only (part names: lowercase letters then digits, at most 24 characters). Which parts exist is the client's knowledge; an unknown part draws as the account's default for it.

## Person (public, composed)

`user_id`, `username`, `name`, `role_name`, `bio`, `look`, `photo` (file address). Never notes, other names, linked accounts or `welcome`.

## Person card (composed per viewer)

`person` plus `agents { total, recent }`; `recent` has at most 4 entries of `agent_id`, `name`, `avatar_url`, `profile`.

## Life of an avatar

```text
default (nothing saved)
  └─ save a look ──► drawn ◄──── back to Drawn (look kept, photo deleted)
                       └─ save a photo ──► photo ── save another photo (old one deleted)
```

## Life of `welcome`

`true` when an account is created by onboarding, by an administrator or by the app's first setup; `false` for good after Continue or Skip.

## Deletion

Deleting an account removes the `user_profile` row in the same transaction as the account, then its photo file.
