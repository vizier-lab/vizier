//! Finding a control by the name the agent gives it. It never guesses: exactly one, or none.

use super::platform::{Do, Node, OFF_SCREEN};

/// Most controls named when several fit, and when none does.
pub const MAX_CANDIDATES: usize = 10;
const MAX_SIMILAR: usize = 5;

#[derive(Debug, Clone, Copy, Default)]
pub struct Wanted<'a> {
    pub name: &'a str,
    /// Its role, as `computer_look` writes it.
    pub kind: Option<&'a str>,
    /// The name of a window, dialog or group around it.
    pub within: Option<&'a str>,
    pub action: Option<Do>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Found<'a> {
    One(&'a Node),
    Several(Vec<&'a Node>),
    /// None has the name; these have a similar one.
    Nothing(Vec<&'a Node>),
}

/// A name without what people leave out: case, extra spaces, and the marks at its end.
fn plain(name: &str) -> String {
    let name = name.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    name.trim_end_matches(|c: char| c == '…' || c == ':' || c == '*' || c == '.' || c.is_whitespace()).to_owned()
}

pub fn find<'a>(nodes: &'a [Node], wanted: Wanted) -> Found<'a> {
    let name = plain(wanted.name);
    let within = wanted.within.map(plain);
    let mut around: Vec<(u16, bool)> = vec![];
    let mut fit: Vec<&Node> = vec![];
    for node in nodes {
        around.retain(|(depth, _)| *depth < node.depth);
        let own = plain(&node.control.name);
        let inside = within.is_none() || around.iter().any(|(_, named)| *named);
        around.push((node.depth, within.as_ref() == Some(&own)));
        if inside && own == name && !name.is_empty() && wanted.kind.is_none_or(|k| is_kind(node, k)) {
            fit.push(node);
        }
    }
    // The text inside a button, and a double that is scrolled away, are not what is meant.
    let mut narrow = |keep: &dyn Fn(&Node) -> bool| {
        if fit.iter().any(|n| keep(n)) {
            fit.retain(|n| keep(n));
        }
    };
    if let Some(action) = wanted.action {
        narrow(&|n| n.actions.contains(&action));
    }
    narrow(&|n| !n.states.contains(&OFF_SCREEN));
    match fit.len() {
        0 => Found::Nothing(similar(nodes, &name)),
        1 => Found::One(fit[0]),
        _ => Found::Several(fit),
    }
}

fn is_kind(node: &Node, kind: &str) -> bool {
    node.control.role.eq_ignore_ascii_case(kind.trim())
}

fn similar<'a>(nodes: &'a [Node], name: &str) -> Vec<&'a Node> {
    let words: Vec<&str> = name.split(' ').filter(|w| w.chars().count() > 2).collect();
    let mut scored: Vec<(usize, usize, &Node)> = nodes
        .iter()
        .filter_map(|node| {
            let own = plain(&node.control.name);
            if own.is_empty() || name.is_empty() {
                return None;
            }
            let shared = words.iter().filter(|w| own.split(' ').any(|o| o == **w)).count();
            let start = own.chars().zip(name.chars()).take_while(|(a, b)| a == b).count();
            let score = match () {
                _ if own == name => 100,
                _ if own.contains(name) || own.chars().count() > 2 && name.contains(&own) => 50 + start,
                _ if shared > 0 => 20 * shared + start,
                _ if start >= 3 => start,
                _ => return None,
            };
            // Of two as good, the one closer in length.
            Some((score + usize::from(!node.actions.is_empty()), own.len().abs_diff(name.len()), node))
        })
        .collect();
    scored.sort_by_key(|(score, off, _)| (std::cmp::Reverse(*score), *off));
    scored.into_iter().take(MAX_SIMILAR).map(|(_, _, node)| node).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::platform::{Control, Handle};

    fn node(id: u64, depth: u16, role: &str, name: &str, actions: &[Do]) -> Node {
        Node {
            control: Control { id, window: Handle::Window(1), role: role.into(), name: name.into() },
            depth,
            value: None,
            states: vec![],
            actions: actions.to_vec(),
            password: false,
        }
    }

    fn named(name: &str) -> Wanted<'_> {
        Wanted { name, action: Some(Do::Press), ..Default::default() }
    }

    fn id(found: Found) -> u64 {
        match found {
            Found::One(node) => node.control.id,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_whole_name_fits_whatever_its_case_and_end() {
        let nodes = [node(1, 1, "button", "Save  As…", &[Do::Press]), node(2, 1, "button", "Save", &[Do::Press])];
        for name in ["save", " Save ", "Save...", "SAVE:", "Save *"] {
            assert_eq!(id(find(&nodes, named(name))), 2, "{name}");
        }
        assert_eq!(id(find(&nodes, named("save as"))), 1);
        assert_eq!(find(&nodes, named("Sav")), Found::Nothing(vec![&nodes[1], &nodes[0]]), "part of a name is not the name");
        assert_eq!(find(&nodes, named("…")), Found::Nothing(vec![]));
    }

    #[test]
    fn kind_and_place_narrow() {
        let nodes = [
            node(1, 0, "window", "Budget", &[]),
            node(2, 1, "button", "OK", &[Do::Press]),
            node(3, 1, "window", "Options", &[]),
            node(4, 2, "group", "", &[]),
            node(5, 3, "button", "OK", &[Do::Press]),
            node(6, 3, "menuitem", "OK", &[Do::Press]),
            node(7, 1, "button", "Close", &[Do::Press]),
        ];
        assert_eq!(find(&nodes, named("OK")), Found::Several(vec![&nodes[1], &nodes[4], &nodes[5]]));
        let inside = Wanted { within: Some("options"), kind: Some("Button"), ..named("OK") };
        assert_eq!(id(find(&nodes, inside)), 5);
        let gone = Wanted { within: Some("Options"), ..named("Close") };
        assert!(matches!(find(&nodes, gone), Found::Nothing(_)), "it is beside the dialog, not in it");
    }

    #[test]
    fn a_label_and_a_double_out_of_view_do_not_count() {
        let mut away = node(3, 1, "button", "Next", &[Do::Press]);
        away.states = vec![OFF_SCREEN];
        let nodes = [node(1, 1, "button", "Next", &[Do::Press]), node(2, 2, "text", "Next", &[]), away];
        assert_eq!(id(find(&nodes, named("Next"))), 1);
        assert_eq!(id(find(&nodes[2..], named("Next"))), 3, "the only one, though out of view");
    }

    #[test]
    fn a_name_nothing_has_gives_a_few_similar_ones() {
        let nodes: Vec<Node> = ["Save", "Save as", "Open", "Print", "Saved searches", "Save all", "Save copy", "Savings"]
            .iter()
            .enumerate()
            .map(|(i, name)| node(i as u64, 1, "button", name, &[Do::Press]))
            .collect();
        let Found::Nothing(similar) = find(&nodes, named("Savee")) else { panic!() };
        assert_eq!(similar[0].control.name, "Save");
        assert_eq!(similar.len(), MAX_SIMILAR);
        assert!(similar.iter().all(|n| n.control.name.starts_with("Sav")));
    }
}
