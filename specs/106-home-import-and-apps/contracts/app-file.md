# Contract: the app file (`.vzapp`), format 1

A zip (deflate or stored).

```text
vizier-app.json        required
blobs/<sha256>         the page, the version's files, the picture
data.sqlite            only with data
files/<id>             only with data: the kept files
```

`vizier-app.json`:

```json
{
  "format": 1,
  "vizier_version": "0.21.0",
  "exported_at": 1798761600000,
  "name": "Expense tracker",
  "description": "Track spending by month",
  "icon": "wallet",
  "picture": null,
  "page_sha256": "…",
  "manifest": { "manifest_version": 1, "…": "…" },
  "data": { "rows": 128, "files": 6, "bytes": 4194304 }
}
```

`data` is null without data. Never present: conversations, driver, account, app id, earlier versions, rail place, lock, badge, staged change, test run, sidebar.

## Reading it

Refused whole, with nothing added, when any of these fails:

1. `vizier-app.json` is present, readable, and `format` is 1. A larger `format` or `manifest_version` is refused naming `vizier_version`.
2. Name, description, icon and manifest pass the checks a saved version passes (`manifest::validate`).
3. Entry names are exactly the ones above; `<sha256>` is 64 hex characters and `<id>` is plain (letters, digits, `_`, `-`). Anything else in the zip refuses the file.
4. Every blob the manifest names is present once and matches its hash and declared size.
5. Limits: page ≤ 1 MiB, picture ≤ 1 MiB and a PNG, database ≤ 256 MiB, each kept file ≤ 25 MiB, kept files ≤ 256 MiB, all entries unpacked ≤ 2 GiB. The message names the limit.
6. The migrations run on an empty database.
7. With data: the schema equals the one the migrations made, `quick_check` passes, and the kept-file rows match `files/` in id and size.

Checks 1–5 run before the preview. 6 and 7 run on "Add app": nothing of the app runs before the person has seen it.
