# Install the Desktop App

> **Desktop app edition.** Using the server instead? See [Install the Server](../server/installation.md).

Vizier also ships as a desktop app. It runs the same engine as the server inside the app, shows the same WebUI in a window, and opens **no network port** unless you turn on [web access](./web-access.md).

## Download

Every [GitHub release](https://github.com/vizier-lab/vizier/releases/latest) carries:

| Platform | File |
|---|---|
| macOS 12+ Apple silicon | `Vizier_<version>_aarch64.dmg` |
| Linux x86_64 | `Vizier_<version>_amd64.AppImage` |
| Linux arm64 | `Vizier_<version>_aarch64.AppImage` |
| Windows 10/11 x64 | `Vizier_<version>_x64-setup.exe` |

The macOS file is built separately and can appear some time after the others.

**Windows.** Run the installer. It installs for your user without asking for administrator rights, and adds a Start menu entry. The app brings its own browser engine (Chromium), so nothing else is installed. The installer is not code-signed yet, so SmartScreen may warn: choose **More info**, then **Run anyway**. Windows on ARM runs the x64 build under emulation. Uninstalling removes the app but keeps your workspace. To build it yourself, see [Building from Source](../getting-started/contributing.md#developing-the-desktop-app-on-windows).

**macOS.** The app runs on Apple silicon only; on an Intel Mac, run [the server](../server/installation.md) instead. The build is not signed or notarized yet. Open the `.dmg`, drag Vizier to Applications and open it once. macOS will refuse; open **System Settings → Privacy & Security** and choose **Open Anyway** next to the Vizier message. This is only needed the first time.

**Linux.** Make the file executable and run it:

```sh
chmod +x Vizier_<version>_amd64.AppImage
./Vizier_<version>_amd64.AppImage
```

The AppImage needs glibc 2.39 and GTK 4.14 or newer (Ubuntu 24.04, Debian 13, Fedora 40 and later).

## First run

The first time you open the app it asks for a name and a password for the local owner (at least 8 characters). There is no login screen in the app afterwards: opening it is signing in as that owner. The password is for opening Vizier from a browser, if you turn web access on. If you forget it, change it in **Settings → Profile** inside the app: the window is the owner of the workspace, so it does not ask for the old one. (A browser signed in over web access does.) The owner has the built-in system role, so everything the server's first user can do, you can do.

## Where your data lives

Your workspace is a folder, by default inside the app's data directory (`~/Library/Application Support/rs.vizier.app/workspace` on macOS, `~/.local/share/rs.vizier.app/workspace` on Linux, `%APPDATA%\rs.vizier.app\workspace` on Windows). It has the same layout as a server workspace. **Settings → Desktop** shows the current folder and lets you open another one.

## Opening an existing workspace

Choose **Open another** in **Settings → Desktop** and pick a folder created by the server or by another copy of the app. If it has exactly one system user, the app signs in as that user; if several, it asks which one you are.

A workspace can be open in only one place at a time. If a server or another app already has it open, the app tells you so, names what holds it, and offers to open a different workspace. Stop the other one first to use this folder.

## Close to tray

Closing the window hides it and keeps your agents running; a tray icon brings it back (**Open Vizier**) or quits (**Quit**). Turn this off in **Settings → Desktop** to make closing the window quit the app. Scheduled tasks and channel bots (Discord, Telegram) only run while the app is running.

## Notifications and links

You are notified of replies in your own chats and of anything that fails, such as a task run or an agent that can't start. Notifications and setup progress arrive live over one in-process stream: nothing is polled, and no port is opened.

When the window is hidden or unfocused, notifications arrive as operating system notifications; selecting one opens the related screen. `vizier://` links open the app at that screen. Links to other websites open in your browser.

## Updates

The app checks for a new release when it starts (switch this off in **Settings → Desktop**, or use **Check for updates** at any time). When one is available, choose **Install and restart**. Only stable releases are offered.

### Updating to the Chromium engine

From this release on, the app brings its own browser engine, Chromium, on every platform, instead of the one the system provides. Updating keeps your workspace, agents, conversations and files. A few things change once:

- **The download is larger**, because the engine comes with the app.
- **Linux needs Ubuntu 24.04, Debian 13, Fedora 40 or later**: the engine needs GTK 4.14.
- **macOS has two downloads**, one for Apple silicon and one for Intel, and needs macOS 12 or later. The updater picks the right one.
- **Agents sign in to sites again.** Sign-ins kept by the old engine are removed when the app first starts; an agent asks you when a site needs one.
- **On Windows the agent's browser runs without Chromium's sandbox**, and on Linux it does when the system does not allow it (Ubuntu 23.10 and later restrict it unless an AppArmor profile allows the app).
