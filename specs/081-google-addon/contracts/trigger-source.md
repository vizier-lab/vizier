# Contract: a trigger kind's background source

The engine half of FR-036…FR-040.

## 1. The trait

```rust
// crates/vizier-core/src/triggers/source.rs
#[async_trait::async_trait]
pub trait TriggerSource: Send + Sync {
    /// The kind id it serves, for logs and for the state table's owner check.
    fn id(&self) -> &'static str;
    /// Never returns. Runs while the node owns control.
    async fn run(&self, deps: VizierDependencies, gate: Arc<dyn Gate>);
}

pub trait TriggerKind {
    /// A background source, or `None` for a kind that only receives pushes.
    fn source(&self) -> Option<Arc<dyn TriggerSource>> { None }
}
```

Both defaults keep `webhook` and every existing kind unchanged.

## 2. Starting it

`crates/vizier-core/src/scheduler/mod.rs`, replacing the single hard-coded spawn:

```rust
for kind in deps.triggers.kinds.all() {
    if let Some(source) = kind.source() {
        tokio::spawn(source.run(deps.clone(), gate.clone()));
    }
}
```

- one instance per kind, never per trigger;
- the scheduler still runs only under `ServerRole::Control`, so a gateway never runs a source;
- the gate is checked every tick; a source that loses control does no work and keeps its state;
- a source that panics must not take the node down: spawn it inside the scheduler's existing
  supervised task boundary (the same one that restarts a failed subsystem) and log its id.

## 3. What a source must do

1. **List its triggers** from storage every few seconds, filtered by `kind == self.id()` and
   `accepts_events()`; an inactive, unapproved or addon-removed trigger is skipped and its watch is
   stopped.
2. **Per trigger, keep progress** in `trigger_source_state` (see data-model §7): read it at the start
   of a pass, write it only after the pass' admissions return.
3. **Never overlap**: a per-trigger in-flight set, like `monitor::Running`.
4. **Back off**: consecutive failures double from 2 s to 5 min, never below the trigger's interval;
   a success resets. A failure that means the grant is gone sets attention and stops the passes.
5. **Never start a run**: report events through `triggers::accept(deps, trigger, payload,
   delivery_id)`. The source may not call `process`, `start_trigger_run` or an agent client.
6. **Cap its work**: the per-pass bounds of the spec's FR-044.

## 4. Migrating the monitor

`monitor::run_source` becomes `MonitorSource`:

```rust
#[async_trait]
impl TriggerSource for MonitorSource {
    fn id(&self) -> &'static str { "monitor" }
    async fn run(&self, deps, gate) { /* the existing loop, unchanged */ }
}
```

- `MonitorKind::source()` returns `Arc::new(MonitorSource { limits })`;
- the loop drops its `t.kind == "monitor"` filter and lists `self.id()`;
- the `trigger_monitor` table becomes `trigger_source_state`; `MonitorRecord` becomes `SourceRecord` with a
  `state: Value` (`'{}'` for a monitor);
- `service/triggers.rs`: the `is_monitor` guards read `deps.triggers.kinds.get(kind)` and ask for the
  source's state instead of matching the id. The response field stays `monitor` (client
  compatibility) and is filled for any kind that has state;
- `summary()` counts a stopped source the same way it counts a stopped monitor.

The existing monitor tests move with the code and must pass unchanged, except where they named
`monitor_record` directly.

## 5. The Gmail source

```rust
pub struct GmailSource { wake: Arc<Notify>, jwks: Arc<Jwks> }
```

One loop, every 15 s (`select!` on the tick and the wake):

| Trigger's mode | What a pass does |
|---|---|
| poll | due when `next_run_at` is null/past; `history.list` from the cursor; `next_run_at = now + interval` |
| pull | `subscriptions.pull` (max 10, no `returnImmediately`); decode each notification; `history.list`; `acknowledge` after admission |
| push | no scheduled pass; the wake runs it; a daily pass renews the watch and repairs the expiry |

Shared by all three: the history read, the filter, the admissions, the cursor write, the resync, the
dedup delivery ids, the caps.

## 6. Lifecycle events

| Event | What happens |
|---|---|
| trigger created/activated/approved | nothing is spawned; the source notices within one list refresh (≤15 s), or at once on the wake |
| trigger edited | state is kept; a changed label/query/filter applies from the current cursor |
| trigger deactivated | passes stop; a Gmail watch is stopped (`users.stop`) on the next list refresh |
| trigger deleted | the state row is deleted with it (cascade) |
| addon removed | `triggers::addon_removed` deactivates the trigger; the source stops its watch and passes |
| node loses control | every source idles; on control it resumes from stored state |

## 7. Tests this contract implies

- `TriggerKinds::with_addons` unchanged: a kind with no source behaves as before;
- a test-only kind with a source is listed once and served twice (two triggers) from one loop;
- the monitor's behaviour is bit-for-bit: same schedule, same backoff, same state row after a
  restart (migration test with a pre-migration row);
- a source that is inactive does nothing until activation, then takes effect within one refresh;
- no `"monitor"` literal remains in `service/triggers.rs` or `scheduler/mod.rs` (grep test).
