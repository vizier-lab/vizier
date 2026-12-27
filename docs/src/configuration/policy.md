# Give Agents a Connection

An administrator can decide more than whether an addon or a [global MCP server](./install-integrations.md#global-mcp-servers) is allowed. They can give it to agents, make it one that can't be removed, and fill in its settings once for everyone. A shared API key is the usual reason; a guard that every agent must have is another.

You need a role with **Set up what every agent may use** (`settings:integrations`). To share a key you also need **Manage global secrets** (`settings:secrets`).

## Choose who has it

Open **Settings → Addons** or **Settings → MCP servers**. Each one has four choices:

| Choice | What agents get |
|---|---|
| **Off** | No agent can use it. |
| **Available** | Owners add it to their agents. This is how everything starts. |
| **On by default** | Agents have it. Owners can turn it off for an agent. |
| **Required** | Agents have it. Nobody can turn it off, remove it or replace it, and neither can the agent. |

Select the row to choose which agents it applies to: **All agents**, which includes every agent made later, or **Chosen agents**. The bar at the bottom says how many agents would get it before you save.

It applies from each agent's next turn. Scheduled tasks, dreams and triggers follow it too.

## Share a key

1. Save the key as a [global secret](./secrets.md#global-secrets), for example `BRAVE_API_KEY`.
2. Open **Settings → Addons → Brave Search**.
3. Beside **API key**, choose **Locked**, then pick the secret with the key button.
4. Choose **On by default** and save.

Every agent can now search the web, and no owner needs a key of their own. Owners see "Managed by your administrator" in place of the key. They never see its value or which secret it is, and neither do their agents.

Each setting has one of three answers:

- **Left to each agent**: the owner fills it in.
- **Default**: your value is used until the owner sets their own.
- **Locked**: your value is used, and the owner can't change it.

> [!NOTE]
> When you share a secret, the settings that decide where it is sent are locked with it, such as the server's address. Otherwise an owner could point the address at a machine of their own and receive the key.

## What happens to an owner's own setup

It is kept underneath. An agent that already had Brave Search with its own key uses the shared one while the key is locked, and its own again when you set the choice back to **Available**.

Before you can require a global server, no agent it covers may have a server of its own with the same name. The page says how many are in the way. One that is on by default gives way to the agent's own instead.

If a required server is down, agents work on without its tools.

## If the choice can't be read

An agent checks what it was given each time it starts work. If Vizier can't read that, for example because the database doesn't answer, the agent doesn't start and says to try again in a moment. It never runs without something you required.

## Moving agents

An [exported agent](./agents.md) doesn't include what an administrator gave it. When an agent is imported, a connection that is required here is left out of the import, because the agent has it already, and settings that are locked here keep your value.

## Who changed it

Every change is recorded with who made it and the names of the settings, never their values. See [What changed and who did it](./install-integrations.md#what-changed-and-who-did-it).
