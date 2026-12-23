# Data model

All under `<app data>/apps/<account key>/`.

## Account folder
`rail.json`: order and folders of the apps section.

## App (`<app id>/app.json`)
| Field | Notes |
|---|---|
| `id` | random |
| `name` | 1 to 60 characters |
| `icon` | from the WebUI's icon set, optional |
| `driver` | agent id on this account, or none |
| `locked` | no change to the definition while true |
| `current_version` | 0 for a draft |
| `topics` | conversations with their agent ids, last one first |
| `badge` | tile count |
| `created_at`, `updated_at` | |

## Version (`versions/<n>.json`)
`n`, `base`, `page` (sha256), `assets` (path → sha256, media type, size), `manifest` (description, migrations, page tools), `saved_at`. Never edited once written.

## Staged change (`staged.json`)
At most one: `base_version`, page, assets, manifest, pending details. Saving writes a version and removes it. A save whose base is not the latest is refused (`stale_base`).

## Blobs, files, data
`blobs/<sha256>` shared by versions; `files/` kept files with their index; `data.sqlite` changed only through migrations and queries, with the existing limits.

## Test run
In memory plus a temporary folder: the version or staged change it shows, a copy of `data.sqlite` and files, collected errors and recorded sends. Removed when closed or stopped, when the app leaves the screen, or when the conversation's socket closes. The open app shows the saved version again.

## Lifecycle
draft → saved (versions) → removed (folder deleted). Removing the account removes its folder after confirmation; signing out keeps it. A missing driver pauses chat only.
