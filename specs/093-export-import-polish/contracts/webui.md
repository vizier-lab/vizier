# Contract: WebUI and design

## Addresses

| Address | Page |
|---|---|
| `/:agentId/export?step=memory\|connections\|automation\|review` | Export |
| `…&all=channel\|addon\|mcp\|schedules\|triggers&q=&page=` | a group in full |
| `/agents/import?step=upload\|choose\|setup\|review` | Import (same `all`, `q`, `page` in Choose) |

An address for a step that can't open yet shows the furthest one that can. `/:agentId/export` without the right to export says so and asks the server for nothing else.

## Transport

```ts
type UploadProgress = { sent: number; total: number }
upload<T>(path, form, init?: { onProgress?(p: UploadProgress): void; signal?: AbortSignal }): Promise<T>
saveFile(path, filename, body?: unknown): Promise<void>   // a body makes it a POST
```

A cancelled upload rejects with an `AbortError`. `onProgress` may never be called.

## design/ (each with a story, both themes)

| Component | Change |
|---|---|
| `FilterTabs` | an option may be `disabled` |
| `PickSection` | new: a settings section of rows with a switch each; past 12 rows it is one row with count, names and "n included" |
| `StepBar` | new: `ActionBar` with a line at the start (file and size, or progress) and Back/Cancel and Continue/finish at the end |
| `FileProgress` | new: the file's name, `ProgressBar`, and sending, checking and failed states |
| `MENU_GROUPS` | `export` between Secrets and Config |
| `ExportDialog`, `ImportFileSection` | removed with their stories |

`PageFrame`, `EntryRow`, `SettingsSection`, `SearchField`, `Pagination`, `ServerForm` and the addon form's fields are used as they are.

## Entry points

- The agent card's menu and the rail tile's menu: Export, hidden without `edit_config`.
- Config's button and the `export-agent` action open the page.
- The rail's Import agent, search, and a file opened with the desktop app all open `/agents/import` at once.

## Screen readers

Progress is a labelled `progressbar`. "Checking the file", "Ready" and failures are announced once in a polite live region, not on each percentage. Opening a step moves focus to its heading.
