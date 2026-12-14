//! Turning any `SharedState` key or lease name into a NATS KV key and back.
//!
//! KV keys allow `[-/_=.a-zA-Z0-9]`, with `.` separating tokens that may not be empty. The
//! encoding keeps `.` as the separator, so a prefix that ends on a `.` still maps to a server-side
//! `prefix.>` filter, and escapes every other byte outside `[-/_a-zA-Z0-9]` as `=XX`. An empty
//! token, which KV refuses, is written as a lone `=`: a real escape is always three characters,
//! so the two never collide.

const ESCAPE: u8 = b'=';

fn is_plain(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'/')
}

fn encode_token(token: &str, out: &mut String) {
    if token.is_empty() {
        out.push(ESCAPE as char);
        return;
    }
    for b in token.bytes() {
        if is_plain(b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("={b:02X}"));
        }
    }
}

/// The KV key for `key`.
pub(crate) fn encode(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for (i, token) in key.split('.').enumerate() {
        if i > 0 {
            out.push('.');
        }
        encode_token(token, &mut out);
    }
    out
}

/// The key `encoded` was made from; `None` for a key this encoding never writes.
pub(crate) fn decode(encoded: &str) -> Option<String> {
    let mut out = Vec::with_capacity(encoded.len());
    for (i, token) in encoded.split('.').enumerate() {
        if i > 0 {
            out.push(b'.');
        }
        if token == "=" {
            continue;
        }
        let bytes = token.as_bytes();
        let mut j = 0;
        while j < bytes.len() {
            if bytes[j] == ESCAPE {
                let hex = token.get(j + 1..j + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                j += 3;
            } else {
                out.push(bytes[j]);
                j += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// The narrowest server-side filter that holds every key starting with `prefix`: the whole
/// tokens before its last `.`, then `>`. Callers still compare the decoded key with `prefix`,
/// since a prefix can end in the middle of a token.
pub(crate) fn watch_filter(prefix: &str) -> String {
    match prefix.rfind('.') {
        Some(at) => format!("{}.>", encode(&prefix[..at])),
        None => ">".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_key_round_trips_into_a_valid_kv_key() {
        let valid = |k: &str| {
            !k.is_empty()
                && !k.starts_with('.')
                && !k.ends_with('.')
                && k.bytes().all(|b| b.is_ascii_alphanumeric() || b"-/_=.".contains(&b))
                && !k.split('.').any(str::is_empty)
        };
        for key in [
            "", "k", "k/a", "hb.a", "hb.", ".x", "a..b", "node.w-1", "with space", "é~%*>",
            "=", "=3D", "a.=.b", "agent.my.agent",
        ] {
            let encoded = encode(key);
            assert!(valid(&encoded), "{key:?} encoded to the invalid KV key {encoded:?}");
            assert_eq!(decode(&encoded).as_deref(), Some(key), "{key:?} via {encoded:?}");
        }
    }

    #[test]
    fn the_filter_covers_the_prefix() {
        assert_eq!(watch_filter("k/"), ">");
        assert_eq!(watch_filter("hb."), "hb.>");
        assert_eq!(watch_filter("node.w"), "node.>");
        assert_eq!(watch_filter("a b.c"), "a=20b.>");
    }
}
