//! What the agent reads of a window: one line per control, with a ref to act on it by.

use std::collections::{HashMap, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};

use super::platform::{Control, Node, OFF_SCREEN, Reading};
use crate::browser::outline::clip;

pub const MAX_CONTROLS: usize = 400;
pub const MAX_CHARS: usize = 20_000;
/// What is asked of the system; most of it is layout that says nothing.
pub const MAX_READ: usize = 4_000;

/// Text and layout: worth a line only when it says something.
const QUIET: [&str; 8] = ["text", "group", "pane", "image", "custom", "separator", "list", "document"];

/// A control the agent is told about, under its ref.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ref {
    pub reference: String,
    pub control: Control,
    pub password: bool,
    /// No other control of the window has its kind and name.
    pub only_one: bool,
}

/// How often each kind and name occurs in a window, to tell which controls are the only one.
#[derive(Default)]
pub struct Counted<'a>(HashMap<(&'a str, &'a str), usize>);

impl<'a> Counted<'a> {
    /// Of a reading of part of a window nothing is known to be the only one.
    pub fn of(reading: &'a Reading, whole: bool) -> Self {
        let mut counts = HashMap::new();
        if whole && !reading.truncated {
            for node in &reading.nodes {
                *counts.entry((node.control.role.as_str(), node.control.name.as_str())).or_default() += 1;
            }
        }
        Self(counts)
    }

    pub fn only_one(&self, control: &Control) -> bool {
        self.0.get(&(control.role.as_str(), control.name.as_str())) == Some(&1)
    }
}

#[derive(Debug, Default)]
pub struct Outline {
    pub text: String,
    pub refs: Vec<Ref>,
    /// The number the next ref gets.
    pub next: u64,
    pub truncated: bool,
}

pub(super) fn silent(node: &Node) -> bool {
    node.actions.is_empty() && node.control.name.trim().is_empty() && node.value.as_deref().unwrap_or("").trim().is_empty()
        || node.actions.is_empty() && node.control.name.trim().is_empty() && QUIET.contains(&node.control.role.as_str())
}

pub fn describe(node: &Node) -> String {
    let role = if node.password { "password" } else { node.control.role.as_str() };
    let mut line = format!("{role} {:?}", clip(&node.control.name, 200));
    if node.password {
        line.push_str(" [cannot be read or typed]");
        return line;
    }
    if let Some(value) = &node.value
        && *value != node.control.name
    {
        line.push_str(&format!(" = {:?}", clip(value, 500)));
    }
    if !node.states.is_empty() {
        line.push_str(&format!(" [{}]", node.states.join(", ")));
    }
    let actions: Vec<&str> = node.actions.iter().map(|a| a.word()).collect();
    if !actions.is_empty() {
        line.push_str(&format!(" ({})", actions.join(", ")));
    }
    line
}

/// The active cell of a spreadsheet, such as "E26" or "A1:C3", from its name box. Google Sheets
/// draws its cells as a picture, so this is all it says of where typing goes.
pub fn active_cell(nodes: &[Node]) -> Option<String> {
    let one = |part: &str| {
        let row = part.trim_start_matches(|c: char| c.is_ascii_uppercase());
        (1..=3).contains(&(part.len() - row.len()))
            && (1..=7).contains(&row.len())
            && !row.starts_with('0')
            && row.bytes().all(|b| b.is_ascii_digit())
    };
    nodes
        .iter()
        .filter(|n| !n.password && matches!(n.control.role.as_str(), "edit" | "combobox"))
        .filter_map(|n| n.value.as_deref().map(str::trim))
        .find(|v| v.split_once(':').map_or_else(|| one(v), |(from, to)| one(from) && one(to)))
        .map(Into::into)
}

