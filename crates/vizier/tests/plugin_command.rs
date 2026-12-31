//! `vizier plugin` against a running Vizier, and against the storage of one that isn't running.
#![cfg(all(unix, feature = "role-worker", feature = "role-gateway-http"))]

use std::{
    path::Path,
    process::{Child, Command, Output, Stdio},
    time::Duration,
};

const RUN: &str = "#!/bin/sh\necho up >&2\nwhile read -r line; do\n  id=$(printf '%s' \"$line\" | sed -n 's/.*\"id\":\\([0-9]*\\).*/\\1/p')\n  case \"$line\" in\n    *'\"initialize\"'*) result='{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{\"tools\":{}},\"serverInfo\":{\"name\":\"t\",\"version\":\"1\"}}' ;;\n    *tools/list*) result='{\"tools\":[{\"name\":\"hello\",\"description\":\"Says hello.\",\"inputSchema\":{\"type\":\"object\"}}]}' ;;\n    *) result='{}' ;;\n  esac\n  [ -n \"$id\" ] && printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":%s}\\n' \"$id\" \"$result\"\ndone\n";

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn vizier(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vizier"));
    command.args(args).arg("--config").arg(dir.join("config.yaml")).current_dir(dir).env("HOME", dir);
    for name in ["VIZIER_DATA_DIR", "VIZIER_STORAGE", "VIZIER_ROLE", "VIZIER_OBJECTS"] {
        command.env_remove(name);
    }
    command.stdin(Stdio::null());
    command
}

fn plugin(dir: &Path, args: &[&str]) -> (bool, String) {
    let Output { status, stdout, stderr } = vizier(dir, &[&["plugin"], args].concat()).output().unwrap();
    (status.success(), format!("{}{}", String::from_utf8_lossy(&stdout), String::from_utf8_lossy(&stderr)))
}

fn start(dir: &Path, more: &[&str]) -> Running {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    let log = std::fs::File::create(dir.join("log")).unwrap();
    let mut command = vizier(dir, &[&["run", "--port", &port], more].concat());
    let running = Running(command.stdout(log.try_clone().unwrap()).stderr(log).spawn().unwrap());
    // `plugin list` would answer from the storage before it is up.
    until(dir, "it is up", || plugin(dir, &["on", "nothing"]).1.contains("not found"));
    running
}

fn until(dir: &Path, what: &str, mut check: impl FnMut() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("never: {what}\n{}", std::fs::read_to_string(dir.join("log")).unwrap_or_default());
}

fn package(dir: &Path, version: &str) {
    use std::os::unix::fs::PermissionsExt;
    let package = dir.join("package");
    std::fs::create_dir_all(&package).unwrap();
    let manifest = format!(
        "manifest: 1\nid: greeter\nname: Greeter\nversion: {version}\nsummary: Says hello.\nvizier: '*'\nrun: {{ command: [sh, ./run.sh] }}\nbuild: {{ commands: [[sh, ./install.sh]] }}\ntools: {{ only: [hello] }}\n"
    );
    std::fs::write(package.join("vizier-plugin.yaml"), manifest).unwrap();
    std::fs::write(package.join("install.sh"), format!("echo built >> {}/built\n", dir.display())).unwrap();
    std::fs::write(package.join("run.sh"), RUN).unwrap();
    std::fs::set_permissions(package.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn plugins_are_looked_after_from_the_command_line() {
    // Short, because a socket's path has a limit.
    let dir = tempfile::Builder::new().prefix("vz").tempdir_in("/tmp").unwrap();
    let dir = dir.path();
    std::fs::write(dir.join("config.yaml"), "vizier:\n  storage: { type: sqlite }\n  catalogue: { refresh: false }\n  channels: { http: { port: 9999, jwt_secret: test } }\n").unwrap();
    package(dir, "1.0.0");

    let running = start(dir, &[]);
    assert!(plugin(dir, &["list"]).1.contains("No plugins installed."));
    let (done, said) = plugin(dir, &["install", "package"]);
    assert!(!done && said.contains("--yes") && said.contains("install.sh") && said.contains("echo built"), "{said}");
    assert!(!dir.join("built").exists(), "it ran before anybody agreed");
    let (done, said) = plugin(dir, &["install", "package", "--yes"]);
    assert!(done && said.contains("Greeter 1.0.0 is installed."), "{said}");
    until(dir, "it is ready", || plugin(dir, &["list"]).1.contains("ready"));
    until(dir, "it has printed", || plugin(dir, &["logs", "greeter"]).1.contains("up"));

    assert!(plugin(dir, &["update", "greeter", "--yes"]).1.contains("up to date"));
    package(dir, "1.1.0");
    let (done, said) = plugin(dir, &["update", "greeter", "--yes"]);
    assert!(done && said.contains("Different from 1.0.0") && said.contains("Greeter 1.1.0 is installed."), "{said}");
    assert!(plugin(dir, &["back", "greeter"]).1.contains("at 1.0.0 again"));
    assert!(plugin(dir, &["on", "nothing"]).1.contains("not found"));
    drop(running);

    // Vizier isn't running: it can still be listed and turned off, and nothing else.
    let (done, said) = plugin(dir, &["list"]);
    assert!(done && said.contains("isn't running"), "{said}");
    assert!(!plugin(dir, &["remove", "greeter"]).0);
    let (done, said) = plugin(dir, &["off", "greeter"]);
    assert!(done && said.contains("greeter is off."), "{said}");

    let running = start(dir, &["--no-plugins"]);
    assert!(plugin(dir, &["on", "greeter"]).0);
    let said = plugin(dir, &["list"]).1;
    assert!(said.contains("turned off in this server's configuration"), "{said}");
    assert!(!plugin(dir, &["update", "greeter", "--yes"]).0);
    drop(running);

    let _running = start(dir, &[]);
    until(dir, "it is ready", || plugin(dir, &["list"]).1.contains("ready"));
    assert!(plugin(dir, &["remove", "greeter", "--yes"]).0);
    assert!(plugin(dir, &["list"]).1.contains("No plugins installed."));
}
