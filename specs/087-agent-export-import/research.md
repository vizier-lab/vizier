# Research: Export and Import Agents

Decisions behind [plan.md](plan.md). Each lists what was chosen, why, and what was turned down.

## R1. The Vizierfile is YAML

**Decision**: The Vizierfile is a YAML document named `Vizierfile`, or `<name>.Vizierfile` when saved on its own. Its first keys are `format: 1` and `vizier_version: "0.18.3"`. It is read with `serde_yaml`, as `.vizier.yaml` is.

**Rationale**: The spec asks for plain text that a person can read and change (FR-002). The agent's prompt is long text with many lines, and YAML block scalars (`|`) keep it readable. `serde_yaml` is already in the workspace and used by `vizier-core`, so no dependency is added.

**Alternatives**: JSON was turned down: a long prompt becomes one escaped line. TOML was turned down: it isn't in the tree, and nested arrays of tables (requirements, triggers) read poorly in it.

## R2. A `.vz` is a zip with a JSON manifest

**Decision**: A `.vz` is a deflate zip with this layout. An unpacked folder is the same tree on disk.

```text
manifest.json
Vizierfile
memory/<bundle>/<path>.md          one document per memory, frontmatter + body
journal/entries.jsonl              one learning entry per line
artifacts/<artifact-name>/artifact.json
artifacts/<artifact-name>/content  latest version's bytes
history/<n>.jsonl                  one conversation per file: a header line, then its messages
```

The manifest holds `format`, `vizier_version`, `written_at`, the parts with their counts and byte sizes, and a SHA-256 per file (FR-003).

**Rationale**:

- `zip` (deflate only) is already a dependency of `vizier-core` and `vizier-http`. Memory bundles already export as a zip of markdown files (`BundleMemoryStore::export_bundle`), so the memory layout and its frontmatter serializer are reused as they are.
- A zip can be read in any order. Checking a file (FR-013, SC-006) means reading the manifest and hashing each entry without unpacking anything to disk, and inspecting the Vizierfile needs only that one entry.

**Alternatives**: `tar.gz` was turned down. It is in the tree too, but it has to be read from the start to find the manifest, and a tar wrote nothing the memory export doesn't already do as a zip.

## R3. Keys never reach the file: strip through the kind's own listing

**Decision**: An integration's exported `settings` are its stored settings minus every path its kind declares as `FieldType::Secret`. This is the listing that redaction and encryption already use (`integrations/mod.rs`, the secret paths of a kind). Removed paths are listed by name in the requirement's `needs`, so the import page knows which keys to ask for. Secrets export as the `SecretRecord` name and description, never through `get_agent_secret`. Trigger settings go through their own secret fields the same way, and a webhook trigger's address and secret are dropped.

A test runs through every registered kind, exports an integration whose secret fields hold a marker, and asserts the marker appears nowhere in the archive. A second test does the same for secrets and triggers (SC-003).

**Rationale**: One listing of what is secret, already relied on for encryption at rest, means a new kind with a secret field is stripped without anyone remembering to add it here.

**Alternatives**: A deny-list of key names ("token", "key") was turned down: it misses fields named otherwise. Exporting encrypted values was turned down by the spec (Assumptions).

## R4. Import has two calls, and the server keeps no state between them

**Decision**:

1. `inspect` takes the file and answers an **import plan**: a `CreateAgentRequest` prefilled from the Vizierfile, the file's facts, its parts with counts and sizes, each requirement with whether it is met, what is left out and why, and notes. It writes nothing.
2. `create` takes the file again, with the person's choices: the edited agent request, parts kept, schedules and triggers kept with their on/off, requirement answers (keys, secret values, a removed integration), and the chosen model.

The WebUI keeps the picked `File` in memory between the two calls, and drops it when the page is left (spec edge case: "the file they picked is forgotten"). Each call spools the upload to a temp file (`tempfile`, already a dependency) that is dropped when the request ends.

**Rationale**: This matches "keep the first version simple": no staged import rows, no expiry or cleanup job, and nothing to leak if the person walks away. The second upload costs one more transfer. On desktop that transfer is local, and on a server it is the same file the person just picked.

