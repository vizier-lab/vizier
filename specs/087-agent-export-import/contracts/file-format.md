# Contract: the Vizierfile and the `.vz` archive, format 1

This file format is a public contract. Files written by this version must stay readable by every later version, and a change to the structure raises `format`. Field meanings are in [../data-model.md](../data-model.md).

## Vizierfile

```yaml
format: 1
vizier_version: "0.18.3"

agent:
  id: pele
  name: Pele
  description: Plans trips and keeps notes on places
  profile:
    sigil: P
    avatar: data:image/png;base64,iVBORw0…   # only when the face is an uploaded picture
  system_prompt: |
    You are Pele. You help plan trips…
  model:
    provider: anthropic
    model: claude-sonnet-5-5
  thinking_depth: medium
  tools:
    fetch: true
    http_client: true
    read_image: true
    shell: null
  reflection_enabled: true
  dream_schedule: "0 3 * * *"

skills:
  - name: itinerary
    description: Lay out a day-by-day plan
    body: |
      …
    resources:
      template.md: |
        …

functions:
  - key: currency
    name: Convert currency
    description: Convert an amount between currencies
    category: travel
    enabled: true
    source: |
      def run(amount, from_, to): …

requires:
  model:
    provider: anthropic
    model: claude-sonnet-5-5
  integrations:
    - name: brave
      kind: addon/brave-search
      family: addon
      purpose: Web search
      settings: { safe_search: moderate }
      needs: [api_key]
    - name: discord
      kind: channel/discord
      family: channel
      settings: { respond_to: mentions }
      needs: [token]
      needed: false
    - name: github
      kind: mcp/stdio
      family: mcp
      settings: { command: github-mcp-server, args: [stdio] }
      needs: [env.GITHUB_TOKEN]
  secrets:
    - name: OPENWEATHER_KEY
      purpose: Weather lookups in the currency function
      used_by: [currency]

schedules:
  - slug: weekly-digest
    title: Weekly digest
    instruction: Summarise the week's notes
    schedule: { cron: "0 9 * * 1" }
    active: true

triggers:
  - slug: new-booking
    kind: webhook
    instruction: File the booking under its trip
    settings: {}
    active: true
```

Reading rules:

- `format` missing or greater than the reader's: refuse, saying the file was made by a newer Vizier.
- Unknown keys anywhere: keep reading, and collect each key's dotted path for the note.
- A missing optional section (`skills`, `functions`, `schedules`, `triggers`, `requires.integrations`, `requires.secrets`) means none.
- `agent.id` and `agent.name` are required. Every other `agent` field falls back to Custom's default.
- `needed` defaults to `true`.
- Requirement `name`s are unique within their list. A duplicate refuses the file.

Writing rules:

- Keys are written in the order shown.
- Strings with line breaks are written as block scalars.
- Nothing in [Never written](#never-written) appears.

## `.vz` archive

A zip file: deflate or stored entries only, no encryption, UTF-8 names, `/` separators.

```text
manifest.json
Vizierfile
memory/core/soul.md
memory/notes/places/lisbon.md
journal/entries.jsonl
artifacts/lisbon-map/artifact.json
artifacts/lisbon-map/content
history/1.jsonl
```

`manifest.json`:

```json
{
  "format": 1,
  "vizier_version": "0.18.3",
  "written_at": "2026-12-19T14:02:11+07:00",
  "agent_name": "Pele",
  "parts": {
    "memories": { "count": 214, "bytes": 1832211 },
    "journal": { "count": 61, "bytes": 40211 },
    "artifacts": { "count": 12, "bytes": 3021933 }
  },
  "files": {
    "Vizierfile": "9f2c…",
    "memory/core/soul.md": "41ab…"
  }
}
```

Checking rules (all must pass before a plan is answered):

1. `manifest.json` and `Vizierfile` exist, and the manifest's `format` matches the Vizierfile's.
2. Every entry other than `manifest.json` is listed in `files`, and every listed file exists. Its SHA-256 matches.
3. No entry name is absolute, contains `..` or `\`, or starts with a drive letter. No entry is a symlink.
4. Each part's file count matches `parts.<part>.count`: memories as `.md` files under `memory/`, artifacts as folders, history as files, and the journal as lines.
5. Limits: entries ≤ 100,000, any single entry ≤ 2 GiB uncompressed, total uncompressed ≤ 8 GiB, and the ratio of uncompressed to compressed ≤ 200 per entry (a zip bomb guard).

An unpacked folder is read by the same rules, with its files in place of entries. `manifest.json` may be missing from a folder, and then no checksums are checked. This is what lets a person keep a folder under version control and edit it.

## Never written

Anywhere in the Vizierfile, manifest or parts:

- values of `FieldType::Secret` fields, agent secrets, provider keys
- webhook addresses and secrets
- owner, `shared_to`, user ids, platform links, account names, API keys
- usage, task runs, trigger events and runs, notifications
- artifact ids, session ids, install-bound URLs

`tests/agent_file_secrets.rs` writes markers into every one of these places and asserts that no exported byte contains a marker.
