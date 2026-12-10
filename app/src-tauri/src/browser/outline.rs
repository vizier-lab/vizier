//! What `browser_read` lists: the elements of a page that can be acted on, from Chromium's
//! accessibility tree, out-of-process frames and closed shadow roots included. The list has the
//! shape the page script used to give, so nothing changes for the model.
//!
//! Plain functions over protocol JSON, tested without a browser.

use std::collections::HashMap;

use serde_json::{Value, json};

pub const MAX_ELEMENTS: usize = 400;

const INTERACTIVE: &[&str] = &[
    "button",
    "link",
    "checkbox",
    "radio",
    "tab",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "option",
    "switch",
    "combobox",
    "textbox",
    "searchbox",
    "slider",
    "spinbutton",
    "listbox",
];
const TAKES_TEXT: &[&str] = &["textbox", "searchbox", "combobox", "spinbutton"];

/// What the DOM says about one node, by its backend node id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NodeInfo {
    /// Lower case, `input`.
    pub tag: String,
    pub attributes: HashMap<String, String>,
    /// A `<select>`'s option labels.
    pub options: Vec<String>,
}

impl NodeInfo {
    fn attribute(&self, name: &str) -> &str {
        self.attributes.get(name).map(String::as_str).unwrap_or("")
    }

    /// A password field: the agent never reads or types one.
    pub fn is_password(&self) -> bool {
        if self.tag != "input" {
            return false;
        }
        let autocomplete = self.attribute("autocomplete").to_ascii_lowercase();
        self.attribute("type").eq_ignore_ascii_case("password")
            || autocomplete.contains("current-password")
            || autocomplete.contains("new-password")
    }
}

/// Index a `DOM.getDocument {depth: -1, pierce: true}` tree by backend node id.
pub fn index_dom(root: &Value) -> HashMap<i64, NodeInfo> {
    let mut index = HashMap::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if let Some(id) = node["backendNodeId"].as_i64() {
            let mut info = NodeInfo {
                tag: node["nodeName"].as_str().unwrap_or("").to_ascii_lowercase(),
                ..Default::default()
            };
            if let Some(pairs) = node["attributes"].as_array() {
                for pair in pairs.chunks(2) {
                    if let [name, value] = pair {
                        info.attributes
                            .insert(name.as_str().unwrap_or("").to_ascii_lowercase(), value.as_str().unwrap_or("").to_string());
                    }
                }
            }
            if info.tag == "select" {
                info.options = children(node)
                    .filter(|child| child["nodeName"].as_str().is_some_and(|n| n.eq_ignore_ascii_case("option")))
                    .take(50)
                    .map(|option| clip(&text_of(option), 60))
                    .collect();
            }
            index.insert(id, info);
        }
        stack.extend(children(node));
        for key in ["shadowRoots", "pseudoElements"] {
            if let Some(more) = node[key].as_array() {
                stack.extend(more);
            }
        }
        if node["contentDocument"].is_object() {
            stack.push(&node["contentDocument"]);
        }
    }
    index
}

fn children(node: &Value) -> impl Iterator<Item = &Value> {
    node["children"].as_array().into_iter().flatten()
}

fn text_of(node: &Value) -> String {
    let mut out = String::new();
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if let Some(text) = node["nodeValue"].as_str() {
            out.push_str(text);
        }
        let mut kids: Vec<&Value> = children(node).collect();
        kids.reverse();
        stack.extend(kids);
    }
    out
}

/// Collapse white space and cut to `limit` characters, marking the cut.
pub fn clip(text: &str, limit: usize) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() > limit {
        let cut: String = joined.chars().take(limit.saturating_sub(1)).collect();
        format!("{cut}…")
    } else {
        joined
    }
}

/// One frame's part of a read: the page (`session` is `None`) or an out-of-process frame.
pub struct FrameRead<'a> {
    pub session: Option<String>,
    /// For a frame of another origin, its origin, shown to the agent beside its elements.
    pub origin: Option<String>,
    /// `Accessibility.getFullAXTree`'s `nodes`.
    pub ax: &'a [Value],
    pub dom: &'a HashMap<i64, NodeInfo>,
}

/// Where a ref points.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub session: Option<String>,
    pub backend: i64,
    pub role: String,
    pub tag: String,
    pub password: bool,
}

impl Target {
    pub fn takes_text(&self) -> bool {
        !self.password && (TAKES_TEXT.contains(&self.role.as_str()) || self.tag == "textarea")
    }
}

pub struct Outline {
    pub elements: Vec<Value>,
    pub refs: Vec<(String, Target)>,
    pub next: u64,
    pub truncated: bool,
}

fn property<'a>(node: &'a Value, name: &str) -> Option<&'a Value> {
    node["properties"]
        .as_array()?
        .iter()
        .find(|p| p["name"] == name)
        .map(|p| &p["value"]["value"])
}

