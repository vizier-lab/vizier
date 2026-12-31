# Contract: project settings and decisions

## Files

`.vizier/settings.json` is shared and committed. `.vizier/settings.local.json` is personal; Vizier adds it and `.vizier/worktrees/` to the repository's `info/exclude`, not to the project's `.gitignore`.

```json
{
  "permissions": {
    "preset": "backend",
    "allow": ["shell:just *"],
    "ask": ["edit:migrations/**"],
    "deny": ["shell:docker *"]
  },
  "presets": {
    "backend": {
      "extends": "balanced",
      "allow": ["shell:cargo *"],
      "ask": ["commit"]
    }
  },
  "commands": {
    "test": ["cargo test", "npm run typecheck"]
  }
}
```

An unknown key is a warning. An unknown preset, a loop in `extends`, an unreadable rule or invalid JSON makes the whole file invalid: `cautious` applies and the workspace names the problem. A preset may not take a built-in name.

## Rules

`<kind>` or `<kind>:<pattern>`.

| Kind | Pattern | Covers |
|---|---|---|
| `read` | path glob | reading and searching in the project |
| `edit` | path glob | writing files in the project |
| `test` | none | a command that begins with an entry of `commands.test` |
| `shell` | words, `*` last | any other command |
| `commit` | none | `git commit` |
| `external` | tool name | MCP and client tools, and `http`-like tools that send data |

`shell:cargo *` matches `cargo` and anything after it, never `cargo-foo`.

## Built-in presets

| | cautious | balanced | free |
|---|---|---|---|
| `read` | allow | allow | allow |
| `test` | allow | allow | allow |
| `edit` | ask | allow | allow |
| `shell` | ask | ask | allow |
| `commit` | ask | ask | allow |
| `external` | ask | ask | ask |

`free` applies only when the person chose it. With no file, or an invalid one, `cautious` applies and the workspace says so; for a missing file it offers to create one with `balanced`.

## Always asked, under every preset

An `allow` rule does not lift these; a `deny` rule does apply.

- **outside**: a path that resolves outside the project after links are followed
- **secret**: `.env*` except `.env.example`, private keys, credential files
- **settings**: `.vizier/settings*.json`
- **destructive**: `rm` with `-r`, `git reset --hard`, `git clean`, forced checkout or branch deletion, `dd`, `mkfs`
- **leaving the machine**: `git push`, publishing (`cargo publish`, `npm publish`), `gh`, `ssh`, `scp`, `rsync` to a host, deploy tools in the built-in table
- **raising rights**: `sudo`, `doas`, `su`

## Order

1. `deny` rule → deny, even with an approval
2. A matching unused approval → allow, and mark it used
3. Always asked → ask
4. `ask` rule → ask
5. `allow` rule → allow
6. The preset's answer for the kind
7. Otherwise ask

A local file's rules are read with the shared file's; the stricter wins, except that a local `allow` may lift a preset's ask.

## Reading a command

The line is split at `&&`, `||`, `;`, `|`, `&` and newlines into simple commands, and **each** is decided; the strictest answer is the line's. A redirect to a file is an `edit` of that file.

The line is **unclear**, and asks, when it has: command or process substitution, backticks, a variable in the place of the program, `eval`, `source`, `exec`, a here-document, a function or alias definition, control words (`if`, `for`, `while`), unbalanced quotes, `sh -c` and its relatives, `xargs`, `find -exec` or `-delete`, or `git -c` and `git --exec-path`. Leading assignments and `env`, `time`, `nice` and `nohup` are looked through.

On Windows a line is only compared whole with `commands.test` and exact `shell` rules; anything else asks.

**In `free`, an unclear line still asks.** This is stricter than "shell is allowed" and is meant.

Stricter than the above, as built: any `$` expansion, brace expansion, subshell or comment makes a line unclear, and so do assignments that steer programs (`PATH`, `LD_*`, `GIT_*`) and git subcommands Vizier does not know. An argument that names a path outside, a secret or the settings asks. Paths in `.git/` always ask, as do more git commands that lose work (`restore`, `checkout --`, `stash drop`). There is no built-in list of harmless commands, so `ls` asks under `balanced`. Reading a settings file does not ask.

## Not covered

What an allowed program does is not seen. See "Known limit" in [plan.md](../plan.md).

## Accepting settings

`accepted` is the content the person last accepted. With `now` the content on disk:

| | In force |
|---|---|
| `now` = `accepted` | `now` |
| `now` differs | for each action, the stricter of the two |
| never accepted | for each action, the stricter of `now` and the ceiling |

`commands.test` counts as widening when an entry is added.
