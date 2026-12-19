# Contract: WebUI

The screens are the approved mockup, [`design/mockups/agent-export-import.html`](../../../design/mockups/agent-export-import.html). This contract names the pieces and what they reuse. Nothing here is a new kind of screen.

## design/ (built first, each with a story)

| Component | Where | What |
|---|---|---|
| `RailCreateDialog` | `Shell/RailCreateDialog.tsx` | Gains an optional `onImport`. When it is given, an "Import agent" row ("From a file exported from Vizier") sits between New agent and New app. A story with and without it. |
| `ExportDialog` | `Agents/ExportDialog.tsx` (new) | Built on `Dialog`. A line saying what always goes, a switch row per part with its count, the history warning line, the file line, and Export. Packing state. Closes on Escape, an outside press and its close. |
| `ImportFileSection` | `Agents/ImportFileSection.tsx` (new) | "From the file": the facts row, the newer-version note, a switch row per part. Uses the existing section and row components. |
| `RequirementRow` | `Agents/RequirementRow.tsx` (new) | One integration or secret: icon, name, purpose, state ("Needs its API key", "Needs a value", "Ready"), and a Set up / Change button. A danger state for Create's refusal, like the field errors on Custom. |
| `LeftOutNote` | `Agents/LeftOutNote.tsx` (new) | The note at the top listing what is left out and why. Built on the existing `Notice`. |

Stories show both themes, and every state in the mockup.

## webui/

| Piece | What |
|---|---|
| `api/transport/` | `exportSummary(id)`, `exportUrl(id, choice)` with a browser download or desktop `save_file`, `inspectImport(file)`, and `importAgent(file, choices)`, all multipart. Nothing outside transport calls `fetch`. |
| `screens/shell/ShellRail.tsx` | Passes `onImport` when the person may create agents. It opens a hidden `<input type=file accept=".vz,.Vizierfile,Vizierfile">`, calls `inspectImport`, and on success navigates to `/agents/new?import=1` with the file and plan held in `lib/importDraft.ts`. On failure it shows an error toast with the reason ("Nothing was changed"). |
| `lib/importDraft.ts` | Holds the picked `File` and its `ImportPlan` in memory for one page visit, like `agentDraft.ts` holds a draft. It's cleared when the page is left. |
| `routes/agent-new.tsx` / `NewAgent.tsx` | With an import draft: the title is "Import ‹name›", the form is prefilled from `plan.agent`, `ImportFileSection` comes first, `LeftOutNote` sits on top, the Channels, MCP servers, Secrets, and Schedules and triggers sections come after Addons, and "Use Guided instead" is hidden. The blocker text is "Discard this import?". |
| Validation | Custom's own validation runs first, then the unmet requirements, as one problem list. Create scrolls to the first problem, the same code path as a missing name. |
| Set-up forms | Addons, channels and MCP servers open the existing add-integration form in "draft" mode. It fills in from the requirement's settings, leaves the `needs` fields empty, saves to the draft instead of the server, and adds "Remove from this import". Secrets open the existing set-secret form in the same draft mode. |
| `lib/createAgent.ts` (`useCreate`) | Gains an import variant that calls `importAgent` in place of `createAgent`. The pending tile, the "‹name› is ready" toast, the chat opening, and the refusal Notice with "‹name› wasn't imported" are shared code. |
| `routes/agent-config.tsx` | An Export section above Delete with "Export…" when the caller may edit the config (the page is already gated on that). It opens `ExportDialog`. |
| Desktop open | `transport/tauri.ts` listens for the shell's `import-file` event and hands the bytes to the same path as the rail's +. |

## Words

The strings are the mockup's, collected in one place so the page and its stories agree:

- "Import agent"
- "From a file exported from Vizier"
- "Import ‹name›"
- "From the file"
- "Needs its API key"
- "Needs its token"
- "Needs a value"
- "Left out"
- "Discard this import?"
- "Importing…"
- "‹name› is ready"
- "‹name› wasn't imported"
- "That file can't be imported"
- "Nothing was changed."
