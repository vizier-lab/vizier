# Contract: the island, the main window and the app

## Commands

`main` and `companion` may call the first group; the second is for `companion` only. Agent browser windows are refused, as today.

| Command | Does |
|---|---|
| `companion_status` | session, shared items, control, permissions, why it is unavailable |
| `companion_open {agent_id?, topic_id?}` | opens the island; no topic means a new conversation |
| `companion_end` | ends the session |

| Command | Does |
|---|---|
| `companion_windows` | the windows to choose from, with small pictures, and the monitor |
| `companion_share {items}` / `companion_unshare {id}` | changes what is shared |
| `companion_call {tool, args, call_id}` | runs one tool: `{ok, blobs}` or `{error}`, as `browser_call` |
| `companion_answer {question, answer}` | the person's answer to control, borrowing, send/delete, or a step |
| `companion_stop` | stops the work; returns once no action can follow |
| `companion_hide` / `companion_size {height}` | the island's window |
| `companion_permission {which}` | opens the system's page for it |

The rules are checked in Rust, inside `companion_call`. The island only shows questions and passes on answers, so a mistake in the page cannot skip one.

## Events

- `companion://changed`: the status, to both windows.
- `companion://question`: `{id, kind: control | borrow | sends | deletes | step, text, control}`, to the island.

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

`act` takes no position and no key, on purpose: only `borrow` can move the pointer, and `rules.rs` is the only place that calls it. A `Fake` implementation is used by the tests.
