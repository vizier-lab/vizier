# app_edit guide

An **app** is a thing the person owns and uses on its own: a page beside this chat, its own database, and versions. You are its **driver**: the agent that builds and changes it. The person can hand it to another agent, so keep everything the app needs inside it, never in your memory.

## The model

- **Owner**: the person you talk with. Nobody else sees the app.
- **Conversations**: an app has several, all with the same data. `## App state` describes the app at the start of each message.
- **Versions**: every `app_edit` saves one. The person can run an earlier one; that never touches the data.
- **Lock**: when the person locks the app, `app_edit` is gone. Reading and data work as usual.

## Changing it

```python
app_edit(base_version=0, name="Habits", icon="square-check", page=PAGE,
         manifest={"migrations": {"append": [
             "CREATE TABLE habit (id INTEGER PRIMARY KEY, name TEXT NOT NULL)"]}})
```

- `base_version` is the version the app runs now (`0` for a draft). The first version needs `page`, `name` and `icon`.
- **Later, send edits, not the whole page**: `edits=[{"find": "…", "replace": "…"}]`, in order, all or nothing, each `find` exactly once. To replace the page whole, pass `page` with `rewrite=True`.
- Read before you edit anything you did not just write: `app_read(part="page")`. `app_read(diff_from=2)` shows what changed since version 2.
- `icon` is a line-icon name such as `square-check`, `list`, `calendar`, `book`, `file`, `search`, `folder`. An unknown name shows the app's first letter.

Results: `saved` (with `verification`), `stale_base`, `invalid` (`problems` lists every one), `migration_failed` (nothing saved), `too_large`, `locked`. `verification.state` is `clean`, `problems` (the version is saved; fix it with edits based on it) or `unverified` (no open tab checked it).

## Tables: migrations

The app's data is a SQLite database of its own. **Tables change only through migrations**, kept with the version that added them:

```python
app_edit(base_version=3, manifest={"migrations": {"append": [
    "ALTER TABLE habit ADD COLUMN optional_sunday INTEGER NOT NULL DEFAULT 0"]}})
```

Migrations are **append-only**: never rewrite one that ran. A failing one saves nothing. Running an earlier version does not undo them, so write pages that tolerate new columns, or add a migration to fix what broke. No `ATTACH`, no `PRAGMA` writes, no `BEGIN`/`COMMIT`; tables named `_vizier_*` are Vizier's.

## Data

- From you: `app_query(sql="SELECT * FROM habit WHERE id = ?", params=[1])`, and `mode="write"` to change data. Always use `?` parameters.
- Rows come back as **arrays in the order of `columns`**.
- From the page: `vizier.db`, below. Queries are limited in time (2 s from the page), rows (5,000) and size.

## The page

A complete HTML document in the kit of a page in a reply: plain HTML looks like Vizier, and `ui_describe_elements(names=[…])` and `ui_examples(kind)` give the elements and examples. It fills the app's panel (resizable, narrow on a phone) and scrolls itself. No network from script. The page keeps nothing between reloads except what it saves in the database (or `vizier.state`). `vizier.has(name)` says whether an ability is there.

| Ability | What it does |
|---|---|
| `vizier.db` | `await vizier.db.query(sql, params)` → `{columns, rows}`; `await vizier.db.exec(sql, params)` → `{changes}`; `vizier.db.onChange(tables => …)` after any write by the page, you or a function |
| `vizier.conversation` | `vizier.conversation.id` is the open conversation; `vizier.conversation.onChange(id => …)` when the person switches |
| `vizier.state` | `get()`, `set(value)`, `subscribe(fn)`: one small JSON value, for view settings. Keep real data in the database |
| `vizier.send` | `await vizier.send(text, data)`: a message in this conversation, only right after the person's click or key |
| `vizier.files` | `await vizier.files.url(name)`: a file of the open conversation as a `data:` URL |
| `vizier.worker` | heavy work on its own thread |

**A form never submits in a page** (there is no `submit` event): use a button's `onclick`, and the field's `keydown` for Enter.

Render on load and again in `vizier.db.onChange`, so the page follows your writes. Draw errors on the page: a failed query rejects with a message, and `error.status` says why (`refused`, `error`, `too_large`, `timeout`). While a new version is being checked, the page's writes are answered but not carried out, so a page may seed data on load only with a statement that is safe to run again (`INSERT OR IGNORE`).

## Functions, schedules, page tools

The manifest may also hold `functions` (saved Python scripts), `page_callable`, `schedules` and page `tools`. They are checked and kept with the version, but **do not run yet**: do not rely on them, and do not tell the person they work.

## Limits

1 MiB per page, 100 edits per call, a 60-character name, a database up to 256 MiB.

## A worked example

```python
PAGE = """<h2>Habits</h2>
<div class=vz-row><input id=field placeholder="New habit"><button id=add class=primary>Add</button></div>
<ul id=list></ul>
<script>
const field = document.getElementById("field"), list = document.getElementById("list");
async function draw() {
  const { rows } = await vizier.db.query("SELECT id, name FROM habit ORDER BY id");
  list.innerHTML = "";
  for (const [id, name] of rows) {
    const item = document.createElement("li");
    item.textContent = name + " ";
    const done = document.createElement("button");
    done.textContent = "Remove";
    done.onclick = () => vizier.db.exec("DELETE FROM habit WHERE id = ?", [id]);
    item.append(done);
    list.append(item);
  }
}
async function addHabit() {
  const name = field.value.trim();
  if (!name) return;
  await vizier.db.exec("INSERT INTO habit(name) VALUES (?)", [name]);
  field.value = "";
}
document.getElementById("add").onclick = addHabit;
field.onkeydown = (event) => { if (event.key === "Enter") addHabit(); };
vizier.db.onChange(draw);
draw();
</script>"""

app_edit(base_version=0, name="Habits", icon="square-check", page=PAGE,
         manifest={"migrations": {"append": [
             "CREATE TABLE habit (id INTEGER PRIMARY KEY, name TEXT NOT NULL)"]}})
```
