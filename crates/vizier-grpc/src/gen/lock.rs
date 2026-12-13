//! `field-numbers.lock`: the number of every generated field, so regenerating never renumbers.
//!
//! One line per field, `Message.field number`, or `Message.field number reserved` for a field
//! that was removed: its number (and name) are never handed out again in that message. Enum
//! values are kept the same way under `Wrapper.Enum.value`. Lines are sorted, so a change in the
//! OpenAPI document shows up as a small diff.

use std::collections::{BTreeMap, BTreeSet};

const HEADER: &str = "\
# Field numbers of the generated vizier.v1 proto, kept by the generator in
# crates/vizier-grpc/src/gen. A new field takes the next number of its message; a removed one
# stays here as `reserved` so its number is never reused. Never renumber a line by hand.
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    number: u32,
    reserved: bool,
}

/// The lock file, read, updated by one generation and written back.
#[derive(Debug, Default)]
pub struct FieldNumbers {
    /// scope (a message, or `Wrapper.Enum`) → field name → entry.
    scopes: BTreeMap<String, BTreeMap<String, Entry>>,
    /// Scopes the current generation produced; the others are dropped on write.
    seen: BTreeSet<String>,
}

impl FieldNumbers {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut scopes: BTreeMap<String, BTreeMap<String, Entry>> = BTreeMap::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let (Some(key), Some(number)) = (parts.next(), parts.next()) else {
                return Err(format!("field-numbers.lock line {}: expected `Message.field number`", i + 1));
            };
            let reserved = match parts.next() {
                None => false,
                Some("reserved") => true,
                Some(other) => {
                    return Err(format!("field-numbers.lock line {}: unexpected `{other}`", i + 1));
                }
            };
            let (scope, field) = key
                .rsplit_once('.')
                .ok_or_else(|| format!("field-numbers.lock line {}: `{key}` has no message", i + 1))?;
            let number: u32 = number
                .parse()
                .map_err(|_| format!("field-numbers.lock line {}: `{number}` is not a number", i + 1))?;
            scopes
                .entry(scope.to_string())
                .or_default()
                .insert(field.to_string(), Entry { number, reserved });
        }
        Ok(Self { scopes, seen: BTreeSet::new() })
    }

    /// Numbers for `fields` of `scope`, in the order given: kept ones keep their number, new ones
    /// take the next free number (enum scopes start at 1 as well: 0 is the unspecified value),
    /// and fields no longer present become reserved. Returns the numbers and the reserved
    /// `(name, number)` pairs.
    pub fn assign(&mut self, scope: &str, fields: &[String]) -> (Vec<u32>, Vec<(String, u32)>) {
        self.seen.insert(scope.to_string());
        let entries = self.scopes.entry(scope.to_string()).or_default();
        let mut next = entries.values().map(|e| e.number).max().unwrap_or(0) + 1;
        let present: BTreeSet<&String> = fields.iter().collect();
        let mut numbers = Vec::with_capacity(fields.len());
        for name in fields {
            let entry = entries.entry(name.clone()).or_insert_with(|| {
                let number = next;
                next = skip_reserved_range(next) + 1;
                Entry { number: skip_reserved_range(number), reserved: false }
            });
            entry.reserved = false;
            numbers.push(entry.number);
        }
        let mut reserved = Vec::new();
        for (name, entry) in entries.iter_mut() {
            if !present.contains(name) {
                entry.reserved = true;
                reserved.push((name.clone(), entry.number));
            }
        }
        reserved.sort_by_key(|(_, n)| *n);
        (numbers, reserved)
    }

    pub fn render(&self) -> String {
        let mut out = String::from(HEADER);
        for (scope, entries) in &self.scopes {
            if !self.seen.contains(scope) {
                continue;
            }
            let mut sorted: Vec<_> = entries.iter().collect();
            sorted.sort_by_key(|(name, e)| (e.number, (*name).clone()));
            for (name, e) in sorted {
                out.push_str(&format!("{scope}.{name} {}", e.number));
                if e.reserved {
                    out.push_str(" reserved");
                }
                out.push('\n');
            }
        }
        out
    }
}

/// Protobuf keeps 19000–19999 for itself.
fn skip_reserved_range(n: u32) -> u32 {
    if (19000..=19999).contains(&n) { 20000 } else { n }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn new_fields_take_the_next_number_and_removed_ones_are_reserved() {
        let mut lock = FieldNumbers::default();
        let (n, r) = lock.assign("Foo", &names(&["a", "b"]));
        assert_eq!((n, r), (vec![1, 2], vec![]));
        let text = lock.render();

        let mut lock = FieldNumbers::parse(&text).unwrap();
        let (n, r) = lock.assign("Foo", &names(&["c", "a"]));
        assert_eq!(n, vec![3, 1]);
        assert_eq!(r, vec![("b".to_string(), 2)]);
        let text = lock.render();
        assert!(text.contains("Foo.b 2 reserved"), "{text}");

        // A reserved number is never handed out again, even when nothing else is left.
        let mut lock = FieldNumbers::parse(&text).unwrap();
        let (n, _) = lock.assign("Foo", &names(&["d"]));
        assert_eq!(n, vec![4]);
    }

    #[test]
    fn scopes_no_longer_generated_are_dropped() {
        let mut lock = FieldNumbers::default();
        lock.assign("Gone", &names(&["x"]));
        let mut lock = FieldNumbers::parse(&lock.render()).unwrap();
        lock.assign("Kept", &names(&["y"]));
        let text = lock.render();
        assert!(!text.contains("Gone"));
        assert!(text.contains("Kept.y 1"));
    }
}
