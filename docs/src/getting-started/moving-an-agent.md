# Moving an Agent

An agent can be saved to a file and brought into another Vizier install, or into the same one under a new name. The file carries the agent's settings, and if you choose, what it has built up: memories, its learning journal, artifacts and conversations.

## Two kinds of file

You choose what goes in, and the kind of file follows:

- A **`.vz`** file is an archive. You get one when it holds memories, journal, artifacts or chat history, or the settings of a connection. Use it to move an agent with everything it knows.
- A **Vizierfile** is a short text file: name, model, prompt, skills, functions, the schedules and triggers you picked, and what the agent *needs*. It names each connection and says what kind it is, but nothing about how it is set up. It is easy to read, keep in git and share.

Both hold the agent's own picture, unless it is over 8 MB. Neither ever holds a key or a secret value. Whoever imports the agent is asked for their own. A connection that [names a secret](../configuration/secrets.md#using-a-secret-in-a-connection) keeps the name, so the importer gives that secret's value once; someone who may not manage secrets is asked for the connection's key instead.

> Vizier can only leave out what it knows to be a key. A key typed into an ordinary setting, such as an MCP server's arguments or address, goes into a `.vz` with the other settings. Put keys in the environment variables or headers, or export without settings.

## Exporting

Open the menu on the agent's card and choose **Export**, just above Config. Only someone who may change the agent's settings sees it. The page has four steps:

1. **Memory and files**: memories, journal, artifacts and chat history. Chat history is off by default, and takes the files in those chats with it: what people sent, what the agent sent, and what it saved while it worked. Tool calls and thinking stay behind. If other people wrote to the agent, the page says so: anyone with the file can read what they wrote. Your role may not allow sharing it.
2. **Connections**: which channels, addons and MCP servers go along, and whether they take their settings with them.
3. **Automation**: which schedules and triggers go along. Each keeps its on or off.
4. **Review**: the file's name and roughly how big it is, with a way back to each step.

A long list is shown as one row; open it to search and pick.

If something you picked has been deleted in the meantime, nothing is saved, and the page says what is gone.

## Importing

Choose **+** on the rail, then **Import agent**, and pick a `.vz` or Vizierfile. You can also drop the file on the rail or on any page. To send an agent's file in a message instead, attach it with the **+** in the message box. In the desktop app you can also open the file directly. The page shows how much has been sent, and you can cancel. (The desktop app shows the file's size, but no percentage.) Then:

1. **Choose** what to bring in. Everything starts on.
2. **Set up** what is missing here: another model if the file's provider isn't connected, the keys and settings of each connection, and the secrets. If nothing is missing, this step is skipped.
3. **Review** the agent as it will be created. If the ID is taken, a free one is suggested.

If your role can't give an agent something (shell access, functions, secrets, connections or public webhooks), it is left out, and the page says so.

Nothing is created until you choose **Create agent**, and an import that fails leaves nothing behind. The agent appears on the rail only once it is ready. Imported conversations are yours: they show in the agent's chat list with their original titles, times and files.

Files made by older versions still import. A Vizierfile made before connections lost their settings fills them in as it did.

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

The command line takes every connection, and all or none of the schedules and triggers; picking them one by one is done on the page. `--no-parts` saves a Vizierfile, which has no connection settings, so an import gives them:

```sh
vizier agent import Pele.Vizierfile \
    --integration github.command=npx \
    --integration 'github.args=["-y","@modelcontextprotocol/server-github"]' \
    --integration github.env.GITHUB_TOKEN=env:GH_TOKEN
```

`--integration NAME.PATH=VALUE` sets any setting of a connection. A list is written as JSON, and a switch as `true` or `false`.

`--dry-run` prints what would be imported and what is still missing, and exits with 1 if anything is. A value given as `env:VAR` or `file:PATH` is read by the command, never printed. `--drop NAME` leaves a connection or secret out, `--skip-part` leaves a part out, and `--as USER` imports as that person instead of the administrator. See `vizier agent import --help` for the rest.

## With the desktop app

The app needs a server whose API is at least as new as its own. This version adds to the API, so once you update the app, a server it signs in to has to be updated too. Until then the app says so and doesn't connect.

## Collections travel with the agent

An exported agent file carries each collection its choices use under a file-local reference (`collection.1`, `m-1`) and lists the whole collection in `requires.collections`. On import, a collection of the same name with the needed models is reused unchanged; otherwise one is made when the importer may. Missing models, missing permissions or a role limit leave the collection out with a reason.