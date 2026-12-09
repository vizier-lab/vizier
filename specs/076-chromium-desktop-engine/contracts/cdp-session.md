# Contract: the CDP session inside the app

`app/src-tauri/src/browser/cdp.rs`. Internal to the desktop app; nothing outside the process can reach it.

## Transport

- **Out**: `WebviewCefExt::send_dev_tools_message(json bytes)`. The `id` always comes from `tauri_runtime_cef::allocate_devtools_message_id()`. A child frame's call adds `"sessionId"`.
- **In**: one `on_dev_tools_protocol` observer per webview, registered before the first navigation. It runs on CEF's UI thread, so it only decodes `method`, `sessionId` and `id` and pushes to a channel. Its own allocator range keeps the runtime's requests apart; results with an id we did not allocate are ignored.
- **No port**: `RemoteDebugging::Disabled` stays as it is. Tests assert that the `Cef` builder never sets it otherwise.

## API

```rust
impl Cdp {
    async fn call(&self, method: &str, params: Value, session: Option<&str>, limit: Duration) -> Result<Value, Fail>;
    fn events(&self) -> broadcast::Receiver<Event>;
    fn close(&self); // fails every pending call with Fail::Closed
}
pub struct Event { pub session: Option<String>, pub method: String, pub params: Value }
pub enum Fail { Timeout, Closed, Protocol { code: i64, message: String }, /* existing 075 variants */ }
```

## Enabled at creation

`Page.enable`, `Page.setLifecycleEventsEnabled {enabled: true}`, `Network.enable`, `DOM.enable`, `Accessibility.enable`, `Runtime.enable`, `Performance.enable`, and `Target.setAutoAttach {autoAttach: true, waitForDebuggerOnStart: false, flatten: true}`. Each attached frame session gets the same domains.

## Never sent

- `Input.*` aimed at a node flagged `password`.
- `Runtime.evaluate` with page-supplied text.
- `Browser.close`, `Target.createTarget` and `Target.createBrowserContext`. Windows and tabs are made only through Tauri, so 075's limits and guards apply.
- `Page.setDownloadBehavior` beyond the downloads folder 075 stages to.
