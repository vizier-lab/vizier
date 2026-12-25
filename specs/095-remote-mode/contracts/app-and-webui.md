# Contract: the app and the WebUI

## Marking a client tool

```ts
interface ClientToolRegistration {
  /** What the remote mode panel calls this tool, and whether other devices may use it. Default: neither listed nor lent. */
  device?: { label: string; remote: boolean }
}
interface ClientCallContext {
  /** Aborted when the call is cancelled: Stop, a timeout, or remote mode turned off. */
  signal: AbortSignal
  /** The call was made for a message from another device. */
  lent: boolean
}
```

A lent call for a tool that is not `remote: true`, or on a conversation that is not hosted, is answered with an error and never handled.

## App commands (main window only)

| Command | In | Out |
|---|---|---|
| `remote_host` | none | `{ host_id, name }`; `host_id` is kept in the app's settings file |
| `remote_awake` | `{ on }` | `{ held, reason? }` |
| `browser_cancel` | `{ agentId, topicId, callId }` | none; no such call is not an error |

`remote_hosting { chats: number }` tells the shell how many conversations are hosted, so the tray's Quit and the account switch can ask first.

## Behaviour

| Where | Rule |
|---|---|
| Composer button | desktop app only; shown when the agent is offered a tool marked `remote: true`, or the chat is hosted |
| Panel | opens on every press; closes with its button, Escape and an outside press (`useDismiss`) |
| Sidebar mark | conversations hosted by this window |
| Host line | on devices that are not the host, while the state is `connected` or `offline` |
| Browser card | without the live browser and while waiting for the person: the request, the computer's name and Skip. Skip is offered only while the saved state is `waiting`. It saves `declined` and sends the same words as today's decline, which now returns early without a desktop shell (`lib/browser/handoff.ts`) and must not. The host releases its browser when it sees `declined` |
| Leaving a hosted chat | its socket stays open |
| Quit, account switch, sign out | ask first, then send `off` and wait at most 1 s for it |
| Reload of the window | sends `off`; hosting does not come back |
