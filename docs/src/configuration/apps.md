# Apps

An **app** is something your agent builds for you and that you then use on its own: a page, its own
database and a chat beside it. A habit tracker, a pull request board or a receipts list can each be an
app. It sits on the rail below your agents, in its own section.

Apps are part of the **desktop app**, both on This computer and on a server account. They are not
available in a web browser, over [web access](../app/web-access.md) or in the server edition.

## Where an app lives

An app is kept **on the computer you made it on**: its page, database, files, versions and which
conversations are its own. The server you are signed in to stores none of it and knows nothing about
apps.

- You will not see the app from another computer, and each account on this computer has its own apps.
- The page and its data work while the server cannot be reached. The chat does not.
- The agent works on the app from where it runs, so **whatever it reads from the app or writes to it
  passes through the server and is saved in the conversation**, like anything else you discuss with it.
- Signing out keeps an account's apps. Removing the account deletes them, after telling you which.

## Make an app

There are two ways, and both are your action. An agent cannot put an app on your rail by itself.

- Press **+** on the rail and choose **New app**. Pick the agent that builds it, its **driver**, and
  say what the app should do. The app opens as a draft, and what you wrote is the first message of its
  chat. The driver suggests a name and icon; the pencil in the header changes them. A name or icon you
  chose is never replaced unless you ask the driver in the chat.
- On a page an agent drew in a conversation, press **Add to rail** and name it. The page becomes the
  app's first version, and that agent becomes its driver.

A draft becomes an app when its driver saves the first version. You can rename it from the app's menu.
Vizier never removes a draft by itself.

## Name and icon

**Name and icon** in the app's menu changes both. Pick one of the built-in icons (the search also
matches related words), the name's first letter, or **Upload picture** for a PNG, JPG or WebP of your
own, which you crop to a square. A picture stays with the app on this computer and goes with it when
you export it. The driver can choose built-in icons only.

## Use it

The app fills the main panel and its chat sits in a panel on the right. Drag the gap between them to
resize the chat; double-click it to go back to the default width.

Using the page does not call a model. Reading and saving data costs nothing in
[usage](./usage.md).

An app can have several conversations, all working on the same data. The button at the top of the chat
switches between them or starts a new one. They are ordinary conversations of their agent.

## An app's sidebar

An app with several places to go can have a sidebar beside its page, as an agent does. The app says
what is in it (rows, groups, a search box, a filter or two) and Vizier draws it, so it looks and
works the same in every app. Ask the driver for one if yours would be easier to get around with it.

The app's picture, name and menu sit at the top of the sidebar. Hide the sidebar with the button at
the foot of the rail or its shortcut; Vizier remembers the choice for each app, and the menu moves
back to the header. When the window is too narrow for the sidebar, the page and the chat, the sidebar
hides first. On a phone it is in the menu, above Home and Settings.

## The driver

The driver is the agent that builds the app and answers its chat. The name at the top of the chat opens
the **driver picker**, which lists every agent you can chat with. Choosing another one opens a new
conversation with it; the app keeps its page, data, files and versions.

The driver works on the app only in a message you send in the app's chat, from the computer that holds
the app. Nothing happens to an app while you are away: there are no schedules or background runs.

If the driver is deleted, or you may no longer chat with it, the app keeps working as a page with its
data. Its chat pauses until you choose a driver.

## Watch it being tested

The driver can try what it built. A **test run** shows in the app's panel, and its header says so,
with a **Stop**. It runs on a copy of your data and files, so nothing it clicks or deletes
changes the real app, sends a message or changes the rail. It can only reach the app's own page. The
pictures it takes are saved to the conversation's files. The app has to be on screen.

## Versions and locking

The driver gathers a change step by step and then saves it, so several files and the page change
together. Each save is a **version**, listed with one line on what changed. The history button in the header lists the versions, and you can
run an earlier one. Running an earlier version never changes your data: an old page that no longer fits
the tables shows its errors, and you can ask the driver to fix them.

**Lock** the app when you want it to stay as it is. While it is locked, the driver cannot change its
page, files, tools, tables, name or icon. It can still read the app and work with its data. Your own
actions, such as running an earlier version or renaming, still work.

## Data and files

Each app has its own SQLite database, separate from every other app. Its tables change only through
migrations saved with a version, so a failed change saves nothing.

**Data** in the app's menu shows the tables with their row counts and downloads the whole database as a
file.

An app also keeps **files**. A file uploaded in the app's chat belongs to that conversation until the
driver or the page keeps it with the app. A kept file survives deleting the conversation and changing
the driver.

The page has no network access from its scripts. To reach outside, ask the driver in the chat. The page
can send a message there itself, only right after you press a button or a key. The message appears as
yours, marked with the app's name.

## Page tools

While an app is open, its page can offer tools to the driver, so you can ask for things about what is on
screen, such as "highlight the habits I missed". Only the tools the app's current version lists are
offered, and only in the app's chat.

## Export and import

**Export app** in the app's menu writes the app to one `.vzapp` file: the version it is running, its
tables' design, its name, description and icon. **Data and files** is off unless you turn it on; with
it, the file also holds every row and every kept file. The file is not encrypted, so anyone who has it
can read what is in it. It never holds conversations, the driver, earlier versions or the lock, so a
locked app can be exported, and what you import is unlocked.

To import one, use **Import** on the rail or drop the file on the window, in the desktop app. You see
the app's name, the tools it offers, how much data comes with it and who will drive it before anything
of it runs. **Add app** adds it as a new app at version 1; nothing you already have is changed. An app
runs in a sandbox, but its driver reads its tool descriptions and its page can send chat messages
after you press something in it, so only import files from people you trust.

A file is refused, with nothing added, when it is damaged or changed, was made by a newer Vizier, or is
over the limits below (2 GiB unpacked).

## Duplicate

**Duplicate** in the app's menu makes a second app to try things on: you name it and choose whether
data and files go along (they do unless you switch that off). The copy has the same driver and starts
at version 1. Changing one leaves the other alone.

## Remove an app

**Remove** in the app's menu deletes the app with its versions, data and kept files, after a
confirmation. It cannot be undone, so **Export first**, in the same dialog, if you want to keep a copy. The app's
conversations stay as ordinary conversations of their agents.

## Limits

| What | Limit |
|---|---|
| Name | 60 characters |
| Page | 1 MiB |
| Database | 256 MiB, one value or row up to 8 MiB |
| One kept file / all kept files | 25 MiB / 256 MiB |
| Page tools | 32 |
| Sidebar rows / rows at its foot / filters | 200 / 4 / 2 |
| A query from the page | 2 seconds, 5,000 rows, 4 MiB |
| Messages sent by the page | 20 a minute, within 10 seconds of your press, up to 4,000 characters and 10 files |

## What apps do not do

- Apps cannot be shared from within Vizier. To move one, export it as a file.
- Apps do not run on their own: no schedules, and no scripts that use the agent's tools.
- Apps made by an earlier version of Vizier do not open. Their data is left where it was.
