//! Tools and hooks that are a script in the package, run in the sandbox agents' own scripts run
//! in: no network, no files and no other software on the machine.

use std::{path::Path, sync::Arc, time::Duration};

use serde_json::{Map, Value};

use super::LinkError;
use crate::{
    plugins::output::Output,
    sandbox::{ExecutionError, ExecutionReport, MAX_SCRIPT_BYTES, SandboxBridge, SandboxLimits, execute_with_input},
};

/// The key of a script's `input` that the settings are under.
pub const SETTINGS: &str = "settings";

/// Run the file `script` of the package in `dir`, and answer with the value of its last line.
/// What it prints goes to the plugin's output.
pub async fn run(
    dir: &Path,
    script: &str,
    mut input: Map<String, Value>,
    settings: Map<String, Value>,
    timeout: Duration,
    bridge: Arc<dyn SandboxBridge>,
    output: &Output,
) -> Result<Value, LinkError> {
    let closed = |why: String| LinkError::Closed(format!("{script} can't be run: {why}"));
    let path = dir.join(script);
    let facts = tokio::fs::metadata(&path).await.map_err(|e| closed(e.to_string()))?;
    if facts.len() > MAX_SCRIPT_BYTES as u64 {
        return Err(closed(format!("it is larger than {} KB", MAX_SCRIPT_BYTES >> 10)));
    }
    let code = tokio::fs::read_to_string(&path).await.map_err(|e| closed(e.to_string()))?;
    input.insert(SETTINGS.into(), Value::Object(settings));
    let limits = SandboxLimits { timeout, tools_enabled: true };
    // The sandbox counts the time it works, not the time it waits for a tool.
    let running = execute_with_input(&code, Some(Value::Object(input)), limits, bridge);
    let report = tokio::time::timeout(timeout, running).await.map_err(|_| LinkError::TooLate)?;
    answer(report, script, output)
}

fn answer(report: ExecutionReport, script: &str, output: &Output) -> Result<Value, LinkError> {
    report.stdout.lines().for_each(|line| output.line(line));
    let Some(ExecutionError { message, traceback, limit, .. }) = report.error else { return Ok(report.result) };
    if limit.as_deref() == Some("timeout") {
        return Err(LinkError::TooLate);
    }
    let shown = if traceback.is_empty() { &message } else { &traceback };
    output.line(&format!("{script}: {shown}"));
    Err(LinkError::Answered { message, data: None })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::sandbox::NoToolsBridge;

    async fn try_out(code: &str, input: Value, settings: Value) -> (Result<Value, LinkError>, String) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.py"), code).unwrap();
        let output = Output::new(10_000);
        let object = |value: Value| value.as_object().cloned().unwrap();
        let time = Duration::from_millis(500);
        let ran = run(dir.path(), "a.py", object(input), object(settings), time, Arc::new(NoToolsBridge), &output).await;
        (ran, output.snapshot().1)
    }

    #[tokio::test]
    async fn a_script_gets_its_input_and_settings_and_answers_with_its_last_value() {
        let code = "print('at work')\n{'longer': input['text'] * input['settings']['times']}";
        let (ran, printed) = try_out(code, json!({ "text": "ab" }), json!({ "times": 3 })).await;
        assert_eq!(ran.unwrap(), json!({ "longer": "ababab" }));
        assert!(printed.contains("at work"));
    }

    #[tokio::test]
    async fn a_script_that_fails_says_why_and_reaches_nothing_it_did_not_declare() {
        let (ran, printed) = try_out("input['nothing']", json!({}), json!({})).await;
        assert!(matches!(ran, Err(LinkError::Answered { message, .. }) if message.contains("KeyError")));
        assert!(printed.contains("a.py"), "{printed}");
        let (ran, _) = try_out("memory_write(slug='a')", json!({}), json!({})).await;
        assert!(matches!(ran, Err(LinkError::Answered { message, .. }) if message.contains("NameError")));
        let (ran, _) = try_out("open('/etc/passwd').read()", json!({}), json!({})).await;
        assert!(ran.is_err());
        let (ran, _) = try_out("while True:\n    pass", json!({}), json!({})).await;
        assert_eq!(ran, Err(LinkError::TooLate));
    }
}
