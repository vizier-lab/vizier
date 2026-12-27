//! What differs between two readings of a window, told the way [`outline`] tells a window, so the
//! agent can go on without looking again.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use super::{
    outline::{self, Counted, Ref},
    platform::{Node, Reading},
};
use crate::browser::outline::clip;

pub const MAX_LINES: usize = 60;
pub const MAX_CHARS: usize = 4_000;
/// Comparing in order costs the product of both lengths; above this, order is ignored.
const MAX_CELLS: usize = 4_000_000;

#[derive(Debug, Default)]
pub struct Changes {
    /// One line for each control: `+` new, `~` changed, `-` gone. Empty when nothing changed.
    pub text: String,
    pub refs: Vec<Ref>,
    /// The number the next ref gets.
    pub next: u64,
}

/// What a control says. Never its id: a system may give the same control a new one each time.
fn says(node: &Node) -> u64 {
    let mut hasher = DefaultHasher::new();
    (node.depth, outline::describe(node)).hash(&mut hasher);
    if !node.password {
        // Longer than what is shown of it.
        (&node.control.name, &node.value).hash(&mut hasher);
    }
    hasher.finish()
}

fn telling(reading: &Reading) -> Vec<(&Node, u64)> {
    reading.nodes.iter().filter(|n| !outline::silent(n)).map(|n| (n, says(n))).collect()
}

pub fn equal(a: &Reading, b: &Reading) -> bool {
    let says = |r: &Reading| telling(r).into_iter().map(|(_, says)| says).collect::<Vec<_>>();
    says(a) == says(b)
}

/// The places where the two differ: what was there, and what is there now.
type Hunk = (Vec<usize>, Vec<usize>);

