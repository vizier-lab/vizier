//! What the app decides by itself, whatever the agent or the island's page says: which steps
//! are asked about first, and which keys are never sent.

use serde::{Deserialize, Serialize};

use super::platform::{Do, Key};

/// What a step does beyond the window, as the agent must state with every one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    None,
    Sends,
    Deletes,
}

/// Names of controls that send something to others or pay.
const SENDS: &[&str] = &[
    "send", "submit", "post", "publish", "share", "tweet", "reply", "forward", "pay", "buy", "purchase", "place order", "order now",
    "checkout", "transfer", "donate", "subscribe", "confirm", "invite", "upload",
    // Indonesian
    "kirim", "kirimkan", "ajukan", "terbitkan", "bagikan", "posting", "balas", "teruskan", "bayar", "beli", "pesan",
    "konfirmasi", "undang", "unggah", "langganan",
];

/// Names of controls that delete, discard or overwrite.
const DELETES: &[&str] = &[
    "delete", "remove", "erase", "discard", "trash", "clear", "reset", "uninstall", "wipe", "destroy",
    "overwrite", "replace all", "revoke", "unsubscribe", "terminate", "deactivate", "purge", "empty", "del",
    "don't save", "dont save",
    // Indonesian
    "hapus", "buang", "bersihkan", "kosongkan", "timpa", "copot", "cabut", "nonaktifkan", "jangan simpan",
];

fn words(name: &str) -> String {
    let spaced: String = name
        .to_lowercase()
        .replace('\u{2019}', "'")
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' })
        .collect();
    format!(" {} ", spaced.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// What a control's own name says it does.
pub fn named_effect(name: &str) -> Effect {
    let name = words(name);
    let has = |list: &[&str]| list.iter().any(|word| name.contains(&format!(" {word} ")));
    if has(DELETES) {
        Effect::Deletes
    } else if has(SENDS) {
        Effect::Sends
    } else {
        Effect::None
    }
}

/// What the person is asked before a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Asked {
    Sends,
    Deletes,
    /// The control has no name, so nothing says what it does.
    Unknown,
}

fn asked(effect: Effect) -> Option<Asked> {
    match effect {
        Effect::None => None,
        Effect::Sends => Some(Asked::Sends),
        Effect::Deletes => Some(Asked::Deletes),
    }
}

/// Two checks that know nothing of each other: what the agent states and what the control is
/// called. Either is enough. Filling in, unfolding and scrolling only count when stated.
pub fn before_acting(stated: Effect, action: Do, name: &str) -> Option<Asked> {
    asked(stated).or_else(|| match action {
        Do::Press | Do::Select | Do::Toggle if words(name).trim().is_empty() => Some(Asked::Unknown),
        Do::Press | Do::Select | Do::Toggle => asked(named_effect(name)),
        Do::SetText | Do::Expand | Do::Collapse | Do::ScrollTo => None,
    })
}

/// What the agent asks for, by the tool's own word or another one that means the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Do(Do),
    /// Make it on or off, which is nothing when it already is.
    Turn(bool),
    Type,
    Keys,
}

pub fn what(word: &str) -> Result<What, String> {
    Ok(match word.trim().to_lowercase().as_str() {
        "press" | "click" | "activate" | "tap" | "open" => What::Do(Do::Press),
        "select" | "choose" | "pick" => What::Do(Do::Select),
        "set_text" | "fill" | "write" | "enter_text" => What::Do(Do::SetText),
        "toggle" | "switch" => What::Do(Do::Toggle),
        "check" => What::Turn(true),
        "uncheck" => What::Turn(false),
        "expand" => What::Do(Do::Expand),
        "collapse" => What::Do(Do::Collapse),
        "scroll_to" => What::Do(Do::ScrollTo),
        "type" => What::Type,
        "keys" => What::Keys,
        other => {
            return Err(format!(
                "{other:?} is not something to do; use press, set_text, toggle, check, uncheck, select, expand, collapse, scroll_to, type or keys"
            ));
        }
    })
}

/// One combination, or several to press one after another.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Keys {
    One(String),
    Several(Vec<String>),
}

/// Most combinations in one go.
pub const MAX_KEYS: usize = 30;

impl Keys {
    pub fn combos(&self) -> Result<Vec<Combo>, String> {
        let list = match self {
            Keys::One(keys) => std::slice::from_ref(keys),
            Keys::Several(list) => list,
        };
        if list.is_empty() || list.len() > MAX_KEYS {
            return Err(format!("keys takes 1 to {MAX_KEYS} combinations"));
        }
        list.iter().map(|keys| combo(keys)).collect()
    }

    /// As the person reads them.
    pub fn text(&self) -> String {
        match self {
            Keys::One(keys) => keys.clone(),
            Keys::Several(list) => list.join(", "),
        }
    }
}

