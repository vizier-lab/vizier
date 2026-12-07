//! Talking to a page: every call runs the injected driver and answers `{ ok }` or `{ err }`.
//! The webview's native call returns an empty string for a thrown error and `{}` for a
//! promise, so the driver is synchronous and every script catches its own errors.

use std::{sync::Mutex, time::Duration};

use serde::de::DeserializeOwned;
use serde_json::Value;
use tauri::WebviewWindow;
use tokio::{sync::oneshot, time::Instant};

use super::tools::{Fail, PageState};

const DRIVER: &str = include_str!("../../assets/browser/driver.js");
const CALL_LIMIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(100);
/// How long a page is given to load before what is there is reported.
pub const LOAD_LIMIT: Duration = Duration::from_secs(15);

/// A name no page can guess, for the driver of one app run.
pub fn driver_name() -> String {
    format!("__vz_{}", uuid::Uuid::new_v4().simple())
}

pub fn driver_script(name: &str) -> String {
    DRIVER.replace("__VZ_DRIVER__", name)
}

/// Run `script` and give back what it evaluated to, as JSON.
async fn eval(window: &WebviewWindow, script: String) -> Result<Value, Fail> {
    let (tx, rx) = oneshot::channel();
    let tx = Mutex::new(Some(tx));
    window
        .eval_with_callback(script, move |answer| {
            if let Some(tx) = tx.lock().ok().and_then(|mut tx| tx.take()) {
                let _ = tx.send(answer);
            }
        })
        .map_err(|e| Fail::new("no_browser", e.to_string()))?;
    let answer = tokio::time::timeout(CALL_LIMIT, rx)
        .await
        .map_err(|_| Fail::new("timeout", "the page did not answer"))?
        .map_err(|_| Fail::new("no_browser", "the browser closed"))?;
    serde_json::from_str(&answer).map_err(|_| Fail::new("unsupported", "the page could not run the request"))
}

/// Call a driver method.
pub async fn call<T: DeserializeOwned>(
    window: &WebviewWindow,
    driver: &str,
    method: &str,
    argument: Option<&Value>,
) -> Result<T, Fail> {
    let argument = argument.map(Value::to_string).unwrap_or_default();
    let script = format!(
        "(()=>{{try{{const d=window[\"{driver}\"];if(!d)return{{err:\"not_ready\"}};return{{ok:d.{method}({argument})}}}}catch(e){{return{{err:\"\"+((e&&e.message)||e)}}}}}})()"
    );
    let mut answer = eval(window, script).await?;
    if let Some(error) = answer.get("err").and_then(Value::as_str) {
        return Err(Fail::from_page(error));
    }
    serde_json::from_value(answer["ok"].take()).map_err(|e| Fail::new("unsupported", e.to_string()))
}

pub async fn state(window: &WebviewWindow, driver: &str) -> Result<PageState, Fail> {
    call(window, driver, "state", None).await
}

/// Wait until a page other than `before` (a document id) has loaded. `at_least` is how long an
/// address change inside the same document is given to settle. Answers what is there when the
/// limit runs out, or `None` when the driver never answered.
pub async fn loaded(window: &WebviewWindow, driver: &str, before: Option<&str>, at_least: Duration) -> Option<PageState> {
    let start = Instant::now();
    let mut last = None;
    while start.elapsed() < LOAD_LIMIT {
        if let Ok(page) = state(window, driver).await {
            let fresh = before.is_none_or(|doc| page.doc != doc);
            let complete = page.ready == "complete";
            if complete && (fresh || start.elapsed() >= at_least) && page.url != "about:blank" {
                return Some(page);
            }
            // A page that keeps loading something is usable once its document is parsed.
            if fresh && page.ready == "interactive" && start.elapsed() >= Duration::from_secs(8) {
                return Some(page);
            }
            last = Some(page);
        }
        tokio::time::sleep(POLL).await;
    }
    last
}

/// Wait until the page stops changing, for at most `limit`. Answers the page and whether it
/// went quiet.
pub async fn settle(window: &WebviewWindow, driver: &str, limit: Duration) -> (Option<PageState>, bool) {
    let start = Instant::now();
    let mut last: Option<PageState> = None;
    let mut quiet = 0;
    while start.elapsed() < limit {
        tokio::time::sleep(POLL).await;
        // A call fails while a new document replaces the old one.
        let Ok(page) = state(window, driver).await else {
            quiet = 0;
            continue;
        };
        let same = last
            .as_ref()
            .is_some_and(|before| before.doc == page.doc && before.mutations == page.mutations && before.url == page.url);
        quiet = if same && page.ready == "complete" { quiet + 1 } else { 0 };
        last = Some(page);
        if quiet >= 3 {
            return (last, true);
        }
    }
    (last, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_driver_gets_this_runs_name() {
        let name = driver_name();
        assert!(driver_script(&name).contains(&name));
        assert!(!driver_script(&name).contains("__VZ_DRIVER__"));
    }
}
