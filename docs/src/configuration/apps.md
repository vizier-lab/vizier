# Apps

An **app** is something your agent builds for you and that you then use on its own: a page, its own
database and a chat beside it. A habit tracker, a pull request board or a receipts list can each be an
app. It sits on the rail below your agents, in its own section.

Apps are part of the **desktop app**, including when its [web access](../app/web-access.md) is on.
The server edition has no apps: no routes, no agent tools and nothing in the WebUI.

## Make an app

There are two ways, and both are your action. An agent cannot put an app on your rail by itself.

- Press **+** on the rail and choose **New app**. The **+** opens a small dialog with **New agent**
  and **New app** in it. Give the app a name and an icon. It opens as a draft with
  the agent you used last as its **driver**. Tell it what to build.
- On a page an agent drew in a conversation, press **Add to rail** and name it. The page becomes the
  app's first version, and that agent becomes its driver.

A draft becomes an app when its driver saves the first version. You can rename it from the app's menu.
Vizier never removes a draft by itself: if you change your mind, remove it from its menu.

Every app belongs to one person. Nobody else can see, open or change it.

## Use it

The app fills the main panel and its chat sits in a panel on the right. Drag the gap between them to
resize the chat; double-click it to go back to the default width. On a narrow screen the app takes the
whole screen and the chat opens as a sheet over it.

Using the page does not call a model. Reading and saving data costs nothing in
[usage](./usage.md).

An app can have several conversations, all working on the same data. The button at the top of the chat
switches between them or starts a new one.

## What an app is made of

An app can be a single page or a small web project of many files: scripts, stylesheets, images,
fonts, 3D models, sounds or video. It can use any library or style, so a React app or a three.js game
works. The driver writes text files itself, and can turn a file from the conversation into a file of the
app: a library it downloaded, the output of a build it ran with its shell, an image it generated or a
file you uploaded. Vizier does not download or build anything for it.

The files belong to a version, so running an earlier version also brings back its files.

## Versions and locking

The driver gathers a change step by step and then saves it, so several files and the page change
together. Each save is a **version** and is checked in your open app. The history
button in the header lists the versions, and you can run an earlier one. Running an earlier version
never changes your data: an old page that no longer fits the tables shows its errors, and you can ask
the driver to fix them.

**Lock** the app from its header when you want it to stay as it is. While it is locked, no agent can
change its page, functions, schedules, tools, tables, name or icon. The driver can still read the app,
work with its data and run its functions. Your own actions, such as running an earlier version or
renaming, still work.

## Drivers

The driver is the agent that builds the app and answers its chat. The name at the top of the chat opens
the **driver picker**, which lists every agent you can chat with and whether it is ready for this app.

An app can need tool categories, addons, connected servers, secrets (by name) or a model that reads
images. An agent that lacks some of them can still drive the app: only the functions that need the
missing items are turned off, each with a reason and a link to where you can fix it.

Choosing another driver opens a new conversation with it. The app keeps its page, data, files and
versions. Conversations held with the previous driver stay under that agent.

If the driver is deleted, or you may no longer chat with it, the app keeps working as a page with its
data. Its chat and background work pause until you choose a driver, and you get one notification.
Deleting an agent never deletes an app.

## Data and files

Each app has its own SQLite database, separate from Vizier's storage and from every other app. Its
tables change only through migrations saved with a version, so a failed change saves nothing.

**Data** in the app's menu shows the tables with their row counts and downloads the whole database as a
file.

An app also keeps **files**. A file uploaded in the app's chat belongs to that conversation until the
driver or the page keeps it with the app. A kept file survives deleting the conversation and changing
the driver. The page can read the app's files and the uploads of the conversation that is open, and no
other conversation's.

The page can send a message to its own chat, with attachments, only right after you press a button or a
key. The message appears as yours, marked with the app's name.

## Functions

A **function** is a script saved with the app. It runs with the driver's tools and secrets, without a
model call, and it is how an app reaches outside: through the driver's addons, connected servers and
tools. The page itself has no network access from its scripts.

Your driver can use the app's functions in the app's chat. The **page** can call the functions the app
lists for it, up to 30 times a minute, **without asking you**. A function it calls can do anything the
driver's tools and secrets allow, so keep that in mind when you choose an app's driver.

## Schedules

An app can run on the host's clock with nothing open (see [Time](./time.md)):

- a schedule that **runs** a function, with no model call;
- a schedule that **asks** the driver to do something, in a conversation of its own named after the
  schedule.

Schedules run only while the desktop app is running. A run is skipped while the app has no driver or the
driver lacks something the work needs. When a schedule keeps failing you are told once, until it
succeeds again. A schedule or a function can put a count on the app's tile.

## Page tools

While an app is open, its page can offer tools to the driver, so you can ask for things about what is on
screen, such as "highlight the habits I missed". They are offered to messages sent in the app's chat,
whether you type them or the page sends them, and only the tools the app's current version lists.

## Arrange the rail

The rail has two sections: your agents above, your apps below. Drag a tile to move it within its own
section, or focus it and press **Alt** with the up or down arrow. The order is kept in the browser you
arranged it in.

## Remove an app

**Remove** in the app's menu deletes the app with its versions and their files, data, kept files and schedules,
after a confirmation. It cannot be undone, so download the database first if you want to keep it. The
app's conversations stay as ordinary conversations of their agents.

## Limits

| What | Limit |
|---|---|
| Name | 60 characters |
| Database | 256 MiB, one value or row up to 8 MiB |
| One file / all files of an app | 25 MiB / 256 MiB |
| Functions / schedules / page tools | 64 / 16 / 32 |
| A query from the page | 2 seconds, 5,000 rows, 4 MiB |
| Function calls from the page | 30 a minute |
| Messages sent by the page | 20 a minute, within 10 seconds of your press, up to 4,000 characters and 10 files |

The page and the files of a version have no size or count limit.

## What apps do not do yet

- Apps cannot be shared, exported or imported.
- Apps are not available in the server edition.