**Alternatives**: An upload token with a server-side staging area was turned down: it needs storage, expiry and cleanup for a convenience. Parsing the archive in the browser was turned down: checking and the role rules belong in core (CLAUDE.md, "Authorization lives in core"), and the CLI needs the same code.

## R5. All or nothing: stage under the new ID, then create, and purge on failure

**Decision**: `create` runs these steps in order:

1. **Check again**: the file, the role (`agents:create`, plus each feature permission the kept items need), the effective integration kinds, that the ID is free, and that every needed requirement is answered. A failure here writes nothing.
2. **Reserve the ID** in-process (`Services` holds the set of IDs being imported). `agents::create` and a second import refuse a reserved ID.
3. **Stage** every per-agent row under the new ID while no agent with that ID exists:
   - memories through `import_bundle`'s store path with `RevisionTrigger::Import`, and no passages yet;
   - the journal with its entries marked as imported;
   - artifacts: blobs, then rows;
   - conversations;
   - integrations through `integrations/service.rs`, with the file's settings and the keys given;
   - secrets;
   - skills;
   - functions;
   - schedules and triggers, all **inactive**.
4. **Create** through `AgentsClient::create`. The host builds the agent before it persists anything (`handle_create` → `start_build` → `finish_create`), so a refused provider key fails here with nothing of the agent's own written. On start, `seed_identity` leaves the imported `core/soul` alone (it seeds only when absent), and `reconcile_agent_passages` indexes every imported document that has no passages. `refresh_integrations` already reads integrations written before the agent existed.
5. **Turn on** the schedules and triggers the person kept on, in one storage call.
6. **Release** the reservation.

On a failure in steps 3–4, the staged rows are removed by the delete path that `delete_agent` already uses (`delete_agent_data` and the rest, in one transaction), followed by the artifact blobs and the agent's skill scope. On a failure in step 5, the agent exists and is running, so it is removed through `AgentsClient::delete`, the same path as Delete on Config. The WebUI's pending tile goes in both cases, because `useCreate` treats the import call like a create call.

**Rationale**:

