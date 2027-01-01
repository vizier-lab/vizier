# Quickstart: checking the feature

## Setup

```sh
just install
just app-test      # includes app/src-tauri/tests/apps.rs with a dummyplug agent
just web-check
just test-scripts
just app-dev       # the desktop app
```

In the app, connect the offline `dummyplug` provider and make two agents. To call a tool, send `tools`, then its name, then the JSON request.

## 1. Rail and drop

1. The rail shows plus, then Import. Plus lists no import.
2. Import an exported `.vz` → agent import. A `.vzapp` → app import. A renamed `.txt` of random bytes → "not an agent or app file".
3. Drag a file over the window: Import lights. Drop two files: nothing is imported, and you are told to choose one.
4. In a browser (`just run`), the tile says it imports agents; an app file answers "Apps are part of the desktop app".

## 2. Agent export and import

1. Export with one press. The page names the file and folder. Close the save dialog instead: the page is unchanged.
2. Import it. Give a connection no key: Continue focuses its field. Switch it off: the question goes. Create the agent.

## 3. Home

Compare [h1]–[h4] in the mockup, light and dark, wide and phone width. Send from Home: the message box does not move.

## 4. App file

1. Open a draft, send `tools`, `app_write`, `{"path":"index.html","content":"<h1>hi</h1>"}`; then `app_migrate`, `{"sql":"CREATE TABLE n (id INTEGER PRIMARY KEY, t TEXT)"}`; then `app_save`, `{"summary":"First page"}` → `saved`.
2. `app_query`, `{"sql":"INSERT INTO n(t) VALUES ('a')","mode":"write"}`.
3. Export without data, import: the table is empty. Export with data, import: one row.
4. Import the same file twice: two apps.

## 5. New app, names and versions

1. New app, send one sentence without naming: the draft opens and the sentence is in its chat.
2. `app_details`, `{"name":"Notes","icon":"book"}` → the app is renamed at once.
3. Rename it yourself, then repeat step 2 → the result says the name was kept.
4. Versions shows "First page"; a save with no summary shows number and time.

## 6. Icons, duplicate, remove

Search "recipe"; upload and crop a photo; duplicate with data and change the copy; Remove → Export first leaves the app in place.

## 7. Sidebar

1. Save a page that calls `vizier.sidebar.set({rows:[{id:"a",label:"All"}], current:"a"})` and `onEvent(e => document.body.textContent = JSON.stringify(e))`.
2. Press the row: the page shows the event. Shut the sidebar from the rail; reopen the app: still shut.
3. `app_test_open`, then `app_test_read` shows the sidebar.

## Needs a real model

Whether an agent suggests a good name, writes a useful version line, and describes a sensible sidebar from the guide. Check once with a live provider.
