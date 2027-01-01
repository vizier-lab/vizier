use super::*;
use crate::projects::git::tests::repo;

struct Rig {
    dir: tempfile::TempDir,
    _data: tempfile::TempDir,
    host: Arc<ProjectsHost>,
    id: String,
}

impl Rig {
    fn new() -> Self {
        let (dir, data) = (repo(), tempfile::tempdir().unwrap());
        let host = Arc::new(ProjectsHost::new(data.path().into(), Box::new(|_| {})));
        let mut rig = Self { dir, _data: data, host, id: String::new() };
        let opened = rig.ok("POST", "/projects", json!({ "agent_id": "a", "folder": rig.dir.path() }));
        rig.id = opened["id"].as_str().unwrap().into();
        rig.ok("POST", &rig.at("sessions"), json!({ "topic_id": "t" }));
        rig
    }

    fn at(&self, rest: &str) -> String {
        format!("/projects/{}/{rest}", self.id)
    }

    fn ask(&self, method: &str, path: &str, body: Value) -> (u16, Value) {
        let reply = handle(&self.host, "me", method, path, body.to_string().as_bytes());
        (reply.status, reply.body)
    }

    fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (status, body) = self.ask(method, path, body);
        assert_eq!(status, 200, "{method} {path}: {body}");
        body["data"].clone()
    }

    fn get(&self, rest: &str) -> Value {
        self.ok("GET", &self.at(rest), Value::Null)
    }

    /// The code of a refusal.
    fn refused(&self, method: &str, rest: &str, body: Value) -> (u16, String) {
        let (status, body) = self.ask(method, &self.at(rest), body);
        (status, body["code"].as_str().unwrap_or_default().into())
    }
}

#[test]
fn paths_of_projects() {
    assert!(is_projects_path("/projects?agent=a") && is_projects_path("/projects/x/state"));
    assert!(!is_projects_path("/projectsx") && !is_projects_path("/agents/projects"));
}

#[test]
fn a_folder_is_opened_once_and_closed_without_touching_it() {
    let rig = Rig::new();
    let again = rig.ok("POST", "/projects", json!({ "agent_id": "a", "folder": rig.dir.path() }));
    assert_eq!(again["id"], rig.id.as_str());
    assert_eq!(again["branch"], "main");
    for folder in ["relative", "/", "/no/such/folder", "~"] {
        assert!(rig.ask("POST", "/projects", json!({ "agent_id": "a", "folder": folder })).0 >= 400, "{folder}");
    }
    rig.ok("PATCH", &rig.at(""), json!({ "name": "Notes" }));
    assert_eq!(rig.ok("GET", "/projects?agent=a", Value::Null)[0]["name"], "Notes");
    assert_eq!(rig.ok("GET", "/projects?agent=b", Value::Null), json!([]));
    rig.ok("DELETE", &rig.at(""), Value::Null);
    assert_eq!(rig.ok("GET", "/projects?agent=a", Value::Null), json!([]));
    assert!(rig.dir.path().join("notes.txt").exists());
}

#[test]
fn saving_never_overwrites_what_was_not_seen() {
    let rig = Rig::new();
    let file = rig.get("file?path=notes.txt&session=t");
    assert_eq!((file["text"].as_str(), &file["marks"]), (Some("one\ntwo\n"), &json!({})));
    let save = |text: &str, seen: &Value| json!({ "text": text, "expected_sha256": seen });
    let saved = rig.ok("PUT", &rig.at("file?path=notes.txt"), save("one\n2\n", &file["sha256"]));
    assert_eq!(saved["marks"], json!({ "2": "mod" }));
    assert_eq!(rig.refused("PUT", "file?path=notes.txt", save("x", &file["sha256"])), (409, "changed_on_disk".into()));
    assert_eq!(std::fs::read_to_string(rig.dir.path().join("notes.txt")).unwrap(), "one\n2\n");
    assert_eq!(rig.refused("PUT", "file?path=../x", save("x", &json!(""))).0, 400);
    assert_eq!(rig.refused("PUT", "file?path=.git/config", save("x", &json!(""))).0, 400);
    assert_eq!(rig.get("file?path=gone.txt")["text"], Value::Null);
    assert!(rig.get("diff?path=notes.txt").as_str().unwrap().contains("+2"));
}