/// Whether two reads of the same thing say the same.
pub fn print(nodes: &[Node]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for node in nodes {
        (&node.control.role, &node.control.name, &node.states).hash(&mut hasher);
        if !node.password {
            node.value.hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// Numbers the controls from `from`. A ref is never reused in a session, so one from an older
/// read can never name a control of a newer one. `whole`: this is all of the window.
pub fn outline(reading: &Reading, from: u64, max_chars: usize, whole: bool) -> Outline {
    let mut out = Outline { next: from, truncated: reading.truncated, ..Default::default() };
    let counted = Counted::of(reading, whole);
    // Indented by the lines above that are shown, not by the program's own nesting.
    let mut open: Vec<u16> = vec![];
    let telling: Vec<&Node> = reading.nodes.iter().filter(|n| !silent(n)).collect();
    // Too many to list: what the person can see comes first.
    let seen = |n: &Node| !n.states.contains(&OFF_SCREEN);
    let only_seen = telling.len() > MAX_CONTROLS && telling.iter().any(|n| seen(n));
    out.truncated |= only_seen;
    for node in telling.into_iter().filter(|n| !only_seen || seen(n)) {
        while open.last().is_some_and(|depth| *depth >= node.depth) {
            open.pop();
        }
        let reference = format!("c{}", out.next);
        let line = format!("{}{reference} {}\n", "  ".repeat(open.len().min(8)), describe(node));
        if out.text.len() + line.len() > max_chars || out.refs.len() >= MAX_CONTROLS {
            out.truncated = true;
            break;
        }
        open.push(node.depth);
        out.next += 1;
        out.text.push_str(&line);
        out.refs.push(Ref {
            reference,
            control: node.control.clone(),
            password: node.password,
            only_one: counted.only_one(&node.control),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::platform::{Do, Handle};

    fn node(id: u64, depth: u16, role: &str, name: &str, value: Option<&str>, actions: &[Do]) -> Node {
        Node {
            control: Control { id, window: Handle::Window(1), role: role.into(), name: name.into() },
            depth,
            value: value.map(Into::into),
            states: vec![],
            actions: actions.to_vec(),
            password: role == "password",
        }
    }

    fn reading(nodes: Vec<Node>) -> Reading {
        Reading { nodes, truncated: false }
    }

    #[test]
    fn a_window_reads_as_lines_with_refs() {
        let nodes = vec![
            node(1, 0, "window", "Budget", None, &[]),
            node(2, 1, "group", "", None, &[]),
            node(3, 2, "button", "View", None, &[Do::Press]),
            node(4, 2, "edit", "Name", Some("Ann"), &[Do::SetText]),
        ];
        let out = outline(&reading(nodes), 7, MAX_CHARS, true);
        assert_eq!(
            out.text,
            "c7 window \"Budget\"\n  c8 button \"View\" (press)\n  c9 edit \"Name\" = \"Ann\" (set_text)\n"
        );
        assert_eq!((out.next, out.refs.len(), out.truncated), (10, 3, false));
    }

    #[test]
    fn the_name_box_says_which_cell_is_active() {
        let cell = |value: &str| {
            active_cell(&[
                node(1, 0, "edit", "Address", Some("docs.google.com/A1"), &[]),
                node(2, 0, "combobox", "Zoom", Some("100%"), &[]),
                node(3, 0, "edit", "", Some(value), &[]),
            ])
        };
        for yes in ["A1", "E26", "XFD1048576", "A1:C3"] {
            assert_eq!(cell(yes).as_deref(), Some(yes));
        }
        for no in ["", "A", "26", "A0", "a1", "ABCD1", "A1:", "Rent 500", "é1"] {
            assert_eq!(cell(no), None, "{no}");
        }
    }

    #[test]
    fn a_password_never_leaves() {
        let secret = node(1, 0, "password", "Password", Some("hunter2"), &[Do::SetText]);
        let out = outline(&reading(vec![secret.clone()]), 1, MAX_CHARS, true);
        assert!(!out.text.contains("hunter2") && !out.text.contains("set_text"), "{}", out.text);
        assert!(out.refs[0].password, "remembered as a password");
        let mut other = secret.clone();
        other.value = Some("changed".into());
        assert_eq!(print(&[other]), print(&[secret]), "nor does it show in what changed");
    }

    #[test]
    fn limits_hold_and_are_said() {
        let many: Vec<Node> = (0..1000).map(|i| node(i, 0, "button", "Go", None, &[Do::Press])).collect();
        let out = outline(&reading(many.clone()), 1, MAX_CHARS, true);
        assert!(out.truncated && out.refs.len() == MAX_CONTROLS);
        let out = outline(&reading(many), 1, 100, true);
        assert!(out.truncated && out.text.len() <= 100);
    }

    #[test]
    fn a_change_shows() {
        let before = node(1, 0, "edit", "Name", Some("a"), &[]);
        let mut after = before.clone();
        after.value = Some("b".into());
        assert_ne!(print(&[before]), print(&[after]));
    }
}
