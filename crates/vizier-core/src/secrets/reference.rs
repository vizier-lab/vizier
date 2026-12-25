//! `${secret:NAME}` and `${global:secret:NAME}`: a secret named inside a connection's settings.
//!
//! The settings keep the reference; the value is filled in only where a connection is used
//! ([`crate::integrations::resolve`]). Any other `${…}` is ordinary text.

use super::validate_name;

/// Whose secret a reference names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    /// The agent the connection belongs to.
    Agent,
    /// The install's own, for global MCP servers.
    Global,
}

impl Scope {
    fn prefix(self) -> &'static str {
        match self {
            Self::Agent => "${secret:",
            Self::Global => "${global:secret:",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SecretRef {
    pub scope: Scope,
    pub name: String,
}

impl std::fmt::Display for SecretRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}}}", self.scope.prefix(), self.name)
    }
}

enum Part<'a> {
    Text(&'a str),
    Ref(SecretRef),
    /// It starts like a reference and isn't one: no closing brace, or a name no secret can have.
    Malformed(&'a str),
}

/// `text` in order. Joining the parts back together gives `text`.
fn parts(text: &str) -> Vec<Part<'_>> {
    let mut out = vec![];
    let mut rest = text;
    while let Some((at, scope)) = [Scope::Agent, Scope::Global]
        .into_iter()
        .filter_map(|scope| Some((rest.find(scope.prefix())?, scope)))
        .min_by_key(|(at, _)| *at)
    {
        if at > 0 {
            out.push(Part::Text(&rest[..at]));
        }
        let from = &rest[at..];
        let named = &from[scope.prefix().len()..];
        let name = named.find('}').map(|end| &named[..end]).filter(|name| validate_name(name).is_ok());
        let length = match name {
            Some(name) => {
                out.push(Part::Ref(SecretRef { scope, name: name.to_string() }));
                scope.prefix().len() + name.len() + 1
            }
            None => {
                out.push(Part::Malformed(&from[..scope.prefix().len()]));
                scope.prefix().len()
            }
        };
        rest = &from[length..];
    }
    if !rest.is_empty() {
        out.push(Part::Text(rest));
    }
    out
}

/// The secrets `text` refers to, in order and with repeats.
pub fn find(text: &str) -> Vec<SecretRef> {
    parts(text)
        .into_iter()
        .filter_map(|part| match part {
            Part::Ref(secret) => Some(secret),
            _ => None,
        })
        .collect()
}

/// Whether `text` holds something that starts like a reference and isn't one.
pub fn malformed(text: &str) -> bool {
    parts(text).iter().any(|part| matches!(part, Part::Malformed(_)))
}

/// `text` with each reference replaced by what `value` gives for it. One pass: a value that
/// itself looks like a reference is used as it is.
pub fn fill<E>(text: &str, mut value: impl FnMut(&SecretRef) -> Result<String, E>) -> Result<String, E> {
    let mut out = String::with_capacity(text.len());
    for part in parts(text) {
        match part {
            Part::Text(text) | Part::Malformed(text) => out.push_str(text),
            Part::Ref(secret) => out.push_str(&value(&secret)?),
        }
    }
    Ok(out)
}

/// What an authorization header puts before its credential.
const SCHEMES: [&str; 3] = ["Bearer", "Basic", "Token"];

/// Whether `text` is only references to the agent's own secrets, at most after an authorization
/// scheme. Anything else typed beside a reference may itself be a secret.
pub fn only_agent_refs(text: &str) -> bool {
    let mut any = false;
    let beside = fill(text, |secret| {
        any = true;
        if secret.scope == Scope::Agent { Ok(String::new()) } else { Err(()) }
    });
    beside.is_ok_and(|beside| {
        let beside = beside.trim();
        any && (beside.is_empty() || SCHEMES.iter().any(|scheme| scheme.eq_ignore_ascii_case(beside)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(name: &str) -> SecretRef {
        SecretRef { scope: Scope::Agent, name: name.into() }
    }

    fn global(name: &str) -> SecretRef {
        SecretRef { scope: Scope::Global, name: name.into() }
    }

    // `webui/app/lib/secretRefs.test.ts` reads the same examples.
    #[test]
    fn secret_refs_are_found_where_they_stand() {
        for (text, found) in [
            ("${secret:LINEAR_TOKEN}", vec![agent("LINEAR_TOKEN")]),
            ("Bearer ${secret:LINEAR_TOKEN}", vec![agent("LINEAR_TOKEN")]),
            ("${global:secret:LINEAR_TOKEN}", vec![global("LINEAR_TOKEN")]),
            ("${secret:a.b-c}:${global:secret:D}", vec![agent("a.b-c"), global("D")]),
            ("${HOME}/x", vec![]),
            ("$secret:X", vec![]),
            ("", vec![]),
        ] {
            assert_eq!(find(text), found, "{text}");
            assert!(!malformed(text), "{text}");
            assert_eq!(fill(text, |s| Ok::<_, ()>(s.to_string())), Ok(text.to_string()));
        }
    }

    #[test]
    fn secret_refs_with_a_bad_name_are_malformed() {
        for text in ["${secret:}", "${secret:a b}", "${secret:X", "x ${global:secret:a/b}", "${secret:${secret:X}}"] {
            assert!(malformed(text), "{text}");
        }
        assert_eq!(find("${secret:} ${secret:OK}"), [agent("OK")]);
    }

    #[test]
    fn secret_refs_are_filled_in_once() {
        let value = |s: &SecretRef| match s.name.as_str() {
            "A" => Ok("${secret:B}".to_string()),
            "B" => Ok("beta".to_string()),
            _ => Err(s.name.clone()),
        };
        assert_eq!(fill("Bearer ${secret:A}, ${secret:B}!", value).unwrap(), "Bearer ${secret:B}, beta!");
        assert_eq!(fill("${secret:B} ${secret:GONE}", value).unwrap_err(), "GONE");
    }

    #[test]
    fn secret_refs_alone_or_after_a_scheme_hold_nothing_typed() {
        for text in ["${secret:X}", " ${secret:X} ", "Bearer ${secret:X}", "basic ${secret:X}", "Token ${secret:X}", "${secret:A}${secret:B}"] {
            assert!(only_agent_refs(text), "{text}");
        }
        for text in ["", "Bearer", "Bearer abc", "user:${secret:X}", "${secret:A}:${secret:B}", "${global:secret:X}", "${secret:X}${secret:}"] {
            assert!(!only_agent_refs(text), "{text}");
        }
    }
}