fn is_true(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Bool(true))) || value.and_then(Value::as_str) == Some("true")
}

/// The AX nodes under the one for `within` (itself included), in tree order. `None` when no
/// node of this frame is that element.
fn subtree(ax: &[Value], within: i64) -> Option<Vec<&Value>> {
    let by_id: HashMap<&str, &Value> = ax.iter().filter_map(|n| Some((n["nodeId"].as_str()?, n))).collect();
    let root = ax.iter().find(|n| n["backendDOMNodeId"].as_i64() == Some(within))?;
    let mut out = vec![];
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        out.push(node);
        let mut kids: Vec<&Value> = node["childIds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| by_id.get(id.as_str()?).copied())
            .collect();
        kids.reverse();
        stack.extend(kids);
    }
    Some(out)
}

/// The elements of `frames`, numbered `ref_<from>`, `ref_<from + 1>`, …. With `within`, only
/// that element's part of its frame is read.
pub fn outline(frames: &[FrameRead<'_>], from: u64, within: Option<&Target>) -> Outline {
    let mut out = Outline {
        elements: vec![],
        refs: vec![],
        next: from,
        truncated: false,
    };
    for frame in frames {
        let nodes: Vec<&Value> = match within {
            Some(target) if target.session != frame.session => continue,
            Some(target) => match subtree(frame.ax, target.backend) {
                Some(nodes) => nodes,
                None => continue,
            },
            None => frame.ax.iter().collect(),
        };
        for node in nodes {
            if node["ignored"].as_bool() == Some(true) {
                continue;
            }
            let role = node["role"]["value"].as_str().unwrap_or("").to_ascii_lowercase();
            if !INTERACTIVE.contains(&role.as_str()) {
                continue;
            }
            let Some(backend) = node["backendDOMNodeId"].as_i64() else { continue };
            if out.elements.len() >= MAX_ELEMENTS {
                out.truncated = true;
                break;
            }
            let info = frame.dom.get(&backend).cloned().unwrap_or_default();
            let password = info.is_password();
            let reference = format!("ref_{}", out.next);
            out.next += 1;
            let shown_role = if password { "password" } else { role.as_str() };
            let mut entry = json!({
                "ref": reference,
                "role": shown_role,
                "name": clip(node["name"]["value"].as_str().unwrap_or(""), 100),
            });
            if matches!(role.as_str(), "checkbox" | "radio" | "switch" | "menuitemcheckbox" | "menuitemradio") {
                entry["checked"] = json!(is_true(property(node, "checked")));
            } else if !password && (TAKES_TEXT.contains(&role.as_str()) || info.tag == "select" || info.tag == "textarea") {
                entry["value"] = json!(clip(node["value"]["value"].as_str().unwrap_or(""), 200));
            }
            if info.tag == "select" {
                entry["options"] = json!(info.options);
            }
            if is_true(property(node, "required")) {
                entry["required"] = json!(true);
            }
            if is_true(property(node, "disabled")) {
                entry["disabled"] = json!(true);
            }
            if info.tag == "a" {
                entry["href"] = json!(clip(info.attribute("href"), 200));
            }
            if let Some(origin) = &frame.origin {
                entry["frame"] = json!(origin);
            }
            out.elements.push(entry);
            out.refs.push((
                reference,
                Target {
                    session: frame.session.clone(),
                    backend,
                    role,
                    tag: info.tag,
                    password,
                },
            ));
        }
        if out.truncated {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ax(id: &str, role: &str, name: &str, backend: i64, extra: Value) -> Value {
        let mut node = json!({
            "nodeId": id,
            "ignored": false,
            "role": { "type": "role", "value": role },
            "name": { "type": "computedString", "value": name },
            "backendDOMNodeId": backend,
        });
        if let (Some(node), Some(extra)) = (node.as_object_mut(), extra.as_object()) {
            node.extend(extra.clone());
        }
        node
    }

    fn dom() -> Value {
        json!({
            "backendNodeId": 1, "nodeName": "#document", "children": [{
                "backendNodeId": 2, "nodeName": "BODY", "children": [
                    { "backendNodeId": 10, "nodeName": "INPUT", "attributes": ["type", "email", "name", "email"] },
                    { "backendNodeId": 11, "nodeName": "INPUT", "attributes": ["type", "password"] },
                    { "backendNodeId": 12, "nodeName": "INPUT", "attributes": ["autocomplete", "new-password"] },
                    { "backendNodeId": 13, "nodeName": "A", "attributes": ["href", "/fares"] },
                    { "backendNodeId": 14, "nodeName": "SELECT", "children": [
                        { "backendNodeId": 15, "nodeName": "OPTION", "children": [{ "nodeName": "#text", "nodeValue": " Economy " }] },
                        { "backendNodeId": 16, "nodeName": "OPTION", "children": [{ "nodeName": "#text", "nodeValue": "Business" }] }
                    ]},
                    { "backendNodeId": 20, "nodeName": "DIV", "shadowRoots": [{
                        "backendNodeId": 21, "nodeName": "#document-fragment", "children": [
                            { "backendNodeId": 22, "nodeName": "BUTTON" }
                        ]
                    }]}
                ]
            }]
        })
    }

    fn page_ax() -> Vec<Value> {
        vec![
            ax("1", "RootWebArea", "Fares", 1, json!({ "childIds": ["2", "3", "4", "5", "6", "7", "8"] })),
            ax("2", "textbox", "Email", 10, json!({ "value": { "type": "string", "value": "a@b.c" }, "properties": [{ "name": "required", "value": { "type": "boolean", "value": true } }] })),
            ax("3", "textbox", "Password", 11, json!({ "value": { "type": "string", "value": "hunter2" } })),
            ax("4", "textbox", "New password", 12, json!({})),
            ax("5", "link", "Cheapest   fares", 13, json!({})),
            ax("6", "combobox", "Cabin", 14, json!({ "value": { "type": "string", "value": "Economy" } })),
            ax("7", "button", "Search inside a closed shadow root", 22, json!({})),
            ax("8", "generic", "", 20, json!({ "ignored": true })),
        ]
    }

    #[test]
    fn the_outline_lists_what_can_be_acted_on_without_passwords() {
        let index = index_dom(&dom());
        let nodes = page_ax();
        let read = outline(&[FrameRead { session: None, origin: None, ax: &nodes, dom: &index }], 5, None);
        let names: Vec<&str> = read.elements.iter().map(|e| e["ref"].as_str().unwrap()).collect();
        assert_eq!(names, ["ref_5", "ref_6", "ref_7", "ref_8", "ref_9", "ref_10"]);
        assert_eq!(read.next, 11);

        assert_eq!(read.elements[0], json!({ "ref": "ref_5", "role": "textbox", "name": "Email", "value": "a@b.c", "required": true }));
        for password in &read.elements[1..3] {
            assert_eq!(password["role"], "password");
            assert!(password.get("value").is_none(), "a password's value is never read");
        }
        assert!(read.refs[1].1.password && read.refs[2].1.password);
        assert!(!read.refs[1].1.takes_text(), "a password field takes no typing");
        assert_eq!(read.elements[3]["name"], "Cheapest fares");
        assert_eq!(read.elements[3]["href"], "/fares");
        assert_eq!(read.elements[4]["options"], json!(["Economy", "Business"]));
        assert_eq!(read.elements[5]["name"], "Search inside a closed shadow root");
    }

    #[test]
    fn a_frame_of_another_origin_is_read_through_its_session() {
        let page_index = index_dom(&dom());
        let page = page_ax();
        let frame_dom = index_dom(&json!({ "backendNodeId": 3, "nodeName": "INPUT", "attributes": ["id", "f"] }));
        let frame_ax = vec![ax("1", "textbox", "Inner field", 3, json!({}))];
        let read = outline(
            &[
                FrameRead { session: None, origin: None, ax: &page, dom: &page_index },
                FrameRead {
                    session: Some("s-frame".into()),
                    origin: Some("http://localhost:8788".into()),
                    ax: &frame_ax,
                    dom: &frame_dom,
                },
            ],
            1,
            None,
        );
        let last = read.elements.last().unwrap();
        assert_eq!(last["name"], "Inner field");
        assert_eq!(last["frame"], "http://localhost:8788");
        let target = &read.refs.last().unwrap().1;
        assert_eq!((target.session.as_deref(), target.backend), (Some("s-frame"), 3));
        assert!(target.takes_text());
    }

    #[test]
    fn within_reads_one_part_of_the_page() {
        let index = index_dom(&dom());
        let mut nodes = page_ax();
        nodes[0]["childIds"] = json!(["9"]);
        nodes.push(ax("9", "form", "Search", 30, json!({ "childIds": ["5", "7"] })));
        let target = Target {
            session: None,
            backend: 30,
            role: "form".into(),
            tag: "form".into(),
            password: false,
        };
        let read = outline(&[FrameRead { session: None, origin: None, ax: &nodes, dom: &index }], 1, Some(&target));
        let names: Vec<&str> = read.elements.iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Cheapest fares", "Search inside a closed shadow root"]);
    }

    #[test]
    fn a_long_page_is_cut_and_says_so() {
        let index = HashMap::new();
        let nodes: Vec<Value> = (0..MAX_ELEMENTS + 5)
            .map(|i| ax(&i.to_string(), "button", "b", i as i64 + 100, json!({})))
            .collect();
        let read = outline(&[FrameRead { session: None, origin: None, ax: &nodes, dom: &index }], 1, None);
        assert_eq!(read.elements.len(), MAX_ELEMENTS);
        assert!(read.truncated);
    }

    /// A page's trees as Chromium gave them, recorded from `tests/browser-site/` by running each
    /// page in the app's browser: the page, then each frame. A frame in the page's process shares
    /// the page's DOM, as `Tab::trees` reads it.
    struct Recorded {
        frames: Vec<RecordedFrame>,
    }

    struct RecordedFrame {
        session: Option<String>,
        origin: Option<String>,
        ax: Vec<Value>,
        dom: HashMap<i64, NodeInfo>,
    }

    impl Recorded {
        fn load(json: &str) -> Self {
            let raw: Value = serde_json::from_str(json).unwrap();
            let frames = raw["frames"].as_array().unwrap();
            let page_dom = index_dom(&frames[0]["dom"]);
            let origin = |url: &str| url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
            let page_origin = origin(frames[0]["url"].as_str().unwrap());
            Self {
                frames: frames
                    .iter()
                    .map(|frame| {
                        let frame_origin = origin(frame["url"].as_str().unwrap());
                        let dom = if frame["dom"].is_null() { page_dom.clone() } else { index_dom(&frame["dom"]) };
                        RecordedFrame {
                            session: frame["session"].as_str().map(str::to_string),
                            origin: (frame_origin != page_origin).then_some(frame_origin),
                            ax: frame["ax"].as_array().unwrap().clone(),
                            dom,
                        }
                    })
                    .collect(),
            }
        }

        fn read(&self, from: u64) -> Outline {
            let frames: Vec<FrameRead<'_>> = self
                .frames
                .iter()
                .map(|f| FrameRead { session: f.session.clone(), origin: f.origin.clone(), ax: &f.ax, dom: &f.dom })
                .collect();
            outline(&frames, from, None)
        }
    }

    fn named<'a>(read: &'a Outline, name: &str) -> &'a Value {
        read.elements.iter().find(|e| e["name"] == name).unwrap_or_else(|| panic!("no {name} in {:?}", read.elements))
    }

    #[test]
    fn a_recorded_form_lists_its_fields_button_and_link() {
        let read = Recorded::load(include_str!("../../tests/cdp/form.json")).read(1);
        assert_eq!(named(&read, "From")["value"], "Jakarta (CGK)");
        assert_eq!(named(&read, "To")["required"], true);
        assert_eq!(named(&read, "Search")["role"], "button");
        assert_eq!(named(&read, "Results in a new tab")["href"], "results.html");
    }

    #[test]
    fn a_recorded_password_is_flagged_and_never_shown() {
        let read = Recorded::load(include_str!("../../tests/cdp/signin.json")).read(1);
        let field = named(&read, "Password");
        assert_eq!(field["role"], "password");
        assert!(field.get("value").is_none());
        let reference = field["ref"].as_str().unwrap();
        assert!(read.refs.iter().any(|(r, target)| r == reference && target.password && !target.takes_text()));
        assert!(named(&read, "Email").get("value").is_some(), "only the password is hidden");
    }

    #[test]
    fn a_recorded_closed_shadow_root_is_read() {
        let read = Recorded::load(include_str!("../../tests/cdp/shadow.json")).read(1);
        assert_eq!(named(&read, "Destination")["role"], "textbox");
        assert_eq!(named(&read, "Search")["role"], "button");
    }

    #[test]
    fn a_recorded_frame_of_another_origin_says_where_it_is_from() {
        let read = Recorded::load(include_str!("../../tests/cdp/frame.json")).read(1);
        assert_eq!(named(&read, "Passenger name")["frame"], "http://localhost:8788");
    }

    #[test]
    fn refs_are_never_reused_and_a_removed_element_goes_stale() {
        let mut page = Recorded::load(include_str!("../../tests/cdp/form.json"));
        let first = page.read(1);
        let to = named(&first, "To")["ref"].as_str().unwrap().to_string();
        // The field leaves the page before the next read.
        let gone = first.refs.iter().find(|(r, _)| *r == to).unwrap().1.backend;
        page.frames[0].ax.retain(|node| node["backendDOMNodeId"].as_i64() != Some(gone));
        let second = page.read(first.next);
        let before: Vec<&String> = first.refs.iter().map(|(r, _)| r).collect();
        assert!(second.refs.iter().all(|(r, _)| !before.contains(&r)), "numbering goes on from the last read");
        assert!(second.refs.iter().all(|(_, target)| target.backend != gone), "the removed field has no ref");
        assert_eq!(second.elements.len(), first.elements.len() - 1);
    }

    #[test]
    fn clipping_collapses_space_and_marks_the_cut() {
        assert_eq!(clip("  a \n b  ", 10), "a b");
        assert_eq!(clip("abcdefghij", 5), "abcd…");
    }
}
