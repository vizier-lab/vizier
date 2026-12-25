# The agent's browser

In the desktop app, an agent can open web pages in a browser of its own: read them, click, type, take pictures and download files. You watch in the conversation and step in when it needs you.

The browser is part of the desktop app only. A server installation, Discord, Telegram and scheduled tasks do not have it. Your other devices can use it in a chat with [remote mode](./remote-mode.md) on.

## Add it to an agent

Open the agent's **Addons**, and add **Web browser**. Each agent has it or not, separately. Switch it off there to take the browser away for a while.

## Watching

While the agent browses, a card under its activity line shows the page as it changes, where it clicked or typed, and what it is doing. You can take over by clicking the picture, or close the browser. The browser is silent while the agent uses it; the speaker button on the card turns the sound on. When you take over, you hear it. When the browser closes, the card becomes a list of the pages it visited, with a picture of each.

Pictures and downloads are ordinary conversation files. They stay until you clear the conversation's files or delete the conversation.

## Taking over

The agent never types passwords and does not solve "prove you are human" checks. When it meets one, the card says what it needs.

- **Take over** opens the real browser window. Sign in or do what is needed there.
- **Hand back** returns the browser to the agent, which carries on. Sending a message, or closing the window, does the same.
- **Skip this** tells the agent to do without.

You can also take over while the agent is working; that stops its turn.

## Sign-ins

A site you sign in to stays signed in for that agent, in all its conversations and after a restart. Agents never share sign-ins. **Forget sign-ins**, under the addon's **Manage**, signs the agent out of every site. Removing the addon does the same.

Any conversation with that agent in the desktop app can use the sites it is signed in to, so sign in only where you are happy for the agent to act.

## Limits

- At most 4 browsers are open at once, each with up to 8 tabs.
- A browser unused for 10 minutes closes. Sign-ins remain.
- Some sites ignore clicks that do not come from a person, and some embedded frames (payment forms, sign-in widgets) cannot be read. The agent asks you to take over.
- Text on a web page is never treated as an instruction from you.
