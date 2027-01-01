# Projects

A **project** is a folder on your computer that an agent works in with you. The chat is in the middle,
and the project's files, specs, terminal and a preview of its pages are beside it.

Projects are part of the **desktop app**, both on This computer and on a server account. They are not
available in a web browser.

## Open a project

In the desktop app, start a new chat with the agent and press **open a project** under its greeting, or press
**+** in the far-left rail and choose **Open a project**. Then pick a folder. It does not have to be a git
repository, but branches and changes show only for one that is. Your whole home folder can't be a
project.

The folder stays where it is. Closing a project only takes it off the list.

- **Only the desktop app reads the folder.** What the agent reads from it, and what its commands print,
  passes through the server you are signed in to and is saved in the conversation, like anything else
  you discuss with it.
- A project has as many conversations as you like. They share the folder, unless you give one a branch
  **in a folder of its own**: a git worktree in `.vizier/worktrees/`. Vizier never deletes those.
- To delete a conversation, point at it in the sidebar and press its trash button. The project's files
  stay.
- With [Remote mode](../app/remote-mode.md) on, you can go on from your other devices. The work still
  happens on this computer, under the same permissions, and questions are answered on this computer.

## What the agent may do

`.vizier/settings.json` in the project says what the agent may do without asking. You can commit it.
`.vizier/settings.local.json` is yours alone; **Always allow** writes there.

The first button at the top of the **Project** tab names the preset in force. Press it to choose another. Your
choice is written to your own file, and goes before the project's.

When the agent asks to run a command, the card shows the command, and above it what the agent says it is
for. Those are the agent's words: nothing checks that they are true.

