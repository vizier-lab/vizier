# Research: Remote mode

Paths are from the repository root. "Sender" is the socket a message came from; "host" is the socket of the computer that lends its tools.

## R1. Why staying connected is not enough

**Finding**: a turn's client tools come from one `ClientBinding`, made by `bind_client_tools` (`crates/vizier-http/src/api/v1/agents/channel.rs:839`) from the frame and the socket that sent it. `VizierAgent::chat` resolves it at turn start (`agents/agent/mod.rs:988`). A host that is connected but did not send the message is never asked.

**Decision**: the host registers its tools for the conversation, and a turn resolves the sender's binding **and** the host's.

**Alternatives**: relaying the phone's message through the desktop app, rejected: the message would stop working when the computer is offline. Running the browser on the server, rejected: the sign-ins and the browser are the person's.

## R2. Where the host's registration lives

**Decision**: in the bus's `SharedState`, one record per conversation, written with `cas` to claim and `put_ttl` (24 h) to refresh. The record carries `connected_until_ms`, as `agents/views.rs` carries its deadline.

**Rationale**: gateway and worker may be different nodes, and shared state is where they already meet (agent health and setup views). In one process it is in memory. No table, no migration and no second backend. A server restart loses the record, but it also closes the host's socket, and the host registers again when it reopens.

**Alternatives**: a database table, rejected: two migrations for something that must not outlive the app. A map in the gateway process, rejected: a phone on another gateway node would not see it.

## R3. When the tools are looked up

**Decision**: at turn start, by the engine. The gateway only marks who may borrow: `VizierRequest.borrower = Some(user_id)`, engine-only and travelling beside `client` in `transport/wire.rs`.

**Rationale**: a message can wait behind a running turn. Looking up late means a host that was turned off meanwhile lends nothing, and one that came back does.

A message steered into a running turn does not change that turn's tools, as today.

## R4. Who may borrow

**Decision**: `borrower` is set only for `AuthMethod::Jwt` and `AuthMethod::Desktop`, on chat, audio, client event and question answer requests, and on live voice turns of such a caller. It must equal the record's `user_id`. It is cleared on receipt and never read from a client.

**Rationale**: a conversation's channel holds its person's username (`conversation_channel`, `topic.rs`), so another person or a channel cannot reach the session at all. API keys can, because they act in their owner's name, but they are handed to outside systems. `RequestSender.limited` is false for an unscoped key, so it is not enough. Tasks, triggers, dreams, workers and consultations never pass through this code, so their requests have no borrower. Detached scripts already drop client tools.

**Shared chats** are read-only copies, so nobody else can send into the original. The check still stands on its own.

## R5. Two connections in one turn

**Decision**: `ClientTools` entries each hold their own `ClientLink` and a `lent` flag, instead of one link for all. The sender's declarations come first; a host tool with the same category and name is dropped. If the host is the sender, only the sender's binding is used. Each socket is told the final names of its own tools only.

**Rationale**: naming, history, files, cards and timeouts work per call already, so the rest of the client tool path stays.

A lent tool is never deferred, even if declared deferrable: a deferred step would run later, when nobody expects it.

## R6. Losing the connection during a step

**Decision**: a lent call ends in one of two ways, and the agent is told which:
- **nothing was sent** (`CallEnd::Unreachable`): `host_offline`
- **sent, no answer** (`Disconnected`): `host_lost`, "it may or may not have been done; look before trying again"

Both are stored as the existing `disconnected` outcome, so there is no new status. Nothing is retried.

## R7. Knowing that the host is there

**Finding**: the topic socket pings every 30 s but only gives up after 300 s of silence. A sleeping laptop would look connected for five minutes.

**Decision**: the host sends `client_host {beat}` every 15 s. Each beat sets `connected_until` to 45 s ahead and is published to the conversation as a `client_host` frame with `fresh_ms`. Another device shows "offline" when no frame has arrived within that time. A closed socket publishes "offline" at once.

**Rationale**: both ends work out the deadline themselves, so it also holds when a gateway node dies, and no server timer is needed. The beat comes from the window that answers calls, so it says that this window is running, not only that the network is up.

**Alternative**: shortening the socket's idle timeout, rejected: it changes every client.

## R8. Turning it off

