# Search

One box finds anything you can open. Press **Ctrl K** (**⌘K** on a Mac), or the search button on the rail above the theme switch; on a phone it is in the top bar. The keys can be changed in [Settings › Shortcuts](./shortcuts.md).

Opened inside an agent, it searches that agent. Press **Backspace** on the empty field to search every agent you can use. From Home or Settings it already does.

## What you can find

| Kind | Matched on | Opens |
|---|---|---|
| Agents | name, id, description | your last chat with them |
| Chats and messages | the title, and what you and the agent said | the chat, at that message |
| Memory | title, content, tags | the document |
| Artifacts | the file name | its preview |
| Skills and functions | name, description | its page |
| Schedules and triggers | name, what it asks for | its page |
| Connections | name | Connections, on the right tab |
| Pages | name and words like "theme" or "password" | that page |

Every word you type has to be there, and the start of a word is enough: `invoi vat` finds "the invoices with the old VAT number".

Not searched: what tools returned, the text inside files, consultations between agents, the learning journal, and secrets.

You only ever see what you could open yourself. On a shared agent that is what your access allows, and never other people's chats with it.

## Keys

| Key | Does |
|---|---|
| ↑ ↓, Enter | choose and open |
| Tab, Shift+Tab | narrow to chats, memory, artifacts or pages |
| `>` | commands, see below |
| Backspace on an empty field | leave commands, or search every agent |
| Esc | close |

With nothing typed it lists where you have been lately, then your agents. That list is kept in your browser and cleared when you sign out.

## Commands

After `>` the list is what you can do from where you are, with its [shortcut](./shortcuts.md) where it has one:

- **This conversation**, with a chat open: stop the reply, pin, share, ask a side question, start a checkpoint, delete.
- **The open agent**: a new chat, schedule, trigger or skill, and export.
- **Vizier**: a new chat with another agent, create or import an agent, hide the sidebar, mark notifications as read, switch theme, create an API key; in the desktop app also a new app and Companion.

What your role or your access to the agent doesn't allow is left out. Deleting still asks first.

## After an upgrade

Old messages are prepared for search in the background. The server starts at once, and until it is done the box says that older messages may be missing.
