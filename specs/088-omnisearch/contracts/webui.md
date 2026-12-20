# Contract: Omnisearch in the WebUI

The approved mockup is `design/mockups/omnisearch.html`. This file pins the behavior the build and its tests rely on.

## Opening and closing

| Input | Effect |
|---|---|
| Ctrl K (⌘K on macOS), anywhere | opens; if open, closes. Ignored while a modal dialog is open. |
| Rail search button (directly above the theme switch) | opens; shown pressed while open |
| Top bar search button (below 1024px) | opens the full-screen sheet |
| Escape, a press outside, Cancel (sheet) | closes |
| Opening a result or running a command | closes, then navigates |

On open the field is focused and empty, and the first row is selected.

## Scope

- Opened on a route under `/:agentId/…`: the field starts with that agent's chip; the server is asked with `agent=<id>`.
- Opened anywhere else: no chip, no `agent` parameter.
- Backspace in an empty field with a chip removes the chip. The scope is not remembered between openings.

## Modes and keys

| Key | Search mode | Commands mode |
|---|---|---|
| typing `>` as the first character | enters commands mode | — |
| ↑ / ↓ | move the selection (headings skipped; "Show all N" rows selectable) | same |
| Enter | open the selected row | run the selected command |
| Tab / Shift Tab | next / previous filter, skipping empty ones | — |
| Backspace on empty field | removes the chip | back to search mode, chip restored |

## What is listed

- **Empty field**: Recent (3), then Agents (every agent the person can open, same facts as the old switcher: "here", live dot + "working", last used). Footer action "New chat with <agent>" when there is a current agent.
- **Typed**: local groups at once (Agents by name/id/description; Pages by name and keywords), server groups when they answer, in this order: Chats (chat titles and messages together), Memory, Artifacts, Skills, Functions, Schedules, Triggers, Connections, Pages, Agents. Server groups wait for 2 characters.
- **Filters**: All, Chats, Memory, Artifacts, Pages with counts. A chosen filter lists its whole kind, 25 at a time, loading more on scroll.
- **Commands** (after `>`): New chat with <current agent>, New chat with…, New schedule for <current agent>, Create agent, Import agent, Create API key, Switch theme — each only if the role allows it and, where needed, there is a current agent.

## Where each result opens

| Kind | Route |
|---|---|
| Agent | `/:agentId/chat` (its last chat) |
| Chat | `/:agentId/chat/:topic` |
| Message | `/:agentId/chat/:topic?at=<history uid>` |
| Memory | `/:agentId/memory/<bundle>/<path>` |
| Artifact | `/:agentId/artifacts?artifact=<name>` |
| Skill / function | `/:agentId/skills/:slug`, `/:agentId/functions/:name` |
| Schedule / trigger | `/:agentId/tasks/:slug`, `/:agentId/triggers/:slug` |
| Connection | `/:agentId/connections/channels`, `/addons` or `/mcp` |
| Page | its route from the page registry |

The exact paths follow the routes in `webui/app/routes/`; the server's `target` names a route key and params, and the WebUI maps it, so routes can move without an API change.

## Chat at a message (`?at=`)

1. The chat loads as usual. If the entry with that history uid is not on the page, history is loaded back to it (the prompt ruler's load-through path).
2. It is scrolled to the reading line, and marked: a `surface` fill that fades over 1.6 s (base motion; with reduced motion it appears and disappears without fading).
3. `at` is removed from the URL (replace, not push), so Back does not jump again.
4. An entry that no longer exists: the chat opens at its end and nothing is marked.

## States

| State | Shows |
|---|---|
| Server kinds pending | "Searching chats, memory and artifacts…" and 3 skeleton rows; local groups already shown; a late group is inserted below the selection |
| Server failed | local groups kept; one line naming what couldn't be searched, with Try again |
| `indexing: true` | under Chats: "Older messages are still being added." |
| Nothing found | "Nothing in <agent> for “<q>”" (or "Nothing for “<q>”"); a spelling suggestion from local names when one is within one edit; "search every agent" when a chip is set |

## Design components (built in `design/` with stories first)

- `Picker`: `search.prefix?: ReactNode` (chip or `>`), `onFieldKeyDown?`, and `sections[].loading?: boolean` (skeleton rows). Existing uses are unchanged.
- `SearchDialog`: `open`, `onOpenChange`, `children` (an inline `Picker`); centred near the top over a scrim, 600px wide, `surface-float`, `shadow-dialog`, 12px corners; below 1024px a full-screen sheet with Cancel. Dismissal through `useDismiss`.
- `Rail`: `onSearch?: () => void`, `searchActive?: boolean` — a `RailButton` (icon `search`, label "Search", meta "Ctrl K"/"⌘K") directly above the theme button.
- `MobileTopBar`: `onSearch?: () => void` — a 44px search button.

No new color tokens.