#[test]
fn what_is_not_text_is_described() {
    let rig = Rig::new();
    std::fs::write(rig.dir.path().join("a.bin"), [0u8, 1, 2]).unwrap();
    std::fs::write(rig.dir.path().join("latin.txt"), [b'a', 0xe9, b'b']).unwrap();
    for path in ["a.bin", "latin.txt", ""] {
        let file = rig.get(&format!("file?path={path}"));
        assert!(file["text"].is_null() && file["note"].is_string(), "{file}");
    }
}

#[test]
fn settings_the_person_saves_are_accepted_and_others_wait() {
    let rig = Rig::new();
    let free = r#"{"permissions":{"preset":"free"}}"#;
    std::fs::create_dir_all(rig.dir.path().join(".vizier")).unwrap();
    std::fs::write(rig.dir.path().join(".vizier/settings.json"), free).unwrap();
    let state = rig.get("state?session=t");
    assert_eq!((state["preset"].as_str(), state["settings"]["file"].as_str()), (Some("balanced"), Some(".vizier/settings.json")));
    assert!(rig.refused("POST", "settings/accept", json!({ "sha256": "other" })).0 >= 400);
    rig.ok("POST", &rig.at("settings/accept"), json!({ "sha256": state["settings"]["sha256"] }));
    assert_eq!(rig.get("state?session=t")["preset"], "free");

    let cautious = r#"{"permissions":{"preset":"cautious"}}"#;
    let file = rig.get("file?path=.vizier/settings.json");
    rig.ok("PUT", &rig.at("file?path=.vizier/settings.json"), json!({ "text": cautious, "expected_sha256": file["sha256"] }));
    let state = rig.get("state");
    assert_eq!((state["preset"].as_str(), &state["settings"]), (Some("cautious"), &Value::Null));
}

#[test]
fn a_branch_of_ones_own() {
    let rig = Rig::new();
    let branch = |name: &str, create: bool, worktree: bool| json!({ "name": name, "create": create, "worktree": worktree });
    rig.ok("POST", &rig.at("branches?session=t"), branch("feat", true, true));
    let state = rig.get("state?session=t");
    assert_eq!((state["branch"].as_str(), state["worktree"].as_bool()), (Some("feat"), Some(true)));
    assert_eq!(rig.get("state")["branch"], "main");
    // Its folder is kept out of the project's own changes.
    assert_eq!(rig.get("state")["changed"], json!([]));

    // Another conversation joins it where it is, and the first goes back.
    rig.ok("POST", &rig.at("sessions"), json!({ "topic_id": "u", "branch": "feat" }));
    assert_eq!(rig.get("state?session=u")["branch"], "feat");
    rig.ok("POST", &rig.at("branches?session=t"), branch("main", false, false));
    assert_eq!(rig.get("state?session=t")["worktree"], false);
    rig.ok("POST", &rig.at("branches?session=t"), branch("plain", true, false));
    assert_eq!(rig.get("state")["branch"], "plain");
    let sessions = rig.get("sessions");
    assert_eq!(sessions.as_array().unwrap().len(), 2);
    let names: Vec<_> = rig.get("branches?session=t").as_array().unwrap().iter().map(|b| (b["name"].as_str().unwrap().to_string(), b["current"].as_bool().unwrap(), b["worktree"].as_bool().unwrap())).collect();
    assert!(names.contains(&("feat".into(), false, true)) && names.contains(&("plain".into(), true, false)), "{names:?}");
    assert!(rig.refused("POST", "branches?session=t", branch("no such", false, false)).0 >= 400);
}

#[test]
fn a_spec_as_the_window_draws_it() {
    let rig = Rig::new();
    std::fs::create_dir(rig.dir.path().join("specs")).unwrap();
    std::fs::write(rig.dir.path().join("specs/demo.md"), "# Demo\n\nStatus: Agreed\n\n- **R1**: Reads well.\n  - Check: a person reads it\n").unwrap();
    assert_eq!(rig.get("specs?session=t"), json!(["specs/demo.md"]));
    let spec = rig.get("spec?path=specs/demo.md&session=t");
    assert_eq!((spec["title"].as_str(), spec["requirements"][0]["confirmable"].as_bool()), (Some("Demo"), Some(true)));
    assert_eq!(rig.get("sessions")[0]["proven"], json!({ "done": 0, "total": 1 }));
    rig.ok("POST", &rig.at("spec/confirm?session=t"), json!({ "path": "specs/demo.md", "requirement": "R1" }));
    assert_eq!(rig.get("sessions")[0]["status"], "proven");
}

