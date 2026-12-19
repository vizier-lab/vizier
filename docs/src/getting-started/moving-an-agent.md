# Moving an Agent

An agent can be saved to a file and brought into another Vizier install, or into the same one under a new name. The file carries the agent's settings, and if you choose, what it has built up: memories, its learning journal, artifacts and conversations.

## Two kinds of file

- A **Vizierfile** is a short text file: name, model, prompt, skills, functions, schedules, triggers, and what the agent *needs* (its integrations and secrets). It is easy to read, keep in git and share.
- A **`.vz`** file is an archive: a Vizierfile, plus the parts you chose. Use it to move an agent with everything it knows.

Neither ever holds a key or a secret value. Integrations and secrets are written as **requirements**: the file says the agent uses, say, a GitHub MCP server that needs `GITHUB_TOKEN`, and whoever imports it is asked for their own.

## Exporting

Open the agent's **Config** page and choose **Export…**. Pick what goes with it:

- **Memories**, **Journal**, **Artifacts** and **Chat history**. Chat history is off by default. If other people wrote to the agent, the dialog says so: anyone with the file can read what they wrote. Your role may not allow sharing it.
- **Schedules** and **Triggers**, each with its on or off.

With no parts chosen you get a Vizierfile; otherwise a `.vz`. Only someone who may edit the agent can export it.

## Importing

Choose **+** on the rail, then **Import agent**, and pick a `.vz` or Vizierfile. In the desktop app you can also open the file directly. The usual agent setup page opens with everything filled in from the file:

- If the ID is taken, a free one is suggested.
- If the file's model provider isn't connected here, pick another model.
- Each integration and secret the agent needs is listed. Add the keys it asks for, or **Remove** it to import without it.
- Schedules and triggers can be switched off before the agent ever runs.
- If your role can't give an agent something (shell access, functions, secrets, integrations or public webhooks), it is left out, and the page says so.

Nothing is created until you choose **Create agent**, and an import that fails leaves nothing behind. The agent appears on the rail only once it is ready. Imported conversations are yours: they show in the agent's chat list with their original titles and times.

## From the command line

On a server, `vizier agent export` and `vizier agent import` ask the running daemon, under the same rules:

```sh
vizier agent export pele --parts memories,journal --schedules
vizier agent import pele.vz --dry-run
vizier agent import pele.vz --id pele-2 \
    --integration github.env.GITHUB_TOKEN=env:GH_TOKEN \
    --secret OPENWEATHER_KEY=file:/run/secrets/weather \
    --off weekly-digest
```

`--dry-run` prints what would be imported and what is still missing, and exits with 1 if anything is. A value given as `env:VAR` or `file:PATH` is read by the command, never printed. `--drop NAME` leaves an integration or secret out, `--skip-part` leaves a part out, and `--as USER` imports as that person instead of the administrator. See `vizier agent import --help` for the rest.
