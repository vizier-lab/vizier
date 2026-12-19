# Contract: command line

Both commands talk to the running daemon over the command socket (`VizierCommandClient`), as `vizier agent ps` and `vizier cleanup` do. They run as the install's administrator unless `--as` is given. Both are new variants of `AgentCommand` in `crates/vizier/src/cli/agent.rs`, served by new `CommandRequest` variants that call `service::agent_file`.

## `vizier agent export`

```text
vizier agent export <AGENT_ID>
    [--parts <LIST>]        memories,journal,artifacts,history  (default: memories,journal,artifacts)
    [--no-parts]            a Vizierfile only
    [--schedules]           include schedules with their on/off
    [--triggers]            include triggers with their on/off
    [-o, --output <FILE>]   default: ./<id>.vz, or ./<Name>.Vizierfile with --no-parts
    [--unpacked <DIR>]      write the archive's tree into DIR instead of a zip
    [--as <USER>]           check as this person instead of the administrator
    [-c, --config <PATH>]
```

- `--parts` and `--no-parts` conflict, as do `-o` and `--unpacked`.
- `--unpacked` refuses a DIR that exists and isn't empty.
- **Exit codes**: 0 written; 1 refused (prints the reason: unknown agent, not allowed, `history` not allowed); 2 bad arguments.
- **Output**: one line, `Wrote pele.vz (4.8 MB: 214 memories, 61 journal entries, 12 artifacts)`.

## `vizier agent import`

```text
vizier agent import <FILE|DIR>
    [--dry-run]
    [--id <ID>]                         default: the file's ID, or the next free one
    [--name <NAME>]
    [--model <PROVIDER/MODEL>]          replaces the file's model
    [--integration <NAME>.<PATH>=<VALUE>]...   a key the integration needs, e.g. github.env.GITHUB_TOKEN=env:GH_TOKEN
    [--secret <NAME>=<VALUE>]...        VALUE may be env:VAR or file:PATH
    [--drop <NAME>]...                  leave an integration or secret out
    [--skip-part <PART>]...             memories|journal|artifacts|history
    [--no-schedules] [--no-triggers]
    [--off <SLUG>]...                   import a schedule or trigger switched off
    [--as <USER>]                       owner of the new agent and whose role is checked
    [-c, --config <PATH>]
```

- `env:VAR` and `file:PATH` are read by the CLI process, and the value is sent over the local socket, never printed.
- **`--dry-run`** prints the import plan and exits 0 if the import would succeed with the given arguments, or 1 with a list of what is missing:

```text
Pele  (pele.vz, 4.8 MB, Vizier 0.18.3, 2026-12-19 14:02)
  id         pele            free
  model      anthropic/claude-sonnet-5-5   connected
  parts      memories 214 · journal 61 · artifacts 12
  brave      addon/brave-search   needs api_key        missing
  github     mcp/stdio            needs env.GITHUB_TOKEN  given
  OPENWEATHER_KEY  secret          given (env)
  schedules  weekly-digest  on
  left out   shell (role can't give shell access)
Missing: brave.api_key
```

- **For real**: the same checks, then the all-or-nothing create (research R5).
- **Exit codes**: 0 created (prints `Imported Pele as pele`); 1 refused or failed (prints the reason, and states that nothing was created); 2 bad arguments.
