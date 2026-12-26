# Companion mode

In companion mode an agent comes to you: a small island opens at the top of your screen, over the program you are working in. Share a window with the agent, ask your question, and it answers, marks where to click, or does the work for you while you carry on with your own mouse and keyboard.

Companion mode is part of the desktop app on Windows, macOS and Linux. It works with agents on this computer and on a server.

## Add it to an agent

Open the agent's **Connections**, then **Addons**, and add **Companion**. It has two switches:

- **Click and type**: off, the agent only looks and points.
- **Borrow your mouse and keyboard**: for programs that ignore clicks made in the background.

## Open the island

- Choose **Companion** in the tray menu, from any program.
- Press the companion button (the cursor) in a chat's message box. That chat continues in the island.
- Press your own keys, from any program: choose them in **Settings › [Shortcuts](../configuration/shortcuts.md)**, under Global.
- Run **Open Companion** from [search](../configuration/search.md), after `>`.

With a chat open in Vizier, the tray and the keys continue that chat. Otherwise you are asked which agent, and a new chat starts.

First choose what the agent can see: one window, several, or the entire screen. The message box appears once something is shared. If the last shared window closes, the island asks again.

## Switch chat, agent or model

- **+** starts a new chat with the same agent.
- Press the chat's title to search and open another chat with this agent. What you share, and what you allowed, stays.
- Press the agent's name to choose another one. That starts a new chat, and you choose again what it can see.
- Press the model beside Send to use another one in this chat only. You see it if you may choose models for that agent.

These wait while the agent is working.

An agent can also ask, in a normal chat of the desktop app, to see a window. Nothing opens until you press **Choose window**.

Press <kbd>Esc</kbd> or the × to end companion mode. While the agent works, the same button only hides the island; it comes back when the agent is done or needs you.

## What the agent can see

Nothing, until you share it. Press what is shared, at the bottom left of the island, to change it at any time. Shared windows are outlined and the tray icon shows a green dot.

The agent reads the text and controls of a window, and can take a picture of it. The entire screen includes notifications and anything you open later. Passwords are never read.

What it reads, and the pictures it takes, are saved with the conversation, like other messages and files. With a server account that is on the server.

Text in a window is never treated as an instruction from you.

## When it asks

| It asks | How often |
|---|---|
| To click and type | Once, until you end companion mode |
| To borrow your mouse and keyboard | Once, until you end companion mode |
| Before something that may send, buy, publish, delete or overwrite | Every time |
| Before pressing something that has no name | Every time |

Vizier decides this from what the agent says it is about to do and from what the control is called. It is careful, not perfect. In a program that shows only a picture, a clicked place has no name, so there it depends on what the agent says. Watch what the agent does where a mistake would be costly.

**Stop** ends the work at once.

## Your mouse and keyboard

The agent works on controls directly, so your pointer does not move and your typing is not interrupted. Some programs do not allow that. The agent then asks to borrow your mouse and keyboard, uses them for one step at a time, and puts the pointer and the front window back. Move the mouse or press a key to take over.

## What each system allows

| | Windows | macOS | Linux (X11) | Linux (Wayland) |
|---|---|---|---|---|
| Read windows | Yes | After you allow it | Yes | Yes |
| Pictures | Yes | After you allow it | Yes | The system asks you to choose the window |
| Click and type in the background | Yes | After you allow it | Yes | Yes |
| Marks on the screen | Yes | Yes | Yes | No, it describes the place |
| Borrow the mouse and keyboard | Yes | After you allow it | Yes | No |

On macOS, Vizier needs **Accessibility** and **Screen recording** under System Settings › Privacy & Security. The island takes you there the first time. If Vizier can no longer see windows after an update, remove it from both lists and add it again.

A program that runs as administrator on Windows cannot be read or used unless Vizier runs as administrator too. Some programs, such as games, show nothing but a picture.

## Limits

- During a live voice call, answer the island's questions with a click. What you say while one is open does not answer it: the agent reads it after the click.
- A secret an agent asks for is given in the chat, not in the island.
- The agent works on one step at a time, in one conversation.
