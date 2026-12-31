//! A plugin for tests: an MCP server on standard input and output, written without a library so
//! that what goes over the line is what an author in any language would write. The test binary
//! itself is the program, run again with the one test that is it.
#![allow(dead_code)]

use std::{
    io::{BufRead, Write},
    path::Path,
};

use serde_json::{Value, json};

/// Whether a test has it break down, now and at each start.
fn broken() -> bool {
    std::fs::read_to_string("mark").is_ok_and(|mark| Path::new(&format!("{mark}.broken")).exists())
}

/// Only a program when started by a manifest from [`package`].
#[test]
#[ignore = "it is the plugin that other tests start"]
fn plugin_program() {
    if Path::new("vizier-plugin.yaml").exists() {
        serve();
    }
}

/// The command that starts it.
pub fn command() -> Vec<String> {
    let me = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    let test = module_path!().split_once("::").map_or(String::new(), |(_, module)| format!("{module}::"));
    [&me, "--ignored", "--exact", &format!("{test}plugin_program"), "--nocapture", "--test-threads=1"].map(str::to_string).into()
}

/// Write a package into `dir`: the test plugin as `id`, with `more` of a manifest. Each start of
/// it adds a line to `mark`.
pub fn package(dir: &Path, id: &str, version: &str, more: &str, mark: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let run = match more.contains("run:") {
        true => String::new(),
        false => format!("run: {{ command: {} }}\n", json!(command())),
    };
    let text = format!(
        "manifest: 1\nid: {id}\nname: Test {id}\nversion: {version}\nsummary: A plugin for tests.\nvizier: '*'\n{run}{}",
        more.replace("$COMMAND", &json!(command()).to_string())
    );
    std::fs::write(dir.join("vizier-plugin.yaml"), text).unwrap();
    std::fs::write(dir.join("mark"), mark.to_string_lossy().as_bytes()).unwrap();
}

fn say(message: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{message}");
    let _ = out.flush();
}

fn tools() -> Value {
    let tool = |name: &str, properties: Value| json!({ "name": name, "description": format!("Test: {name}."), "inputSchema": { "type": "object", "properties": properties } });
    json!([
        tool("echo", json!({ "text": { "type": "string" } })),
        tool("sleep", json!({ "seconds": { "type": "number" } })),
        tool("crash", json!({})),
        tool("flood", json!({})),
        tool("fail", json!({})),
        tool("cancelled", json!({})),
    ])
}

fn serve() {
    // The test harness has printed the name of the test, without an end of the line.
    println!();
    if broken() {
        std::process::exit(9);
    }
    if let Ok(mark) = std::fs::read_to_string("mark") {
        let mut file = std::fs::OpenOptions::new().append(true).create(true).open(mark).unwrap();
        writeln!(file, "started").unwrap();
    }
    eprintln!("the test plugin is up");
    let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        if message["method"] == "notifications/cancelled" {
            cancelled.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        let Some(id) = message.get("id").cloned() else { continue };
        let cancelled = cancelled.clone();
        // Each in a thread, as a server for many agents at once would.
        std::thread::spawn(move || match answer(&message, &cancelled) {
            Ok(result) => say(json!({ "jsonrpc": "2.0", "id": id, "result": result })),
            Err(why) => say(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": why } })),
        });
    }
    std::process::exit(0);
}

fn answer(message: &Value, cancelled: &std::sync::atomic::AtomicUsize) -> Result<Value, String> {
    let params = &message["params"];
    let text = |value: Value| json!({ "content": [{ "type": "text", "text": value.as_str().map_or(value.to_string(), str::to_string) }] });
    match message["method"].as_str().unwrap_or_default() {
        "initialize" => Ok(json!({
            "protocolVersion": params["protocolVersion"],
            "capabilities": { "tools": { "listChanged": true } },
            "serverInfo": { "name": "test", "version": "1" },
        })),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            let input = &params["arguments"];
            match params["name"].as_str().unwrap_or_default() {
                "echo" => Ok(json!({
                    "content": [],
                    "structuredContent": {
                        "text": input["text"],
                        "vizier": params["_meta"]["vizier"],
                        "env": std::env::vars().filter(|(k, _)| k.starts_with("VIZIER_")).collect::<std::collections::BTreeMap<_, _>>(),
                        "process": std::process::id(),
                    },
                })),
                "sleep" => {
                    std::thread::sleep(std::time::Duration::from_secs_f64(input["seconds"].as_f64().unwrap_or(1.0)));
                    Ok(text(json!("slept")))
                }
                "crash" => {
                    eprintln!("the test plugin crashes");
                    std::process::exit(7)
                }
                "flood" => {
                    let line = "x".repeat(1 << 10);
                    (0..20_000).for_each(|_| eprintln!("{line}"));
                    Ok(text(json!("flooded")))
                }
                "fail" => Ok(json!({ "content": [{ "type": "text", "text": "it went wrong" }], "isError": true })),
                "cancelled" => Ok(text(json!(cancelled.load(std::sync::atomic::Ordering::SeqCst)))),
                other => Err(format!("no tool {other}")),
            }
        }
        "vizier/echo" => Ok(json!({ "asked": params })),
        "vizier/hook" => Ok(judge(params)),
        other => Err(format!("no method {other}")),
    }
}

/// Write each question of a hook down beside the mark, and answer it: what says `4929` is denied,
/// and `secret-word` is taken out of replies.
fn judge(params: &Value) -> Value {
    if broken() {
        std::process::exit(9);
    }
    if let Ok(mark) = std::fs::read_to_string("mark") {
        let mut file = std::fs::OpenOptions::new().append(true).create(true).open(format!("{mark}.hooks")).unwrap();
        // In one write, since many are answered at once.
        let _ = file.write_all(format!("{params}\n").as_bytes());
    }
    let mut value = params["value"].clone();
    let text = value["text"].as_str().map(str::to_string);
    match (params["at"].as_str(), text) {
        _ if value.to_string().contains("4929") => json!({ "do": "deny", "reason": "card number" }),
        (Some("reply"), Some(text)) if text.contains("secret-word") => {
            value["text"] = text.replace("secret-word", "[removed]").into();
            json!({ "do": "change", "value": value })
        }
        _ => json!({ "do": "go_on" }),
    }
}
