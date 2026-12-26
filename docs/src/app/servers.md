# Using the App with a Server

The desktop app can show the Vizier on this computer, a Vizier server you sign in to, or both. Each is an **account**, and you switch between them from your avatar on the rail.

## The first start

A fresh install asks **where your agents run**:

- **On this computer**: Vizier runs inside the app. You make yourself the owner, with a password that also protects [web access](./web-access.md).
- **On a server**: you sign in to a Vizier that you, your team or your household already runs. Nothing is created on this computer.

You can add the other later.

## Adding a server

1. Choose **On a server** at the first start, or **Add an account…** in the avatar menu (or **Settings → Desktop → Accounts**).
2. Type the address you open Vizier at in a browser, such as `vizier.example.com` or `home.lan:9999`. An address without `https://` uses HTTPS, except `localhost` and `127.0.0.1`.
3. Sign in with your username and password on that server. The app keeps your sign-in in the operating system's credential store (Keychain on macOS), never in the page.

The app checks the server before asking for a password:

| You see | Why |
|---|---|
| Nothing answered | The address is wrong, or this computer can't reach it. |
| It isn't Vizier | Something answered, but not a Vizier server. |
| This server can't be used with this app | Its version doesn't match the app's; the message says which side to update. |
| This server doesn't use HTTPS | Your password and chats would cross the network unencrypted. Fine at home; not on public Wi-Fi. |
| Trust this certificate? | The server has a certificate your computer doesn't trust, which is common at home or in a lab. |

### Certificates

If you trust a certificate, the app remembers its fingerprint and refuses a **different** certificate from that server later, without sending anything to it. If the server's certificate really changed (ask whoever runs it), forget the old one in **Settings → Desktop → Certificates** and sign in again.

## Switching accounts

Open the avatar menu on the rail and pick an account. The app opens it where you left it, without asking for your password. The Vizier on this computer **keeps running** while you use a server: its scheduled tasks still run, and its notifications still appear. Select the app soon after one to go back to it.

An account can show:

- **Signed out**: your session on the server ended. Pick it to sign in again with only your password.
- **Unreachable**: the server isn't answering. The app tries again by itself, and your other accounts keep working.
- **Needs update**: the server and the app no longer match.

Rename, sign out of or remove an account in **Settings → Desktop → Accounts**. Removing **This computer** keeps its workspace on disk; you can set it up again.

## What changes on a server

Your agents, memory and files live on the server, so the app shows only what the server offers. On a server account:

- There's no workspace picker, owner setup or web access: those belong to the Vizier on this computer.
- [Apps](../configuration/apps.md) work here too; they are kept on this computer, not on the server.
- **Connections** are the server's.
- **The agents' web browser and Companion** run on your computer, and are switched in **Settings › Agent access**. Sign-ins are kept apart for each server and person.
- Links you share or copy (shared conversations, webhook addresses) use the server's address.