/// A combination such as `Ctrl+Shift+T`: the keys to hold, then the one to press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Combo {
    pub hold: Vec<Key>,
    pub press: Key,
}

pub fn combo(text: &str) -> Result<Combo, String> {
    let text = text.trim();
    let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
    // `Ctrl++` presses the plus itself.
    if text.ends_with('+') {
        parts.retain(|p| !p.is_empty());
        parts.push("+");
    }
    let last = parts.pop().filter(|p| !p.is_empty()).ok_or("no key was named")?;
    let hold = parts
        .iter()
        .map(|p| match p.to_lowercase().as_str() {
            "ctrl" | "control" => Ok(Key::Ctrl),
            "alt" | "option" => Ok(Key::Alt),
            "shift" => Ok(Key::Shift),
            "cmd" | "command" | "meta" | "win" | "super" => Ok(Key::Meta),
            other => Err(format!("{other} is not a key to hold")),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let press = match last.to_lowercase().as_str() {
        "enter" | "return" => Key::Enter,
        "esc" | "escape" => Key::Escape,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "space" => Key::Space,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        name => match name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
            Some(n) if (1..=12).contains(&n) => Key::Function(n),
            _ => {
                let mut chars = name.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => Key::Char(c),
                    _ => return Err(format!("{last} is not a key")),
                }
            }
        },
    };
    Ok(Combo { hold, press })
}

/// Combinations the system itself takes, which would leave the shared window.
pub fn leaves_the_window(combo: &Combo, mac: bool) -> bool {
    let held = |key: Key| combo.hold.contains(&key);
    if mac {
        return held(Key::Meta) && matches!(combo.press, Key::Tab | Key::Space | Key::Char('`'))
            || held(Key::Ctrl) && matches!(combo.press, Key::Up | Key::Down | Key::Left | Key::Right)
            || held(Key::Meta) && held(Key::Alt) && combo.press == Key::Escape
            || held(Key::Meta) && held(Key::Ctrl) && combo.press == Key::Char('q');
    }
    held(Key::Meta)
        || held(Key::Alt) && matches!(combo.press, Key::Tab | Key::Escape | Key::Space)
        || held(Key::Ctrl) && combo.press == Key::Escape
        || held(Key::Ctrl) && held(Key::Alt) && matches!(combo.press, Key::Delete | Key::Function(_))
}

/// A key has no name that says what it does, so these are asked about unless the agent says why
/// they are harmless here.
pub fn before_keys(stated: Effect, combo: &Combo, harmless: bool, mac: bool) -> Option<Asked> {
    asked(stated).or_else(|| {
        let closes = combo.hold.contains(&Key::Alt) && combo.press == Key::Function(4)
            || mac && combo.hold.contains(&Key::Meta) && matches!(combo.press, Key::Char('q' | 'w'));
        match combo.press {
            _ if closes => Some(Asked::Deletes),
            _ if harmless => None,
            Key::Enter => Some(Asked::Sends),
            Key::Delete => Some(Asked::Deletes),
            Key::Backspace if !combo.hold.is_empty() => Some(Asked::Deletes),
            _ => None,
        }
    })
}

/// Enter and Space press the control that has the keyboard, so its name counts as for a click.
/// In a field they are only typed.
pub fn before_keys_on(stated: Effect, combo: &Combo, role: &str, name: &str) -> Option<Asked> {
    let presses = matches!(combo.press, Key::Enter | Key::Space) && !matches!(role, "edit" | "combobox" | "document" | "cell");
    presses.then(|| before_acting(stated, Do::Press, name)).flatten()
}

/// The most serious question of all the keys: the person answers once for the sequence. `on`: the
/// kind and name of the control they are for.
pub fn before_sequence(stated: Effect, combos: &[Combo], harmless: bool, mac: bool, on: Option<(&str, &str)>) -> Option<Asked> {
    let all = combos.iter().flat_map(|combo| {
        let named = on.and_then(|(role, name)| before_keys_on(stated, combo, role, name));
        [before_keys(stated, combo, harmless, mac), named]
    });
    all.flatten().max_by_key(|asked| match asked {
        Asked::Unknown => 0,
        Asked::Sends => 1,
        Asked::Deletes => 2,
    })
}