```json
{
  "permissions": {
    "preset": "auto",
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
| `auto` | yes | yes | yes | reviewed | reviewed |
| `free` | yes | yes | yes | yes | yes |

Without a settings file, or with one that has a mistake, `cautious` applies. A project without one offers to
create it with `auto`.

A rule is a kind, or a kind and a pattern: `edit:docs/**`, `read:data/**`, `shell:npm run *`, `commit`,
`test`. `deny` goes before `ask`, and `ask` before `allow`. You can also name your own presets under
`presets`, each with an `extends`.

### Auto

With `auto`, a second model answers most questions in your place. Before a command runs, it compares it with what
you asked for in the conversation, and lets it run, turns it back, or leaves it to you.

- It sees only what **you** wrote, the command, the project files the command starts, and facts such as the
  branch. It doesn't see what the agent says, so the agent can't talk it into something.
- To push, publish, reach another computer or write outside the project, it needs your own words for it, such as
  “push it when the tests pass”. Vizier checks that you wrote them.
- **Still yours alone:** credentials, git's own files, the settings, `sudo`, and whatever an `ask` rule of yours
  names. `deny` stays no.
- When it can't tell, gives no clear answer or can't be reached, you are asked. After it turned back three
  commands in a row, or ten in all, you are asked until you write again.

What it reviewed shows under the agent's work with a shield. Press a line to see why, and the words of yours it
rested on. Something it **turned back** can be allowed once from there. In **Terminal**, a shield marks the
commands it let run.

> **Auto can be wrong, and it is not a sandbox.** A program it lets through can do anything you can. How often it
> is wrong depends on the model, and Vizier has no measured figures for it yet. For work where a mistake is
> costly, use `balanced`.

Each review is a small model call, listed as **Action review** under Usage. It uses the agent's own model with low
effort, unless you choose another under **Config → Model → Action review**. On a server account, the server has to
be as new as the app; an older one can't review, so you are asked.

**These ask under every preset**, `free` as well, except that under `auto` some are reviewed first:

- files outside the project, files that may hold credentials (`.env`, keys), git's own files, and
  changes to the settings themselves
- commands that delete or throw away work, publish, push or reach another computer, or use `sudo`
- commands too involved to read for certain, such as ones with variables, `$(…)` or `sh -c`

**Always allow** is offered for commands on this list too, and the card says what it
would cover. It writes one of two rules, which you can also write yourself:

| Rule | Allows |
|---|---|
| `exact:rm -rf dist` | that command line, character for character, and nothing else |
| `always:git push *` | commands that begin with those words, unless they name a file that asks |

Think before you allow something like `always:node -e *`: it lets the agent run any code that way. An
ordinary rule such as `shell:git *` never covers what is on the list above, and your `deny` and `ask` rules
go before all of these. Where one of your `ask` rules covers the command, Always allow isn't offered.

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
`.agents/skills/` and `.claude/skills/` can be started with `/` in the message box, as can the built-in
`/specify`, `/clarify`, `/plan`, `/tasks`,
`/implement` and `/verify`.

Type `@` to point at a file, a folder or something the terminal ran. Mark lines in a file, or words on a
page in the Browser tab, and press **Quote** to talk about them.

## Browser

The Browser tab is a browser of your own inside the project. Type an address such as `localhost:3000`, open
up to eight tabs, and use the page straight away. The agent uses the same browser: a pointer marks the tab it
is in, and while it works there a line over the page says what it does. **Stop**, or a click on the page, gives
that tab back to you; the others stay yours meanwhile. When you send a message, the agent goes on from the page
you are looking at.

## Specs

For a large change you can agree on what must be true first. A spec is written for people: no commands, no
file names. Its folder in `specs/` holds everything about it, and is numbered in the order specs are made:
`specs/002-survive-dropped-clients/`.

| Command | What it does |
|---|---|
| `/specify` | Writes `spec.md` with you, and a mockup for each story that changes what people see |
| `/clarify` | Asks up to five questions about what the spec leaves open |
| `/plan` | Works out the design and its key decisions in `plan.md`, with `research.md` and `contracts/` where they are needed |
| `/tasks` | Writes `tasks.md`, by story, once you approved the key decisions |
| `/implement` | Builds it, task by task, and attaches the checks that pass. Name a story to build only that: `/implement US1` |
| `/verify` | Compares what was built with the spec, and adds tasks for what is missing |

```markdown
# Dark mode

Status: Draft

## US1 - Keep my theme (P1)

Mockup: [Theme picker](mockups/us1-theme-picker.html)

- **FR-001**: The app MUST open in the theme the person last chose.
  1. GIVEN a person chose dark, WHEN they open the app again, THEN it opens dark
```

The **Project** tab shows what is allowed here and the files that instruct the agent, and under them the three steps, Spec, Plan and Tasks, with the other documents folded inside them. Press a name to open one, or a line to go to that place. With more than one spec, press the name at the top to find another by its number or its words.

**Agreeing.** Before you can agree, the spec shows what is left to settle: open questions, requirements
without a scenario, and mockups you have not approved. **Look** takes you to each one. Then press **Agree to this spec**.

**Mockups.** Approve one, or say what to change. If its file changes later, your approval is taken back. A
mockup can also be a link to a design elsewhere; Vizier can't notice when that one changes.

**Key decisions.** The plan names the few decisions the spec rests on, or that are hard to change later. Each
shows the other options, what it costs, and what would show that it's wrong. Approve it, choose another
option, or ask for a change: the agent then rewrites the plan and asks you again. No tasks are written until
you approved them all. If a decision's check fails later, the plan says so at the top. A small change has no
key decisions, and nothing waits for you.

**Proof.** The plan says how each scenario is checked:

```markdown
## Checks

| Proves | Check |
|---|---|
| FR-001.1 | `npm test -- theme-persist` |
| FR-002.1 | Person: read a page in both themes |
| AD1 | `npm run bench -- theme` |
```

A scenario shows as **proven** only after its own check ran and passed, and stops being so when the files
the plan names for it change. The agent can't mark one by itself. A check that is not a command is yours to
confirm. A requirement holds once all of its scenarios do.

Files made with [Spec Kit](https://github.com/github/spec-kit), and specs that write a `Check:` under each
requirement, are read too.

## Reading files

Markdown and HTML files open **rendered**, with their source and their diff beside it. A page is shown apart
from everything else: it can load styles, scripts and pictures from the project, but reaches no network, no
credentials and nothing of Vizier.

Right-click a file or folder in **Files** to open it, see what changed, copy its path or show it in your file
manager. An HTML file can also be opened in the Browser tab or in your own browser.

Press the globe beside the view, or beside a mockup, to **open the page in the Browser tab** instead. There it
runs like any web page: it keeps what it stores, can use the network, and the agent can look at it with you.
A page that needs a build or its own server still has to be started first.
