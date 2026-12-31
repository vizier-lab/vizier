# Projects

A **project** is a folder on your computer that an agent works in with you. The chat is in the middle,
and the project's files, specs, terminal and a preview of its pages are beside it.

Projects are part of the **desktop app**, both on This computer and on a server account. They are not
available in a web browser.

## Open a project

In the sidebar, under the agent, choose **Open project** and pick a folder. It does not have to be a git
repository, but branches and changes show only for one that is. Your whole home folder can't be a
project.

The folder stays where it is. Closing a project only takes it off the list.

- **Only the desktop app reads the folder.** What the agent reads from it, and what its commands print,
  passes through the server you are signed in to and is saved in the conversation, like anything else
  you discuss with it.
- A project has as many conversations as you like. They share the folder, unless you give one a branch
  **in a folder of its own**: a git worktree in `.vizier/worktrees/`. Vizier never deletes those.
- With [Remote mode](../app/remote-mode.md) on, you can go on from your other devices. The work still
  happens on this computer, under the same permissions, and questions are answered on this computer.

## What the agent may do

`.vizier/settings.json` in the project says what the agent may do without asking. You can commit it.
`.vizier/settings.local.json` is yours alone; **Always allow** writes there.

```json
{
  "permissions": {
    "preset": "balanced",
    "allow": ["shell:cargo *"],
    "ask": ["edit:migrations/**"],
    "deny": ["shell:docker *"]
  },
  "commands": { "test": ["cargo test"] }
}
```

| Preset | Reads | Runs the `test` commands | Changes files | Runs other commands | Commits |
|---|---|---|---|---|---|
| `cautious` | yes | yes | asks | asks | asks |
| `balanced` | yes | yes | yes | asks | asks |
| `free` | yes | yes | yes | yes | yes |

Without a settings file, or with one that has a mistake, `cautious` applies.

A rule is a kind, or a kind and a pattern: `edit:docs/**`, `read:data/**`, `shell:npm run *`, `commit`,
`test`. `deny` goes before `ask`, and `ask` before `allow`. You can also name your own presets under
`presets`, each with an `extends`.

**These always ask**, whatever the settings say:

- files outside the project, files that may hold credentials (`.env`, keys), git's own files, and
  changes to the settings themselves
- commands that delete or throw away work, publish, push or reach another computer, or use `sudo`
- commands too involved to read for certain, such as ones with variables, `$(…)` or `sh -c`

**A settings file can't give an agent more by itself.** When it asks for more than you accepted, because
someone else changed it or the agent did, you see what would change and nothing widens until you accept.

> **What this does not cover.** The rules are about what the agent starts, not about what a program does
> once it runs: `cargo test` can write anywhere you can. They also cover only the project's tools. If the
> agent has Vizier's own [shell](./storage-shell.md) turned on, that is a separate thing with its own
> settings.

If you don't answer a question within four minutes, the agent goes on without it. The question stays; when
you allow it later, the agent picks it up again.

## Instructions and skills

The agent follows `AGENTS.md` at the top of the folder, or `CLAUDE.md` if there is none. Skills in
`.agents/skills/` and `.claude/skills/` can be started with `/` in the message box, as can `/specify`,
`/plan` and `/tasks`.

Type `@` to point at a file, a folder or something the terminal ran. Mark lines in a file, or words on a
page in the Browser tab, and press **Quote** to talk about them.

## Specs

For a large change you can agree on a spec first: a Markdown file in `specs/`, with requirements, each
with a check.

```markdown
Status: Agreed

- **R1**: Notes begin with a title.
  - Check: `grep -q '^# ' notes.md`
  - Files: `notes.md`
```

A requirement shows as **proven** only after its own check ran and passed, and stops being so when its
files change. The agent can't mark one by itself. A check that is not a command is yours to confirm.
