# Arranging the Rail

The rail is the narrow strip at the left: your agents in one section and, in the desktop app, your [apps](./apps.md) in another. You choose the order, and you can put tiles of the same kind together in a folder. Your agents' order and folders are saved to your account, so they are the same on every device and browser you sign in from; your apps' are saved on the computer that holds the apps.

## Make or import

At the end of the tiles are two dashed ones. **+** makes something new: an agent, in the desktop app also an app or a project. **Import** takes a file exported from Vizier (`.vz`) or a Vizierfile, and in the desktop app also an app's file. What is in the file decides what it becomes, not its name. You can also drop the file on the rail, or on a page that has no message box.

## Put things in order

Drag a tile up or down and let go between two others. A line shows where it will land. With the keyboard, focus a tile and press **Alt+↑** or **Alt+↓**. Agents and apps keep to their own sections: an agent never lands among the apps.

A new agent or app comes last. Until you move something, agents are in name order.

## Make a folder

Drag a tile onto the **middle** of another tile of the same kind. A ring and a **+** show it will group; let go and the two become a folder in the place of the tile you dropped on. A folder has no name: its tile shows the first four things inside it, and a count when there are more. Hover it to see how many it holds, such as "3 agents".

- A folder holds **agents or apps, never both**. Dropping an agent on an app does nothing.
- A folder cannot hold another folder.
- A folder with a single tile is fine. A folder emptied of its last tile disappears.
- Unread replies from anything inside show on the folder.

## Use a folder

Click a folder to open it: its tiles show in a container under an open-folder icon, and everything on them works as before, including the right-click menu and the unread badge. Click that icon to close it. Folders start closed each time you open Vizier.

To add a tile to a folder, drop it on the folder, or on the lower half of an open folder's icon. To take one out, drag it out of the container, or right-click it and choose **Move out of folder**. Right-click a folder and choose **Ungroup** to put everything back on the rail.

If an agent is deleted or no longer shared with you, it simply drops out of its folder.

## On a phone

There is no rail on a phone. The agent switcher shows the same order, and a folder is a row that opens to show what is in it. You rearrange on a computer. Home instead shows a few agents as faces, the ones you talked to last first, with the rest behind **All**.

## Over the API

`GET /api/v1/auth/users/me/rail` answers `{"arrangement": null}` until you have saved one. `PUT` of the same path replaces the sections you name and keeps the others:

```json
{
  "agents": [
    { "type": "tile", "id": "scout" },
    { "type": "folder", "id": "f_1", "tiles": ["quill", "ledger"] }
  ]
}
```

A tile id is 1 to 128 characters; a folder id is 1 to 64 letters, digits, `_` or `-`. A tile appears once per section, a folder has at least one tile, and a section has at most 1000 entries. A body naming neither section is `422 rail_empty_update`; anything else wrong is `422 rail_invalid`. It always acts on the signed-in person.