- The scheduler fires every active task with no regard to whether its agent runs (`tick_tasks` reads `get_task_list(None, Some(true))`). That is why schedules and triggers are staged off and turned on only after the agent has started (FR-023, "before … its first schedule").
- Staging before create means the agent never appears in the list (and so on anyone's rail) until it has started with everything in place (story 6).
- The delete path already removes every per-agent table, and `fence_tests`/delete tests already pin it, so the purge has nothing new to forget.

**Alternatives**:

- Create first and then fill in: the agent would be on the rail and answering before its memories exist. Turned down.
- One database transaction around everything: blobs and the host's build aren't transactional, and SQLite would hold the write lock for minutes on a large file. Turned down.
- A storage-backed reservation row, to cover two gateways importing the same ID at the same moment: turned down for now. In a Fleet the window is one create call wide, and `handle_create` refuses an ID that has an agent row. The gap is noted in the plan's Complexity Tracking.

## R6. Who may export and import: in `access.rs`, reused

**Decision**:

- Export requires `may(who, agent, AgentAction::EditConfig)`. That is the owner, `agents:manage_all` or a system role, and never a share grant (FR-007, 007a). Chat history also requires `perm::SHARE_CONVERSATIONS` (FR-009). No other permission is checked (FR-007b).
- Import requires `perm::CREATE`. Each kept item that needs a feature permission is checked with the same rule `check_capabilities` and the per-feature `require` calls use: shell → `agents:shell`, functions → `agents:functions`, secrets → `agents:secrets`, integrations → `agents:integrations`, a webhook trigger with a public address → `agents:public_webhooks`.
- `inspect` puts each failed check in `left_out` instead of refusing. `create` refuses a kept item the role can't give, so a hand-made request can't get past what the page hides (FR-031).

**Rationale**: These are the checks Config and Custom already use, applied in one place in `service/agent_file.rs`, so HTTP, CLI and desktop all go through them.

## R7. Export is a GET that streams the file

**Decision**:

- `GET /api/v1/agents/{id}/export?parts=memories,journal,artifacts&schedules=1&triggers=1` answers the file with `Content-Disposition` naming it: `application/zip` for `.vz`, `application/yaml` for a Vizierfile alone.
- `GET /api/v1/agents/{id}/export/summary` gives the dialog its counts, sizes, whether chat history is allowed, and how many other people wrote in the chats.

In the browser the transport downloads it. On desktop the transport calls the existing `save_file` command, which opens the system save dialog and streams a GET to the chosen path, unchanged.

The dialog may be closed while packing: the request goes on in the background, and a toast says when the file has been saved (FR-010).

**Rationale**: The desktop app's `save_file` already takes a GET path, so a GET needs no new desktop command. The export reads a consistent snapshot: memory and history rows are read inside one read transaction per table group, and artifacts are read at the version current when the export started (spec edge case).

**Alternatives**: An export job with progress polling was turned down for the first version (no server state).

## R8. Memories export with the existing serializer and import without passages

**Decision**: Each bundle is written with `serialize_markdown(MemoryFrontMatter, content)` under `memory/<bundle>/`, `core/soul` included, so paths and `[[artifact:name]]` links survive (FR-006). Import writes documents through a new `BundleMemoryStore` method that takes all bundles at once and allows the core bundle, since this is a new agent. It records `RevisionTrigger::Import` (FR-028) and skips passages; the start-time reconcile indexes them.

**Rationale**: `import_bundle` refuses the core bundle on purpose, because it's meant for adding to a live agent. An agent that doesn't exist yet has no identity to protect, and its soul must come from the file.

## R9. Conversations keep their authors as text

**Decision**: Exported history carries each message's role, content, time and the author's display name as it was. Imported conversations become sessions of a new `Imported` channel kind owned by the importer, so they are listed for the importer only. They aren't continued by channels or picked up by reflection: `Retention::Whole`, and `learning_progress` is written as already read. Each message's author is stored as a name label, never a user id (FR-027).

**Rationale**: The old install's user ids mean nothing here, and mapping them to accounts would be a guess (spec Assumptions). Marking the conversations as read keeps an import from starting a wave of reflections on old chats.

**Alternatives**: Restoring them as the original channel kinds (Discord, chat) was turned down: they'd point at bots and people that don't exist here.

## R10. The command line

**Decision**: Two new subcommands under `vizier agent`, which reach the daemon over the command socket the way `vizier agent ps` and `vizier cleanup` do:

- `vizier agent export <id> [--parts memories,journal,artifacts,history] [--schedules] [--triggers] [-o FILE|--unpacked DIR]`
- `vizier agent import <FILE|DIR> [--dry-run] [--id ID] [--model PROVIDER/MODEL] [--integration NAME.KEY=VALUE]... [--secret NAME=VALUE | --secret NAME=env:VAR]... [--drop NAME]... [--skip-part PART]... [--as USER]`

They run as the install's administrator (the command socket is local and owner-only), or as `--as` for checking a person's role limits. The dry run prints the import plan.

**Rationale**: Same service functions, same checks (FR-031). Passing `env:VAR` keeps secrets out of shell history (FR-030).

## R11. The desktop app opens `.vz` files

**Decision**:

- Add `bundle.fileAssociations` for `vz` and `Vizierfile` in `tauri.conf.json`.
- Read the path from the launch arguments, from the single-instance plugin's forwarded arguments on Windows and Linux, and from `RunEvent::Opened` on macOS. All three feed one `open_import(path)` that tells the WebUI to open the import page with that file.
- The file is read by the desktop shell and handed to the WebUI through the transport, never by the WebUI touching the filesystem.

**Rationale**: `tauri-plugin-single-instance` and `deep-link` are already there for `vizier://` links, and this follows them. One code path for all three operating systems (memory: same on every OS).

## R12. Versions

**Decision**:

- `format` is an integer: 1 now.
- A file with a higher `format` is refused with "made by a newer Vizier; update to import it" (FR-014).
- A file with a known `format` and a higher `vizier_version` is read leniently: unknown keys are collected and listed in a note, never an error.
- Older formats keep being read. Refusing them is tracked in #82 only when one exists.

**Rationale**: The spec separates the two versions (Assumptions), and lenient reading of unknown keys is what makes "newer Vizier, same format" work.
