# Contract: the island, the main window and the app

## Commands

`main` and `companion` may call the first group; the second is for `companion` only. Agent browser windows are refused, as today.

| Command | Does |
|---|---|
| `companion_status` | session, shared items, control, permissions, why it is unavailable |
| `companion_open {agent_id?, topic_id?}` | opens the island; no topic means a new conversation |
| `companion_end` | ends the session |
| `companion_shortcut` / `companion_shortcut_set {keys}` | the shortcut and whether it works |

| Command | Does |
|---|---|
| `companion_wanted` | what the island was asked to open, once |
| `companion_begin {agent_id, topic_id, agent_name}` | starts the session; `false` when the agent has no Computer connection |
| `companion_abilities` | what this system allows, each with a reason if not |
| `companion_windows` / `companion_thumbnail {id}` | the windows to choose from; a small picture of one |
| `companion_share {ids}` / `companion_unshare {id}` | changes what is shared |
| `companion_message {wants_control}` | before each message: reads the connection again, lets the agent work after a Stop, and gives the note that goes with the message |
| `companion_call {agent_id, topic_id, tool, args}` | runs one tool: `{ok, blobs}` or `{error}`, as `browser_call` |
| `companion_answer {question, yes}` | the person's answer to control, borrowing, send/delete, or a step |
| `companion_stop` | stops the work; returns once no action can follow |
| `companion_hide` / `companion_return` / `companion_size {width, height}` | the island's window |
| `companion_open_chat` | shows the conversation in the main window |
| `companion_permission {which}` | opens the system's page for it |

The rules are checked in Rust, inside `companion_call`. The island only shows questions and passes on answers, so a mistake in the page cannot skip one.

## Events

- `companion://changed`: the status, to both windows. An open question is part of it: `{id, kind: control | borrow | sends | deletes | unknown | step, action, on, window, text}`.
- `companion://open`: `companion_wanted` has something new, to the island.

## The platform trait

One implementation per system in `companion/platform/`; nothing outside it asks which system it is.

```rust
trait Desktop: Send + Sync {
    fn can(&self) -> Abilities;                 // list, pictures, act, place, shortcut; each with a reason if not
    fn windows(&self) -> Result<Vec<Window>>;
    fn picture(&self, of: &Handle) -> Result<Picture>;
    fn read(&self, of: &Handle, within: Option<&Control>) -> Result<Vec<Node>>;
    fn act(&self, on: &Control, action: Action) -> Result<()>;
    fn place(&self, of: &Control) -> Option<Rect>;
    fn borrow(&self, of: &Handle) -> Result<Box<dyn Borrowed>>;
}

// Dropping it releases every key and button and puts the pointer and front window back.
trait Borrowed {
    fn send(&mut self, input: Input) -> Result<()>;   // refuses when another window would get it
    fn person_acted(&mut self) -> bool;
}
```

The code in `platform/mod.rs` is the contract; this is its outline. `act` takes no position and no key, on purpose: only `borrow` can move the pointer, and `rules.rs` is the only place that calls it. A `Fake` implementation is used by the tests.
