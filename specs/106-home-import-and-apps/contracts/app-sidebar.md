# Contract: an app's sidebar

## Page API (ability `sidebar`)

```js
vizier.sidebar.set(description)   // replaces the whole description; null takes the sidebar away
vizier.sidebar.onEvent(fn)        // returns an unsubscribe function
```

A page that never calls `set` has no sidebar.

## Description

Every part is optional.

```ts
{
  context?: { id: string; label: string; value: string; options: { value: string; label: string }[] }
  search?:  { placeholder: string; value?: string }
  action?:  Row
  rows?:    Row[]
  groups?:  { id: string; label: string; add?: { id: string; label: string }; rows: Row[] }[]
  filters?: ({ id: string; label: string; type: 'switch'; value: boolean }
           | { id: string; label: string; type: 'select'; value: string; options: { value: string; label: string }[] })[]
  foot?:    Row[]
  status?:  string
  current?: string   // a row's id
}
// Row = { id: string; label: string; icon?: IconName; fact?: string | number; due?: number }
```

`fact` is quiet; `due` is a count that needs attention. A row has one of them.

## Events

```ts
{ type: 'select', id }                 // a row, the main action or a foot row
{ type: 'add', id }                    // a group's add
{ type: 'search', value }
{ type: 'context', id, value }
{ type: 'filter', id, value }
```

Each counts as the person's press for `vizier.chat.send`. It does not give the frame a browser user activation, so a file picker still needs a press in the page.

## Limits

| What | Limit |
|---|---|
| rows in `rows` and all groups together | 200 |
| foot rows | 4 |
| filters | 2 |
| groups | 20 |
| options of a context or select | 100 |
| label, fact, status | 60 characters |
| id | 64 characters |

What is over a limit is left out and reported as a page problem. A description that does not parse changes nothing and is reported too. Unknown fields are ignored. Strings are shown as plain text; there is no markup, style, picture or link. An unknown icon name draws no icon.

## Who draws what

Vizier draws the top (the app's picture or icon, name, version line and menu) from the app record. The description cannot change it.
