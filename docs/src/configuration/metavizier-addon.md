# Metavizier addon

The **Metavizier** addon lets an agent create and manage other agents for the person talking to it. Ask it in a chat: "make an agent called Research on Claude Haiku", "give Research web search", "delete the two test agents".

The agent has no rights of its own. Everything it does, it does as the person asking: it sees the agents that person can see, changes the ones they may change, and is refused where they would be.

## Turning it on

1. **Give people the permission.** Under **Settings → Roles**, switch on *Metavizier* (`metavizier`) for a role. No role has it until you do, except the built-in administrator.
2. **Add the addon.** On the agent's **Addons** page (agent menu → Connections), add Metavizier and read what it allows. Only someone whose role has the permission, and who may manage that agent's integrations, can add it. It is not offered to anyone else.

Both matter: anyone may talk to the agent, but it manages agents only for people whose own role has the permission. Someone without it can still turn the addon off or remove it from an agent they manage.

> **Administrators:** for someone who manages every agent (`agents:manage_all`), this means every agent on the server. Think about who else can write in the conversations where you use it.

## What it can do

| | Needs, from the person asking |
|---|---|
| List the agents they can see, and read an agent's settings | to see the agent, and to view its settings |
| Create an agent, owned by the person asking | `agents:create` |
| Change the name, description, instructions, model, dreams and built-in tools | to edit the agent |
| Add, change, turn off and remove channels, addons and MCP servers, and connect an agent to [global servers](./install-integrations.md) | `agents:integrations`, and `agents:shell` for the Shell addon |
| Delete up to ten agents at a time | to be their owner or manage every agent |

Changing an agent's settings restarts it. Work it had in progress continues after the restart.

It cannot:

- **manage itself.** Use its own pages for that;
- **give Metavizier to any agent**, or change it on one. Only a person can, on the Addons page. An agent may still turn off or remove its own;
- share agents, hand them to someone else, or touch their memory, tasks, files or secrets;
- turn anything on or off for the whole install, or set up a global MCP server, whoever asks;
- show a stored token or key. Integration settings come back masked.

## Deleting always asks first

When you ask it to delete agents, Vizier shows a card with their names and what goes with them: conversations, memory, tasks and files. Nothing is deleted until **you** press **Delete**. Someone else's answer does not count, and the card works once. On Discord and Telegram it is the same question with buttons.

## Who counts as asking

The agent acts only when it knows which Vizier user is asking:

- In the WebUI, the desktop app and the API, that is whoever is signed in.
- On Discord and Telegram, link your account first with `/connect`. See [Connected Accounts](./channel-identities.md).
- In a scheduled task, a dream, a trigger or a background script nobody is asking, so it refuses.
- An API key made for one purpose only, such as live voice, cannot be used for it.
- If a second person writes while the agent is still working on your request, it stops making changes. Ask again.

## What was changed

**Settings → Agent changes** lists everything agents changed for you, or on your agents, newest first: what changed, through which agent, and who asked. Someone who manages every agent sees all of it. Entries stay after an agent is deleted. Setting names are recorded, never their values.

When someone else has an agent of yours changed this way, a notification that opens the list is also kept for you. The WebUI and the app show only chat replies and failures as notifications, so look at the list there; the [API](../api-integration/rest-api.md#notifications) serves the notification.

The same list is served by [`GET /agent-changes`](../api-integration/rest-api.md#agent-changes).

## Builds without it

The addon is behind the `addon-metavizier` flag of `vizier-core`, on in every release build. See [Build Flavours](./build-flavours.md).
