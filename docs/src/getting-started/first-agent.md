# Your First Agent

This guide is the same in both editions once Vizier is running: connect a model provider, create an agent, talk to it, then give it tools and a channel. Screenshots are from the WebUI in its dark theme.

If Vizier is not running yet, start with the [server quick start](../server/quick-start.md) or the [desktop app quick start](../app/quick-start.md).

With no agent yet, Home walks you through the first one in two steps, without leaving the page.

## 1. Connect a provider

An agent needs a model, and a model needs a provider. On Home, step 1 lists the common providers: pick one and paste its API key. The key is checked before it is saved, so a key that doesn't work is never kept. Ollama and llama.cpp on their default local addresses need no key at all. **All providers** opens the full catalogue (OpenAI, Anthropic, Google, OpenRouter and many more) in **Settings → Providers**, where providers are managed later.

![Settings → Providers](../images/providers.png)

A key can also come from the provider's usual environment variable (for example `ANTHROPIC_API_KEY`), which is handy on a server. See [Providers](../configuration/providers.md) for the full list, custom providers and the setup notes for each.

If you can create agents but your role can't connect providers, Home says to ask an admin instead.

## 2. Create the agent

Step 2 asks how you want to set it up. Later agents start the same way, from **New agent** on the rail.

- **Guided** is three short pages: **Who is it?** (a name, its face, and what it should help you with, which becomes its prompt; the examples fill it in), **Which model?**, and **What can it do?** (read the web, work with documents, listen and speak, draw pictures, learn from the day's conversations, change its own connections). Only what your role allows is offered.
- **Custom** is every setting on one page, the same page as the agent's **Config**. Only a name and a model are required. **Switch to Custom** from Guided keeps everything you have answered.

Nothing is saved until you choose **Create agent**. Its chat opens as soon as it is ready.

The agent starts immediately. Its page has the pages you will use most: **Memory**, **Artifacts**, **Schedule**, **Skills**, **Functions** and **Learning**, and a list of its conversations.

## 3. Talk to it

Type on Home and the message starts a new conversation with the agent named under the box; pick another from there. Afterwards Home lists what is waiting for you (questions an agent asked, secrets it needs, agents that stopped) and your recent conversations with any agent. In an agent's column, **New** starts a conversation too. Type `/` to run a skill, attach files with the paperclip, and use the strip above the composer for what the agent is doing right now (background work, subagents, files).

![A new conversation](../images/chat.png)

## 4. Shape the agent

The agent's **Config** is one page: who it is (name, face, prompt), its models, what it can do (including whether it may change its own connections), who can use it, a folded **Advanced** section (timeouts, when it checkpoints a long conversation, how often it joins group chats unprompted) and **Delete**. A bar appears when something has changed and says whether saving restarts the agent: changing only its face or its self-management doesn't.

![Agent Config](../images/agent-config.png)

Behind the scenes every agent has:

- **Core**, its identity document, kept as a memory at `core/soul` and read on every turn.
- **Memory**, a graph of markdown documents it reads and writes, which you can browse and edit. See [Memory](../configuration/memory.md).
- **Skills** and **Functions**, reusable instructions and saved scripts. See [Skills](../configuration/skills.md) and [Custom Tools](../configuration/custom-tools.md).
- **Learning**, what it saved from each chat, and **dreams**, an optional nightly tidy-up of it.

## 5. Give it tools

Open the agent card's menu at the top of its column: **Connections** holds **Addons**, **Channels** and **MCP**, and **Running it** holds **Usage**, **Secrets** and **Config**. Start with **Addons**. Addons are tools that belong to one agent, installed like small apps: **Shell** (run commands on the host), **HTTP** (fetch pages and call APIs), **Brave Search**, **SearXNG** (search through your own instance), **Office** (Word, Excel, PDF). The page also has the **self-management** switches that let the agent add its own MCP servers, addons or channels.

![Addons](../images/addons.png)

For tools from other software, add an [MCP server](../configuration/mcp.md).

![MCP servers](../images/mcp.png)

## 6. Put it on Discord or Telegram

Open **Channels** (agent menu → Connections) and choose **Add connection**. Each agent owns its bot token (one connection per platform), so every agent appears as its own bot. Setup steps for each platform are in [Channels](../configuration/channels.md).

![Channels](../images/channels.png)

> [!NOTE]
> In the desktop app, Discord and Telegram bots only run while the app is running.

## 7. Share it

Create more users and decide what they may do under **Settings → Users** and **Roles**; people reach an agent by owning it or by having it shared with them from its **Config** (Who can use it). Roles and API keys are described in [Agents](../configuration/agents.md#ownership-and-sharing).

> The desktop app has a single local owner, so Users and Roles matter there only if you turn on [web access](../app/web-access.md).

![Settings → Users](../images/users.png)

## Next steps

- [Agents](../configuration/agents.md): every field, learning and dreams, checkpoints, tasks
- [Memory](../configuration/memory.md), [Skills](../configuration/skills.md), [Tools & Embedding](../configuration/tools-embedding.md)
- [Color Themes](../configuration/themes.md) and the rest of **Settings**
- [REST API](../api-integration/rest-api.md) to drive Vizier from your own code
