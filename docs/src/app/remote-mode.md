# Remote mode

With remote mode on, a chat can use your computer while you are away from it. Carry on with the conversation on your phone, and the agent still has its web browser in the desktop app.

Remote mode is part of the desktop app on Windows, macOS and Linux. It works for one chat at a time: turn it on in each chat you want to continue elsewhere.

## Turn it on

1. In the desktop app, open the chat.
2. Press the remote button in the message box, next to the companion button. It is there when there is a tool that other devices can use, such as the web browser, which is on unless you turned it off (see [The agent's browser](./browser.md)).
3. The panel lists what your other devices can use and what stays on the computer. Choose **Turn on**.

Now open the same chat on another device, signed in to the same account. A line above the message box names the computer, and tells you when it is offline.

For agents that run on **This computer**, other devices reach the chat through [web access](./web-access.md), so switch that on first. For an agent on a server, sign in to the server as usual.

To stop, open the panel again and choose **Turn off**. A step that is running for another device stops at once.

## What is lent, and to whom

- **The agent's web browser** can be used from your other devices.
- **Companion** stays at the computer. Nobody sees or uses your screen from another device.
- Only messages **you** send, in **that chat**, use the computer. Scheduled tasks, triggers, Discord, Telegram and other agents never do, and neither do programs that use an API key.

> The agent's browser may be signed in to your accounts. While remote mode is on, anyone who can use your account on another device can have the agent act on those sites. Turn it off when you don't need it, and sign out on devices you no longer use.

## Staying connected

- The app has to stay open. You can hide its window, look at another chat or lock the screen.
- The computer does not go to sleep by itself while remote mode is on. Closing a laptop's lid or choosing Sleep still does it. The panel says so if the system didn't allow the app to keep it awake.
- After a lost connection the app comes back by itself, and your next message has the tools again. Until then the chat goes on without them, and the agent knows the computer is offline.
- Quitting or restarting the app, installing an update, switching account and signing out turn remote mode off. The app asks first.
- One computer at a time lends its tools to a chat. Turning remote mode on at another one asks before it takes over.

If the connection drops in the middle of a step, the agent is told that the step may or may not have been done, so it looks before it tries again.

## What needs you at the computer

The agent never types passwords and does not solve "prove you are human" checks. When it needs you for one, take over the browser at the computer. Your other devices show what it needs and which computer it is on; there you can only choose **Skip this step**, and the agent goes on without it.
