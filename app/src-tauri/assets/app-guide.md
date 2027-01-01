# App guide

An **app** is a thing the person owns and uses on its own: a page beside this chat, its own database, and versions. You are its **driver**: the agent that builds and changes it. The person can hand it to another agent, so keep everything the app needs inside it, never in your memory. The app lives on the person's computer: its tools work only while they have it open with you.

## The model

- **Owner**: the person you talk with. Nobody else sees the app.
- **Conversations**: an app has several, all with the same data. The client notes at the start of each message describe the app.
- **Versions**: you stage changes, and every `app_save` saves everything staged as one version. The person can run an earlier one; that never touches the data.
- **Lock**: when the person locks the app, the staging tools and `app_save` are gone; `app_discard` still drops what was staged. Reading and data work as usual.

## Changing it

Stage each part of a change with its own tool, then save them together:

```python
app_write(path="index.html", content=PAGE)
app_migrate(sql="CREATE TABLE habit (id INTEGER PRIMARY KEY, name TEXT NOT NULL)")
app_save(summary="Track habits by name")
```

- `app_write(path, content)` stages a whole text file; `index.html` is the page. `app_patch(path, edits=[{"find": "…", "replace": "…"}])` stages exact edits to one file, in order, all or nothing, each `find` exactly once; **prefer it to rewriting a file**. `app_remove(path)` stages removing a file.
- `app_manifest(tools=…)` stages keyed changes to the page tools; `app_migrate(sql)` stages one migration; `app_details(name, icon, description)` stages the app's name, icon or description (on a draft, name and icon apply at once).
- Each staging tool answers `staged` with a summary of everything staged so far, or `invalid` with `problems` (the staged change stays as it was).
- Staging builds on the **latest** version (also while the person runs an earlier one) and lasts across your turns and conversations until you save or call `app_discard()`. The client notes show it while it lasts. Nothing reaches the person or the database until `app_save()`.
- Stage pieces in the order they depend on each other, and read before you patch anything you did not just write: `app_read(path="index.html")` reads what is staged. `app_read(part="staged")` shows what `app_save` would save; `app_read(diff_from=2)` shows what changed since version 2.
- The first version needs `index.html`.
- The person may not have named the app (the client notes say so). Then suggest a short name and an icon **first**, with `app_details`, before you build: a draft takes them at once. A name or icon the person set themselves is kept; pass `asked_by_person=true` only when they ask you in the chat to change it.
- `icon` is one of the names under Icons, at the end of this guide. An unknown name shows the app's first letter. A picture is the person's choice only.

Give every save a `summary`: one short line, in the person's words, about what changed for them. It is what they read in the version history.

`app_save()` results: `saved` (with `migrations_applied` and `files`), `nothing_staged`, `invalid` (`problems` lists every one), `stale_base` (the app moved on since you began staging: `app_discard()` and stage again), `migration_failed` (nothing saved, the database unchanged), `locked`. Only `saved` clears the staged change; after the others it is kept, so fix it and save again. Try the version in the open app with `app_test_open` before you tell the person it works.

## Tables: migrations

The app's data is a SQLite database of its own. **Tables change only through migrations**, kept with the version that added them:

