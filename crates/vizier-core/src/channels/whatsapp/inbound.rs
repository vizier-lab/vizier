//! What a linked account does with a message it receives. A paired number is a whole WhatsApp
//! account, so most of what arrives is not for the agent: everything here is pure, and refuses
//! by default.

use chrono::TimeDelta;

/// A message older than this when it arrives is a backlog (vizier was down, or the account was
/// just paired), not somebody waiting for an answer.
pub const MAX_AGE: TimeDelta = TimeDelta::minutes(10);

/// Who the connection answers (`allowed_numbers`): anyone when the list is empty or holds `*`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    /// Anyone may talk to the agent (`*`, or no list).
    pub anyone: bool,
    /// Otherwise these numbers, digits only.
    pub numbers: Vec<String>,
    /// Whether group chats are read at all.
    pub groups: bool,
}

impl Rules {
    pub fn parse(allowed: &[String], groups: bool) -> Self {
        Self {
            anyone: allowed.iter().all(|entry| entry.trim().is_empty())
                || allowed.iter().any(|entry| entry.trim() == "*"),
            numbers: allowed.iter().filter_map(|entry| digits(entry)).collect(),
            groups,
        }
    }

    fn allows(&self, phone: Option<&str>) -> bool {
        self.anyone || phone.is_some_and(|phone| self.numbers.iter().any(|n| n == phone))
    }
}

/// A phone number as digits with its country code: `+62 812-3456` is `628123456`. `None` for
/// anything that is not one.
pub fn digits(entry: &str) -> Option<String> {
    let entry = entry.trim();
    let entry = entry.strip_prefix('+').unwrap_or(entry);
    if !entry
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '-' | '(' | ')'))
    {
        return None;
    }
    let digits: String = entry.chars().filter(char::is_ascii_digit).collect();
    // E.164: at most 15 digits, and no country code starts with 0.
    ((7..=15).contains(&digits.len()) && !digits.starts_with('0')).then_some(digits)
}

/// The facts about one message that decide what happens to it.
#[derive(Debug, Clone)]
pub struct Facts<'a> {
    pub from_me: bool,
    pub group: bool,
    /// A status update, a broadcast list or a newsletter.
    pub broadcast: bool,
    /// An edit of an earlier message.
    pub edit: bool,
    pub age: TimeDelta,
    /// The sender's phone number, when WhatsApp told us.
    pub phone: Option<&'a str>,
    /// In a group: the message mentions the linked account or replies to one of its messages.
    pub addresses_me: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Somebody is talking to the agent.
    Answer,
    /// Group talk the agent may read but not answer.
    Listen,
    Ignore,
}

pub fn judge(rules: &Rules, facts: &Facts<'_>) -> Verdict {
    if facts.from_me || facts.broadcast || facts.edit || facts.age > MAX_AGE {
        return Verdict::Ignore;
    }
    if (facts.group && !rules.groups) || !rules.allows(facts.phone) {
        return Verdict::Ignore;
    }
    if facts.group && !facts.addresses_me {
        return Verdict::Listen;
    }
    Verdict::Answer
}

/// The built-in command a message is: its whole first word.
pub fn command(text: &str) -> Option<(&str, &str)> {
    let rest = text.trim_start().strip_prefix('/')?;
    let (name, args) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    (!name.is_empty()).then_some((name, args.trim()))
}

/// The text without the `@<number>` that mentioned the linked account.
pub fn strip_mentions(text: &str, own_users: &[String]) -> String {
    own_users
        .iter()
        .fold(text.to_string(), |text, user| {
            text.replace(&format!("@{user}"), "")
        })
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts<'static> {
        Facts {
            from_me: false,
            group: false,
            broadcast: false,
            edit: false,
            age: TimeDelta::seconds(1),
            phone: Some("628111111111"),
            addresses_me: false,
        }
    }

    fn rules(allowed: &[&str], groups: bool) -> Rules {
        let allowed: Vec<String> = allowed.iter().map(|s| s.to_string()).collect();
        Rules::parse(&allowed, groups)
    }

    #[test]
    fn only_listed_numbers_are_answered() {
        let listed = rules(&["+62 811-1111-111"], false);
        assert_eq!(judge(&listed, &facts()), Verdict::Answer);
        let other = Facts { phone: Some("628222222222"), ..facts() };
        assert_eq!(judge(&listed, &other), Verdict::Ignore);
        let unknown = Facts { phone: None, ..facts() };
        assert_eq!(judge(&listed, &unknown), Verdict::Ignore);
        assert_eq!(judge(&rules(&["*"], false), &unknown), Verdict::Answer);
        assert_eq!(judge(&Rules::default(), &facts()), Verdict::Ignore);
    }

    #[test]
    fn no_list_answers_anyone() {
        assert_eq!(judge(&rules(&[], false), &facts()), Verdict::Answer);
        let unknown = Facts { phone: None, ..facts() };
        assert_eq!(judge(&rules(&[], false), &unknown), Verdict::Answer);
    }

    #[test]
    fn own_messages_broadcasts_edits_and_backlogs_are_ignored() {
        let anyone = rules(&["*"], true);
        for ignored in [
            Facts { from_me: true, ..facts() },
            Facts { broadcast: true, ..facts() },
            Facts { edit: true, ..facts() },
            Facts { age: TimeDelta::hours(1), ..facts() },
        ] {
            assert_eq!(judge(&anyone, &ignored), Verdict::Ignore, "{ignored:?}");
        }
    }

    #[test]
    fn a_group_is_off_until_switched_on_and_answered_only_when_addressed() {
        let group = Facts { group: true, ..facts() };
        assert_eq!(judge(&rules(&["*"], false), &group), Verdict::Ignore);
        assert_eq!(judge(&rules(&["*"], true), &group), Verdict::Listen);
        let mentioned = Facts { addresses_me: true, ..group };
        assert_eq!(judge(&rules(&["*"], true), &mentioned), Verdict::Answer);
    }

    #[test]
    fn a_number_is_digits_with_a_country_code() {
        assert_eq!(digits("+1 (555) 123-4567").as_deref(), Some("15551234567"));
        assert_eq!(digits("0812345678"), None);
        assert_eq!(digits("*"), None);
        assert_eq!(digits("abc15551234567"), None);
        assert_eq!(digits("123"), None);
    }

    #[test]
    fn commands_and_mentions() {
        assert_eq!(command("/new"), Some(("new", "")));
        assert_eq!(command("/session abc "), Some(("session", "abc")));
        assert_eq!(command("hello /new"), None);
        assert_eq!(strip_mentions("@628111 hi", &["628111".into()]), "hi");
    }
}