/// Typing a line break presses Enter.
pub fn before_typing(stated: Effect, text: &str, harmless: bool) -> Option<Asked> {
    asked(stated).or_else(|| (text.contains(['\n', '\r']) && !harmless).then_some(Asked::Sends))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_sends_or_deletes_is_noticed_in_both_languages() {
        for name in ["Send", "Send message (Ctrl+Enter)", "Reply all", "Kirim", "Bayar sekarang", "Place order"] {
            assert_eq!(named_effect(name), Effect::Sends, "{name}");
        }
        for name in ["Delete", "delete-rows", "Move to Trash", "Don\u{2019}t save", "Hapus semua", "Remove…"] {
            assert_eq!(named_effect(name), Effect::Deletes, "{name}");
        }
        for name in ["View", "Freeze top row", "Sender", "Postcode", "Deleted items view", "Shipping"] {
            assert_eq!(named_effect(name), Effect::None, "{name}");
        }
    }

    #[test]
    fn either_check_is_enough_to_ask() {
        assert_eq!(before_acting(Effect::Deletes, Do::Press, "OK"), Some(Asked::Deletes));
        assert_eq!(before_acting(Effect::None, Do::Press, "Delete"), Some(Asked::Deletes));
        assert_eq!(before_acting(Effect::Sends, Do::SetText, "Name"), Some(Asked::Sends));
        assert_eq!(before_acting(Effect::None, Do::SetText, "Reason to delete"), None);
        assert_eq!(before_acting(Effect::None, Do::Press, " … "), Some(Asked::Unknown));
        assert_eq!(before_acting(Effect::None, Do::Press, "View"), None);
    }

    #[test]
    fn combinations_are_read() {
        let keys = |t: &str| combo(t).unwrap();
        assert_eq!(keys("Ctrl+Shift+t"), Combo { hold: vec![Key::Ctrl, Key::Shift], press: Key::Char('t') });
        assert_eq!(keys("F5").press, Key::Function(5));
        assert_eq!(keys("f").press, Key::Char('f'));
        assert_eq!(keys("Ctrl++"), Combo { hold: vec![Key::Ctrl], press: Key::Char('+') });
        for bad in ["", "a+b", "F13", "hello"] {
            assert!(combo(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn other_words_mean_the_same() {
        for (word, means) in [
            ("click", What::Do(Do::Press)),
            ("Tap", What::Do(Do::Press)),
            ("open", What::Do(Do::Press)),
            ("choose", What::Do(Do::Select)),
            ("fill", What::Do(Do::SetText)),
            ("switch", What::Do(Do::Toggle)),
            ("check", What::Turn(true)),
            ("uncheck", What::Turn(false)),
            ("scroll_to", What::Do(Do::ScrollTo)),
            ("keys", What::Keys),
        ] {
            assert_eq!(what(word), Ok(means), "{word}");
        }
        assert!(what("explode").unwrap_err().contains("set_text"), "the names are listed");
    }

    #[test]
    fn a_sequence_is_read_whole_and_asks_its_most_serious_question() {
        let keys = |list: &[&str]| Keys::Several(list.iter().map(|k| k.to_string()).collect());
        assert_eq!(Keys::One("Ctrl+s".into()).combos().unwrap().len(), 1);
        assert_eq!(keys(&["Tab", "Tab", "Enter"]).combos().unwrap().len(), 3);
        for bad in [keys(&[]), keys(&["Tab"; MAX_KEYS + 1]), keys(&["Tab", "hello"])] {
            assert!(bad.combos().is_err());
        }
        let ask = |list: &[&str], on| before_sequence(Effect::None, &keys(list).combos().unwrap(), false, false, on);
        assert_eq!(ask(&["Tab", "Down"], None), None);
        assert_eq!(ask(&["Enter", "Tab"], None), Some(Asked::Sends));
        assert_eq!(ask(&["Enter", "Delete", "Tab"], None), Some(Asked::Deletes));
        assert_eq!(ask(&["Space"], Some(("button", "Delete rows"))), Some(Asked::Deletes));
    }

    #[test]
    fn the_systems_own_combinations_are_never_sent() {
        for (text, mac) in [("Alt+Tab", false), ("Win+r", false), ("Ctrl+Alt+Delete", false), ("Ctrl+Esc", false), ("Cmd+Tab", true), ("Cmd+Space", true)] {
            assert!(leaves_the_window(&combo(text).unwrap(), mac), "{text}");
        }
        assert!(!leaves_the_window(&combo("Ctrl+s").unwrap(), false));
        assert!(!leaves_the_window(&combo("Cmd+s").unwrap(), true));
    }

    #[test]
    fn enter_and_delete_are_asked_about_unless_explained() {
        let ask = |text: &str, harmless| before_keys(Effect::None, &combo(text).unwrap(), harmless, false);
        assert_eq!(ask("Enter", false), Some(Asked::Sends));
        assert_eq!(ask("Ctrl+Enter", false), Some(Asked::Sends));
        assert_eq!(ask("Delete", false), Some(Asked::Deletes));
        assert_eq!(ask("Enter", true), None);
        assert_eq!(ask("Alt+F4", true), Some(Asked::Deletes), "closing is asked about anyway");
        assert_eq!(ask("Ctrl+c", false), None);
        assert_eq!(before_typing(Effect::None, "one\ntwo", false), Some(Asked::Sends));
        assert_eq!(before_typing(Effect::None, "one", false), None);
    }
}