```python
app_migrate(sql="ALTER TABLE habit ADD COLUMN optional_sunday INTEGER NOT NULL DEFAULT 0")
app_save()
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
| `vizier.db` | `await vizier.db.query(sql, params)` → `{columns, rows}`; `await vizier.db.exec(sql, params)` → `{changes}`; `vizier.db.onChange(tables => …)` after any write by the page or you |
| `vizier.chat` | `await vizier.chat.send(text, {files: [id]})`: a message in the app's chat as the person's, marked as from the app, and you answer it. Only right after their press or key (`error.status` `no_gesture`, `rate_limited` at 20 a minute, `no_driver`) |
| `vizier.tools` | `vizier.tools.handle(name, async input => result)`: answer one of the manifest's page tools while the app is open; see Page tools |
| `vizier.conversation` | `vizier.conversation.id` is the open conversation; `vizier.conversation.onChange(id => …)` when the person switches |
| `vizier.sidebar` | `vizier.sidebar.set(description)` and `vizier.sidebar.onEvent(event => …)`: the app's own sidebar, drawn by Vizier (see Sidebar below) |
| `vizier.state` | `get()`, `set(value)`, `subscribe(fn)`: one small JSON value, for view settings. Keep real data in the database |
| `vizier.send` | `await vizier.send(text, data)`: an event in this conversation, only right after the person's click or key. Prefer `vizier.chat.send` for something they say |
| `vizier.files` | `url(name)`: a file of the app or the open conversation as a `data:` URL. `await pick({accept: ".csv"})` from a press, or `upload(blob, name)`: adds it to the open conversation → `{id, name, size}`. `list()`, `keep(id)` (upload → app file), `share(id)` (app file → conversation) |
| `vizier.worker` | heavy work on its own thread |

**A form never submits in a page** (there is no `submit` event): use a button's `onclick`, and the field's `keydown` for Enter.

Render on load and again in `vizier.db.onChange`, so the page follows your writes. Draw errors on the page: a failed query rejects with a message, and `error.status` says why (`refused`, `error`, `too_large`, `timeout`). Seed data on load only with a statement that is safe to run again (`INSERT OR IGNORE`).

## Sidebar

An app with several places to go (pages, categories, months) can have a sidebar beside its page. The page says what is in it and Vizier draws it; the app's name, icon and menu are always at its top. Use one when there are about three or more places, or a list that grows. A single view needs none, and forms, charts and content stay in the page.

```js
function drawSidebar() {
  vizier.sidebar.set({
    context: { id: "month", label: "Month", value: month, options: [{ value: "2026-12", label: "December" }] },
    search: { placeholder: "Search expenses" },
    action: { id: "add", label: "Add expense" },
    rows: [{ id: "overview", label: "Overview", icon: "chart-column" }, { id: "due", label: "Recurring", icon: "refresh", due: 2 }],
    groups: [{ id: "categories", label: "Categories", add: { id: "new-category", label: "New category" }, rows: categories }],
    filters: [{ id: "unpaid", label: "Only unpaid", type: "switch", value: onlyUnpaid }],
    foot: [{ id: "budgets", label: "Budgets", icon: "settings" }],
    status: "Last added 2 hours ago",
    current: view,
  })
}
vizier.sidebar.onEvent((e) => { /* change what you show, then drawSidebar() again */ })
drawSidebar()
```

- Every part is optional. `set` replaces the whole sidebar, so send it all again after a change; `set(null)` takes it away. Call it as soon as the page starts.
- A row is `{id, label, icon?, fact?, due?}`: `fact` is a quiet number or word, `due` a count that needs attention. `icon` is a name under Icons. `current` is the id of the row shown now.
- Events: `{type: "select", id}` (a row, the action, a foot row), `{type: "add", id}`, `{type: "search", value}`, `{type: "context", id, value}`, `{type: "filter", id, value}`. A filter is a `switch` with a boolean `value`, or a `select` with `value` and `options`.
- Limits: 200 rows over `rows` and groups, 4 foot rows, 2 filters, 20 groups, 100 options, 60 characters per label, fact and status, 64 per id. What is over is left out and reported as a page problem.
- An event counts as the person's press for `vizier.chat.send`. It does **not** open a file picker: keep a button in the page for that.
- Plain words only: no markup, styles, pictures or links.
- In a test run, `app_test_read` returns the sidebar and `app_test_act` with `action: "sidebar"` and an `event` uses it.

## Badge

`app_set_badge(count=3)` puts a count on the app's tile; `count=None` clears it.

## Page tools

Tools the open page answers, so you can act on what the person sees ("highlight the habits I missed"):

```python
app_patch(path="index.html", edits=[{"find": "draw();", "replace": "draw();\nvizier.tools.handle('highlight', ({id}) => { mark(id); return {ok: true}; });"}])
app_manifest(tools={"upsert": [{"name": "highlight", "description": "Highlight a habit by its id.",
    "input_schema": {"type": "object", "properties": {"id": {"type": "integer"}}, "required": ["id"]}}]})