**Decision**: three layers, so that a slow network cannot keep it on.
1. The app stops lending first: it refuses every new lent call and cancels the running one.
2. `client_host {off}` deletes the record.
3. The gateway revokes the connection's lending: waiting lent calls end, later ones are refused, also those of a turn already running. `Relay::Call` carries `lent` so this holds between nodes.

**Finding**: the WebUI ignores `client_tool_cancelled` today, so a stopped turn leaves its browser step running until it ends.

**Decision**: `ClientCallContext` gets an `AbortSignal`, aborted by that frame, and a `browser_cancel` command. The browser checks it before sending input and while waiting for a page, never between a press and its release. This also makes Stop at the computer quicker.

## R9. Hosting in the window

**Decision**: the main window's page hosts, not Rust. `stores/remote.ts` keeps the hosted conversations, and `stores/turns.ts` does not drop a hosted conversation when the person leaves it.

**Rationale**: the tools, their handlers and the upload of their files are already there. A future tool needs only its mark (FR-009). Moving it to Rust would mean a second registry.

The state is lost with the page, which is what FR-005 asks for. After a crash the server's record remains, shown as offline, until the app opens that conversation (it sees its own `host_id` and removes it) or 24 h pass.

## R10. Marking a tool

**Decision**: `ClientToolRegistration` gets `device?: { label: string; remote: boolean }`. The panel lists the labels of the tools offered to this agent. Only `remote: true` is lent. No mark means neither listed nor lent.

- Web browser: `{ label: 'Web browser', remote: true }`
- Companion, including the request to share a window: `{ label: 'Companion', remote: false }`

## R11. Staying awake

**Decision**: a small `app/src-tauri/src/awake.rs`, on while at least one conversation is hosted, that keeps the system but not the screen awake.

| System | How |
|---|---|
| macOS | `NSProcessInfo.beginActivityWithOptions` (user initiated, idle system sleep disabled). It also prevents App Nap, which would slow a hidden app's timers |
| Windows | `PowerCreateRequest` + `PowerSetRequest(SystemRequired)`: not bound to a thread |
| Linux | the desktop portal's `Inhibit` with the Suspend flag, through `ashpd` |

If a system refuses, the panel says the computer may go to sleep.

**Rationale**: `objc2-foundation`, `windows` and `ashpd` are dependencies already, so this needs only features. **Alternative**: the [`keepawake`](https://docs.rs/crate/keepawake/0.6.1) crate, rejected as a new dependency for three calls; it also does not document App Nap.

Sleep from closing the lid [can't be prevented on macOS](https://developer.apple.com/library/archive/qa/qa1340/_index.html), so the panel says it.

## R12. The browser with the screen locked: **not verified**

**What is known**
- The app already switches off background throttling and occlusion (`shell.rs:738`), and agent windows are always hidden.
- [Chromium counts every window as occluded on a locked Windows screen](https://chromium.googlesource.com/chromium/src/+/master/docs/windows_native_window_occlusion_tracking.md). The switches should cover it, but nothing found confirms this for CEF, or says anything about a sleeping display on macOS.
- Reading a page uses the accessibility tree and needs no painting. A picture that fails does not fail its call (`keep_picture`).
- Input and "wait until settled" may need frames, and are the risk.

**Decision**: the first task measures this on all three systems with [quickstart](quickstart.md) step 1, before anything is built. It can use today's app: a message that makes the agent browse for several minutes, with the screen locked meanwhile.

**If it fails**: try CDP's `Emulation.setFocusEmulationEnabled`, then keep the display awake as well. If neither works on a system, the panel says that the browser pauses while the screen is locked, and FR-013 comes back to the maintainer.

## R13. Older servers and the API version

**Finding**: the app refuses a server whose minor API version is below its own (`docs/architecture/desktop.md`).

**Decision**: new frames raise `API_VERSION` to 1.4. No capability flag and no message of its own. An older app on a newer server ignores the new frame.

## R14. This computer

The app's own engine and web access share one runtime, so the phone and the window meet in the same state and nothing special is needed. The window's caller is `AuthMethod::Desktop` and the phone's is `Jwt`, for the same user id.

The panel reads the web access status. If it is off, or serves only this computer, the panel says so and links to the setting. Turning remote mode on stays possible.

## R15. The host's name

`gethostname` (already in the dependency tree) without its `.local` ending. It is text from a client that reaches the model, so the server keeps 64 characters and drops control characters.
