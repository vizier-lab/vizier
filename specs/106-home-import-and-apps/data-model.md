# Data Model

Agent files and everything the engine stores are unchanged.

## App record (`app.json`)

New fields, each with a default so records written before still read:

| Field | Type | Default when absent | Rule |
|---|---|---|---|
| `picture` | string (blob sha256) or null | null | PNG, at most 1 MiB. Setting an icon or "first letter" clears it; setting a picture clears `icon`. |
| `name_by_person` | bool | true | False only for a draft made without a name, until the person names it. |
| `icon_by_person` | bool | true | False only for a new app whose icon the person has not chosen. |

A draft made without a name is called "Untitled app".

State of a name or icon: `unset` → `suggested` (agent, flag false) → `set by person` (flag true). An agent leaves `set by person` only with `asked_by_person`, and the flag stays true.

## App version (`versions/<n>.json`)

| Field | Type | Default | Rule |
|---|---|---|---|
| `summary` | string or null | null | One line, at most 120 characters, newlines collapsed. |

The manifest is unchanged (`MANIFEST_VERSION` stays 1). A version saved while the app has a picture has `icon: null`.

## App summary (window)

Adds `picture` (a `data:` URL or null). Version summaries add `summary`.

## App file

See [contracts/app-file.md](contracts/app-file.md).

Import always produces: a new id, version 1 with no base, `current_version = latest_version = 1`, the chosen driver or none, no topics, no badge, unlocked, both `*_by_person` true.

Duplicate produces the same, with the source's driver. Its manifest is the **running** version's, with the migrations the database has run (the latest version's). With data, the database is a snapshot and `files/` is copied; without, the migrations are run on an empty database.

## App sidebar description

Held in the window, one per app; the last one is kept in local storage. Never in the app's folder and never exported. Shape and limits in [contracts/app-sidebar.md](contracts/app-sidebar.md).

Local storage keys: `vizier.app.sidebar.<id>` (last description), `vizier.app.sidebarOpen.<id>` (default true).

## Import held in the window

| State | Meaning |
|---|---|
| `none` | nothing chosen |
| `sending` | parts going to the shell |
| `ready` | preview: name, icon or picture, description, tools, data facts |
| `adding` | being added |
| `failed` | reason; nothing was added |

A second file while one is `ready` or `adding` asks before replacing it. The same rule applies to the agent import.