fn hunks(before: &[u64], after: &[u64]) -> Vec<Hunk> {
    let start = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let end = before[start..].iter().rev().zip(after[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (a, b) = (&before[start..before.len() - end], &after[start..after.len() - end]);
    if a.is_empty() && b.is_empty() {
        return vec![];
    }
    if a.len().saturating_mul(b.len()) > MAX_CELLS {
        return vec![unordered(a, b, start)];
    }
    // The longest common sequence, counted from the end so it can be walked from the start.
    let width = b.len() + 1;
    let mut longest = vec![0u16; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            longest[i * width + j] = if a[i] == b[j] {
                longest[(i + 1) * width + j + 1] + 1
            } else {
                longest[(i + 1) * width + j].max(longest[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = vec![];
    let mut hunk: Hunk = Default::default();
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            if !(hunk.0.is_empty() && hunk.1.is_empty()) {
                out.push(std::mem::take(&mut hunk));
            }
            (i, j) = (i + 1, j + 1);
        } else if j == b.len() || i < a.len() && longest[(i + 1) * width + j] >= longest[i * width + j + 1] {
            hunk.0.push(start + i);
            i += 1;
        } else {
            hunk.1.push(start + j);
            j += 1;
        }
    }
    if !(hunk.0.is_empty() && hunk.1.is_empty()) {
        out.push(hunk);
    }
    out
}

fn unordered(a: &[u64], b: &[u64], start: usize) -> Hunk {
    let left = |of: &[u64], other: &[u64]| {
        let mut counts: HashMap<u64, usize> = HashMap::new();
        for says in other {
            *counts.entry(*says).or_default() += 1;
        }
        let mut out = vec![];
        for (i, says) in of.iter().enumerate() {
            match counts.get_mut(says) {
                Some(n) if *n > 0 => *n -= 1,
                _ => out.push(start + i),
            }
        }
        out
    };
    (left(a, b), left(b, a))
}

/// What a changed control was before, or `None` when only its place in the window differs.
fn was(before: &Node, after: &Node) -> Option<String> {
    let mut parts = vec![];
    if before.value != after.value {
        parts.push(format!("{:?}", clip(before.value.as_deref().unwrap_or_default(), 100)));
    }
    if before.states != after.states {
        parts.push(format!("[{}]", before.states.join(", ")));
    }
    if parts.is_empty() {
        return (before.actions != after.actions).then(String::new);
    }
    Some(format!(" (was {})", parts.join(" ")))
}

/// Compares two whole readings of one window and numbers what is new or changed from `from`.
pub fn changes(before: &Reading, after: &Reading, from: u64) -> Changes {
    let (old, new) = (telling(before), telling(after));
    let says = |nodes: &[(&Node, u64)]| nodes.iter().map(|(_, says)| *says).collect::<Vec<_>>();
    let counted = Counted::of(after, true);
    let mut here = vec![];
    let mut gone = vec![];
    for (removed, added) in hunks(&says(&old), &says(&new)) {
        let mut removed: Vec<&Node> = removed.into_iter().map(|i| old[i].0).collect();
        for j in added {
            let node = new[j].0;
            let same = removed.iter().position(|n| {
                n.control.role == node.control.role && n.control.name == node.control.name && n.password == node.password
            });
            match same {
                Some(i) => here.extend(was(removed.remove(i), node).map(|was| ('~', node, was))),
                None => here.push(('+', node, String::new())),
            }
        }
        gone.extend(removed);
    }

    let mut out = Changes { next: from, ..Default::default() };
    let total = here.len() + gone.len();
    let mut lines = 0;
    // What is there now comes first, since what is gone cannot be acted on.
    for (sign, node, was) in here {
        let reference = format!("c{}", out.next);
        let line = format!("{sign} {reference} {}{was}\n", outline::describe(node));
        if lines == MAX_LINES || out.text.len() + line.len() > MAX_CHARS {
            break;
        }
        out.text.push_str(&line);
        out.next += 1;
        lines += 1;
        out.refs.push(Ref {
            reference,
            control: node.control.clone(),
            password: node.password,
            only_one: counted.only_one(&node.control),
        });
    }
    if out.refs.len() == lines {
        for node in gone {
            let line = format!("- {}\n", outline::describe(node));
            if lines == MAX_LINES || out.text.len() + line.len() > MAX_CHARS {
                break;
            }
            out.text.push_str(&line);
            lines += 1;
        }
    }
    if lines < total {
        out.text.push_str(&format!("… and {} more; look again to see them\n", total - lines));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::platform::{Control, Do, Handle};

    fn node(id: u64, role: &str, name: &str, value: Option<&str>) -> Node {
        Node {
            control: Control { id, window: Handle::Window(1), role: role.into(), name: name.into() },
            depth: 1,
            value: value.map(Into::into),
            states: vec![],
            actions: vec![Do::Press],
            password: role == "password",
        }
    }

    fn reading(nodes: Vec<Node>) -> Reading {
        Reading { nodes, truncated: false }
    }

    #[test]
    fn what_is_new_changed_and_gone_is_told() {
        let before = reading(vec![
            node(1, "edit", "Quantity", Some("1")),
            node(2, "button", "Save", None),
            node(3, "text", "Unsaved", None),
        ]);
        // New ids throughout, as macOS gives them.
        let after = reading(vec![
            node(11, "edit", "Quantity", Some("3")),
            node(12, "button", "Save", None),
            node(13, "text", "Saved", None),
        ]);
        let out = changes(&before, &after, 41);
        assert_eq!(
            out.text,
            "~ c41 edit \"Quantity\" = \"3\" (press) (was \"1\")\n+ c42 text \"Saved\" (press)\n- text \"Unsaved\" (press)\n"
        );
        let refs: Vec<_> = out.refs.iter().map(|r| (r.reference.as_str(), r.control.id, r.only_one)).collect();
        assert_eq!(refs, [("c41", 11, true), ("c42", 13, true)]);
        assert_eq!(out.next, 43);
    }

    #[test]
    fn new_ids_alone_are_no_change() {
        let before = reading(vec![node(1, "button", "Save", None), node(2, "button", "Save", None)]);
        let after = reading(vec![node(8, "button", "Save", None), node(9, "button", "Save", None)]);
        assert!(equal(&before, &after) && changes(&before, &after, 1).text.is_empty());
    }

    #[test]
    fn a_state_shows_what_it_was_and_a_longer_text_counts() {
        let mut off = node(1, "checkbox", "Bold", None);
        off.states = vec!["off"];
        let mut on = off.clone();
        on.states = vec!["on"];
        assert_eq!(changes(&reading(vec![off]), &reading(vec![on]), 1).text, "~ c1 checkbox \"Bold\" [on] (press) (was [off])\n");
        let long = |end: &str| reading(vec![node(1, "edit", "Note", Some(&format!("{}{end}", "x".repeat(900))))]);
        assert!(changes(&long("a"), &long("b"), 1).text.starts_with("~ c1"));
    }

    #[test]
    fn a_password_never_shows() {
        let secret = |value: &str| reading(vec![node(1, "password", "Password", Some(value))]);
        assert!(changes(&secret("hunter2"), &secret("hunter3"), 1).text.is_empty());
        let out = changes(&reading(vec![]), &secret("hunter2"), 1);
        assert!(!out.text.contains("hunter2") && out.refs[0].password, "{}", out.text);
    }

    #[test]
    fn limits_hold_and_are_said() {
        let many = |name: &str, n: u64| reading((0..n).map(|i| node(i, "button", &format!("{name} {i}"), None)).collect());
        let out = changes(&reading(vec![]), &many("Go", 100), 1);
        assert_eq!((out.refs.len(), out.text.lines().count()), (MAX_LINES, MAX_LINES + 1));
        assert!(out.text.ends_with("… and 40 more; look again to see them\n"));
        let out = changes(&reading(vec![]), &many(&"long ".repeat(30), 100), 1);
        assert!(out.text.len() <= MAX_CHARS + 60 && out.refs.len() < MAX_LINES);
        // Many gone do not hide what came.
        let out = changes(&many("Old", 100), &many("New", 3), 1);
        assert!(out.refs.len() == 3 && out.text.starts_with("+ c1"));
    }

    #[test]
    fn large_windows_are_compared_quickly() {
        let many = |from: u64| reading((from..from + 4000).map(|i| node(i, "text", &format!("Row {i}"), None)).collect());
        let start = std::time::Instant::now();
        let out = changes(&many(0), &many(10), 1);
        assert_eq!((out.refs.len(), out.text.matches("- text").count()), (10, 10));
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }
}