#[test]
fn a_spec_and_its_plan_wait_for_the_person() {
    let rig = Rig::new();
    let specs = rig.dir.path().join("specs/demo");
    std::fs::create_dir_all(specs.join("mockups")).unwrap();
    std::fs::write(specs.join("mockups/a.html"), "<p>one</p>").unwrap();
    std::fs::write(
        specs.join("spec.md"),
        "# Demo\n\nStatus: Draft\n\n## US1 - Look (P1)\n\nMockup: [Look](mockups/a.html)\n\n- **FR-001**: It MUST show.\n  1. GIVEN it, WHEN opened, THEN it shows\n",
    )
    .unwrap();
    let path = "specs/demo/spec.md";
    let mockup = || rig.get("spec?path=specs/demo/spec.md&session=t")["mockups"][0].clone();
    let answer = |sha: &Value, note: Value| json!({ "path": path, "target": mockup()["target"], "sha256": sha, "note": note });
    let agree = json!({ "path": path });
    let seen = mockup()["sha256"].clone();

    assert_eq!(rig.refused("POST", "spec/agree?session=t", agree.clone()), (409, "not_settled".into()));
    rig.ok("POST", &rig.at("spec/mockup?session=t"), answer(&seen, json!("Bigger.")));
    assert_eq!(mockup()["state"], "asked");

    // Not the page that was looked at.
    std::fs::write(specs.join("mockups/a.html"), "<p>two</p>").unwrap();
    assert_eq!(rig.refused("POST", "spec/mockup?session=t", answer(&seen, Value::Null)), (409, "changed_on_disk".into()));
    rig.ok("POST", &rig.at("spec/mockup?session=t"), answer(&mockup()["sha256"], Value::Null));
    assert_eq!(mockup()["state"], "approved");
    rig.ok("POST", &rig.at("spec/agree?session=t"), agree);
    assert!(std::fs::read_to_string(specs.join("spec.md")).unwrap().contains("Status: Agreed"));

    std::fs::write(specs.join("plan.md"), "## Key decisions\n\n### AD1 - Keep it\n\n- Wrong if: Slow.\n").unwrap();
    let decision = || rig.get("spec?path=specs/demo/spec.md&session=t")["decisions"][0].clone();
    let status = || rig.ok("GET", &rig.at("sessions"), Value::Null)[0]["status"].clone();
    assert_eq!((decision()["state"].as_str(), status().as_str()), (Some("waiting"), Some("waiting")));
    rig.ok("POST", &rig.at("spec/decision?session=t"), json!({ "path": path, "decision": "AD1", "sha256": decision()["sha256"] }));
    assert_eq!((decision()["state"].as_str(), status().as_str()), (Some("approved"), Some("agreed")));

    let ticket = rig.ok("POST", &rig.at("frame?session=t"), Value::Null)["ticket"].as_str().unwrap().to_string();
    let place = Place::new(rig.dir.path(), rig.dir.path()).unwrap();
    assert!(super::html(&place, "specs/demo/mockups/a.html").is_ok());
    assert!(super::html(&place, "specs/demo/spec.md").is_err() && super::html(&place, "specs").is_err());
    let address = rig.get("page-address?session=t&path=specs/demo/mockups/a.html")["url"].as_str().unwrap().to_string();
    assert!(address.ends_with(&format!("/{ticket}/specs/demo/mockups/a.html")), "{address}");
    let page = rig.host.frame(crate::projects::frame::In::Frame, "me", &format!("/{ticket}/specs/demo/mockups/a.html")).unwrap();
    assert!(page.body.starts_with(b"<p>two</p><script>"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_persons_command_is_not_asked_about() {
    tokio::task::spawn_blocking(|| {
        let rig = Rig::new();
        let run = rig.ok("POST", &rig.at("runs?session=t"), json!({ "command": "echo hi; sleep 60" }));
        let until = |key: &str, wanted: &str| {
            for _ in 0..200 {
                if rig.get("runs?session=t")[0][key] == wanted {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            panic!("{}", rig.get("runs?session=t"));
        };
        until("output", "hi");
        rig.ok("POST", &rig.at(&format!("runs/{}/stop", run["id"].as_str().unwrap())), Value::Null);
        until("state", "interrupted");
    })
    .await
    .unwrap();
}
