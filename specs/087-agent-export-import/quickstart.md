# Quickstart: export and import end to end

Everything runs offline on `dummyplug` agents. Two installs are two workspaces: **A** is `just run` with `dev.vizier.yaml`, and **B** is a second config whose `workspace` and port differ. Automated versions of these checks go in `tests/dummyplug_e2e.rs` (`agent_file_*`) and in the `agent_file` unit tests. Steps that need a real model are marked **live**; there are none.

## Setup on A

1. Create agent `pele` on `dummyplug`, with fetch on and shell on (as the administrator).
2. In its chat, send `tools`, then `memory_write`, then:

   ```json
   {"bundle":"notes","path":"places/lisbon","title":"Lisbon","content":"Trams. See [[artifact:lisbon-map]]."}
   ```

   **Expect**: the reply echoes a saved document.
3. Attach `map.png`, then send `tools`, `promote_artifact`, `{"name":"lisbon-map","file":"map.png"}`. **Expect**: an artifact named `lisbon-map`.
4. On its Addons page, add Brave Search with the key `BRAVE-MARKER-123`. On Secrets, add `OPENWEATHER_KEY` = `SECRET-MARKER-456`.
5. Add a schedule `weekly-digest` (on, `0 9 * * 1`), a schedule `paused` (off), and a webhook trigger `new-booking` (on).
6. Wait for a reflection (or send `checkpoint`) so the learning journal has one entry.

## 1. Who sees Export (story 1, scenarios 1–3)

- As the owner: open Config. **Expect**: an Export section above Delete.
- Share `pele` with user `sam` at Full. As `sam`: **Expect**: no Config, and `GET /api/v1/agents/pele/export/summary` answers 403.
- As a user whose role has only `agents:view_all`: **Expect**: Config has no Export, and the summary call answers 403.

## 2. Export a `.vz` (story 1)

Press Export…

- **Expect**: Memories, Learning journal and Artifacts are on, and Chat history, Schedules and Triggers are off. The counts are 2 memories (`core/soul` and `notes/places/lisbon`), 1 entry and 1 artifact.
- Switch on Schedules and Triggers, then press Export. **Expect**: `pele.vz` downloads.
- Unzip it. **Expect** the layout in `contracts/file-format.md`, and that `memory/notes/places/lisbon.md` contains `[[artifact:lisbon-map]]`.
- **Expect** no secret leaks: this command prints nothing.

  ```sh
  unzip -p pele.vz | grep -a -e BRAVE-MARKER -e SECRET-MARKER -e '/hooks/'
  ```

- The Vizierfile lists `brave` with `needs: [api_key]`, and `OPENWEATHER_KEY` as a secret.
- **Expect**: `pele` kept answering throughout. Send `hello` during the export and get the echo back.

## 3. Chat history needs its permission (story 1, scenario 10)

As an owner whose role lacks `agents:share_conversations`, open Export….

- **Expect**: Chat history is off, can't be switched on, and gives the reason.
- **Expect**: `GET …/export?parts=history` answers 403.

## 4. A damaged file is refused (story 2, scenario 4)

Flip one byte inside `memory/notes/places/lisbon.md` in a copy of `pele.vz`. On **B**, press + → Import agent and pick the copy.

- **Expect**: within 5 s an error toast says the file can't be imported and nothing was changed, and no page opens.
- Repeat with a Vizierfile whose `format: 99`. **Expect**: the message says to update Vizier.

## 5. Import on B (stories 2–5)

On **B**: press + → Import agent and pick `pele.vz`.

- **Expect**: the page is titled "Import Pele" with "From the file" first, showing three parts all on.
- **Expect**: Model shows dummyplug, which is connected on **B**.
- **Expect**: Addons lists Brave Search with "Needs its API key", and Secrets lists `OPENWEATHER_KEY` with "Needs a value".
- **Expect**: Schedules and triggers shows weekly-digest on, paused off, and new-booking on.
- Press Create agent. **Expect**: nothing is created, the page scrolls to Brave Search, and both requirements turn red.
- Set the Brave key to `x` and the secret to `y`. Change nothing else, then press Create agent.
- **Expect**: the button says "Importing…", the rail shows a starting tile, then "Pele is ready", and the chat opens.
- In the chat, send `tools`, `memory_read`, `{"bundle":"notes","path":"places/lisbon"}`. **Expect**: the document, with its artifact link resolving to `lisbon-map`.
- Send `tools`, `memory_read`, `{"bundle":"core","path":"soul"}`. **Expect**: A's identity text, not a freshly seeded one.
- On Memory, open the document's history. **Expect**: one version, marked imported.
- **Expect**:
  - the Learning page shows the one entry;
  - Artifacts shows `lisbon-map`, with the same bytes as on A;
  - Addons shows Brave Search on `pele`;
  - Secrets shows `OPENWEATHER_KEY` is set;
  - Tasks shows weekly-digest on and paused off;
  - Triggers shows new-booking on, with an address that differs from A's.
- `POST` to A's old webhook address on **B**. **Expect**: 404.

## 6. All or nothing (story 6)

On **B**, add a custom provider `broken` whose key is refused. Edit a copy of the Vizierfile so the model is `broken/any`, then import it with every requirement filled in.

- **Expect**: the page comes back with "Pele wasn't imported" and the provider's reason, with every choice kept, and the rail's starting tile goes.
- **Expect** nothing is left behind: this query prints `0`.

  ```sh
  sqlite3 <B workspace>/vizier.db "SELECT (SELECT count(*) FROM agent WHERE agent_id='pele-2') + (SELECT count(*) FROM memory_node WHERE agent_id='pele-2') + (SELECT count(*) FROM integration_attachment WHERE agent_id='pele-2') + (SELECT count(*) FROM task WHERE agent_id='pele-2') + (SELECT count(*) FROM agent_trigger WHERE agent_id='pele-2');"
  ```

- **Expect**: `<B workspace>/artifacts/pele-2/` does not exist.

## 7. Role limits (story 7)

On **B**, as a user with the Chat preset role, import `pele.vz`.

- **Expect**: a "Left out" note lists shell access and the webhook trigger with the role reason. Neither is offered on the page.
- Create it. **Expect**: the agent has no shell and no trigger.
- Send `POST /api/v1/agents/import` with `choices.triggers = {"new-booking": true}`. **Expect**: 422 `not_allowed`.

## 8. Command line (story 8)

```sh
vizier agent export pele --schedules -o pele.vz            # on A
vizier agent export pele --unpacked pele-dir               # on A
vizier agent import pele.vz --dry-run                      # on B: exit 1, "Missing: brave.api_key, OPENWEATHER_KEY"
vizier agent import pele.vz --id pele-cli --integration brave.api_key=x --secret OPENWEATHER_KEY=env:OWK   # exit 0
vizier agent import pele-dir --id pele-dir --drop brave --drop OPENWEATHER_KEY   # exit 0: a folder imports too
```

**Expect**: `pele-cli` matches step 5's agent.

## 9. Round trip (SC-007)

Export `pele` from **B** with the same choices and import it on **A** as `pele-back`. Export that agent too.

- **Expect**: its Vizierfile equals the first one except `vizier_version`, `agent.id`, and the manifest's `written_at`.

## 10. Desktop (story 9)

With the desktop app built (`just app-build`), open `pele.vz` from the file manager on Windows, macOS and Linux.

- **Expect**: the app comes forward on "Import Pele".
- As a user who may not create agents: **Expect**: a message, and no page.
