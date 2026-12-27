# Integrations for Everyone

**Settings → Integrations** decides what every agent of this install may use: which chat apps, which addons, and which MCP servers. It has three pages, **Channels**, **Addons** and **MCP servers**.

## Who sees it

People whose role has **Set up what every agent may use** (`settings:integrations`). Give it only to someone you would let run commands on the machine running Vizier: a global MCP server can be a local command. It also shows them the names of all agents that use something, including agents they cannot open.

Someone who only manages their own agents does not need it. They keep adding channels, addons and MCP servers on those agents, from what is on here.

An agent cannot change anything on these pages, not even one that acts for a person with the permission.

## Turning something off

Everything is on until you turn it off. Beside each switch is how many agents have it and have it on; select the number to see them.

Turning something off:

- stops it for every agent from its next turn. A turn that is already running finishes with what it started with. Bots on a chat app disconnect within a few seconds;
- also stops what runs without a person: scheduled tasks, dreams and triggers do not get it either;
- **keeps every agent's setup**. Turn it on again and each agent has what it had. An agent that had it switched off itself stays off;
- means nobody can add it to an agent, or change it there. It can still be switched off or removed on the agent, where it shows as **Turned off by an admin**.

Nobody is notified. The agents' owners see it on their agents' pages.

> [!NOTE]
> On a [cluster](../fleet/guide.md), upgrade every node before you turn anything off. A node that still runs an older version does not know about these switches and keeps everything on.

## Giving something to agents

Besides off and available, an addon or a global server can be **On by default** or **Required**, for all agents or chosen ones, with its settings filled in for them. See [Give Agents a Connection](./policy.md).

## Global MCP servers

A global server is set up once and then connected to as many agents as you like. Add it on **Settings → Integrations → MCP servers** with a name, a description and the same settings as [any MCP server](./mcp.md). Nothing happens until it is connected: whoever manages an agent does that on the agent's **MCP servers** page, with a switch, or you [give it to agents](./policy.md) yourself.

- **All agents connected to it use the same account.** If the server signs in with your GitHub token, every connected agent acts as you there.
- A local server runs once for each agent connected to it, each its own process.
- A header or variable can name a [global secret](./secrets.md#global-secrets) as `${global:secret:NAME}`, so the credential is kept in one place and replaced there. That also takes the **Manage global secrets** permission (`settings:secrets`).
- Only people with the permission see its URL, headers, command, arguments and variables, and even they see header and variable values masked. Everyone else sees its name, description and state. When it is down, they see one of a few fixed reasons, such as "it cannot be reached", and not the server's own message.
- Its name becomes part of its tools' names, so an agent cannot be connected to a global server that has the name of a server of its own. Renaming a global server renames its tools for every agent connected to it, and saved functions that call them stop working.
- Deleting one disconnects every agent from it and cannot be undone.

> [!WARNING]
> An agent with a shell on the same machine may be able to see a local server's command, arguments and variables in the list of running programs. Vizier cannot hide those. Use a remote server, or a [Docker shell](./storage-shell.md), for a secret such an agent must not have.

If you set `RUST_LOG` to show messages from libraries, those messages may contain a server's URL. What Vizier logs by default does not.

## Only global servers

**Agents can have their own servers** is on at first. Turn it off and agents can use only the global servers: their own servers stop, with their setup kept, and nobody can add one. This is how to make sure no agent runs a local command you did not set up.

## What changed and who did it

Every switch and every change to a global server is recorded with who made it and which settings changed, never their values. Read it with `GET /install-integrations/events`; see the [REST API](../api-integration/rest-api.md#integrations-for-everyone).
