# Contract: UI

The reviewed look is [mockup.html](../mockup.html). Parts are built in `design/` with stories first.

## design

| Component | Change |
|---|---|
| `SecretPicker` (new) | The key button at a field's end and its menu: names, then "Add secret". Built on `Floating` and `Menu`, closed by Escape, an outside press or a choice. Searchable past eight names. |
| `TextField` | `action`: a control at the field's end. |
| `KeyValueEditor` | Per row: the same slot, a line under the row, and plain text instead of dots when the value holds a reference. On a phone the name sits above its value. |
| `SettingsNav` | "Global secrets" under Connections. The group shows if any of its pages may be opened, and only those. |

## webui

- `lib/secretRefs.ts`: find, insert and replace references. Choosing replaces an existing reference, otherwise inserts at the cursor.
- `SecretInput`, used by the server form, addon fields and bot token field. "Add secret" opens the existing secret form over the dialog, then inserts the new name; what was typed stays.
- `/settings/secrets`: the Global secrets page, sharing its list, form and confirmation with the agent's Secrets page. Also a result in search.
- Both pages show "Used by …" or "Not used".
- **Without permission**: no key button. Where a reference is in use, the settings are read-only with a line saying why. Turning off and deleting stay available.
- **Deleting one in use**: the confirmation lists the connections, and for a global secret how many agents each serves.

## Copy

People see "connection", never "integration". The line under a field: "Uses LINEAR_TOKEN, a global secret." or "Uses DISCORD_TOKEN, one of Archivist's secrets." When other text is in the field: "The rest of this field is shown as typed."