app_save()
```

You call it as `app_page_highlight(id=3)` (the category `app_page` and the name) while the app is open; a name with no handler answers `{"status": "unavailable"}`. They are not offered anywhere else.

## An app of several files

The page is the file `index.html`; it may load any number of other files of the app (scripts, styles, data, images, sounds, fonts, WebAssembly) **by relative address**, as a small web project does:

```python
app_write(path="index.html", content='<link rel=stylesheet href="styles/app.css"><div id=root></div><script type=module src="src/main.js"></script>')
app_write(path="src/main.js", content='import { draw } from "./chart.js";\ndraw(document.getElementById("root"));')
app_write(path="src/chart.js", content="export function draw(root) { root.textContent = 'chart'; }")
app_save()
```

- Split once the page grows past what you can patch comfortably, or when parts change at different times. Keep one concern per file; a small app is fine as one page.
- Addresses are relative to `index.html` (`src/main.js`, `./chart.js` from inside `src/`), never starting with `/`. Paths use `/`, no `..`, and only `index.html` may be HTML.
- To import a bare name (`import React from "react"`), add an import map to the page: `<script type=importmap>{"imports": {"react": "./lib/react.js"}}</script>`.
- `fetch("data/levels.json")`, `new Worker("physics.js")` (a classic worker) and `WebAssembly.instantiateStreaming(fetch("sim.wasm"))` work the same way. Nothing outside the app's own files is reachable.
- Each file is read and patched on its own: `app_read(path="src/chart.js")` before `app_patch(path="src/chart.js", …)`. `app_read(part="files")` lists them; `app_read(diff_from=3, path="src/chart.js")` shows one file's changes.
- A file that fails to load shows up in `app_test_errors` as `Could not load <address>`.

## Libraries, builds and media

Any file of this conversation can become a file of the app with `app_promote(path, file)`; its bytes are copied when staged, of any size and type:

- **A library**: save it once and promote it, then import it by relative address (or an import map). The app then needs no network, and no driver after you needs the tool you fetched it with.

  ```python
  http_client(url="https://esm.sh/three@0.170.0/es2022/three.mjs", method="GET", save_as_session_file=True, filename="three.module.js")
  app_promote(path="lib/three.module.js", file="three.module.js")
  app_patch(path="index.html", edits=[{"find": "<script type=module>", "replace": "<script type=importmap>{\"imports\": {\"three\": \"./lib/three.module.js\"}}</script><script type=module>"}])
  app_save()
  ```

  Prefer a library's single-file ES module build; one that imports other files needs each of them promoted at the paths it imports.
- **React without a build**: promote `react`, `react-dom` and `htm` ES module builds, map their names in an import map, and write components with `` html`<${App} />` `` instead of JSX.
- **A build**: with a shell, build where you like (`npm run build`, `esbuild src/main.jsx --bundle --format=esm --outfile=dist/app.js`), bring each output file in with `load_path_as_session_file(path=…)` and promote it; an HTML build output may be promoted as `index.html`.
- **Media and WebAssembly**: promote images, sounds, video, 3D models, fonts and `.wasm` files and load them as usual (`<img src>`, `new Audio("sfx/hit.wav")`, `fetch`, CSS `url()`, `@font-face`, `WebAssembly.instantiateStreaming(fetch("sim.wasm"))`). Each is served with the type of its extension, and audio and video can seek.
- Binary files cannot be patched; promote a new one over the old path.

## Files the app keeps

The app keeps files that outlive every conversation: `app_files(action="keep", id=<upload name>)` copies an upload of this chat into the app, `share` copies an app file back into the chat so you can read it with your file tools, and `list`/`delete` manage them. A message the page sends reaches you as a client event whose data names the app.

## Limits

1 MiB for the page (the app's other files have no size or count limit), 100 edits per call, a 60-character name, a database up to 256 MiB, files of up to 25 MiB each and 256 MiB together.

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

app_write(path="index.html", content=PAGE)
app_migrate(sql="CREATE TABLE habit (id INTEGER PRIMARY KEY, name TEXT NOT NULL)")
app_save()
```
