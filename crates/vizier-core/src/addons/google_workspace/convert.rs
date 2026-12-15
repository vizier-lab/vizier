//! Gmail message shapes and conversion: headers, dates, the body walk and HTML to markdown.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, SecondsFormat};
use serde::Deserialize;

pub const DEFAULT_BODY_CAP: usize = 8192;

#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
pub struct Header {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartBody {
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub data: Option<String>,
    #[serde(default)]
    pub attachment_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagePart {
    #[serde(default)]
    pub part_id: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub headers: Vec<Header>,
    #[serde(default)]
    pub body: Option<PartBody>,
    #[serde(default)]
    pub parts: Vec<MessagePart>,
}

/// The headers a person reads, plus the threading headers a reply needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headers {
    pub from: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub date: String,
    pub message_id: Option<String>,
    pub references: Option<String>,
    pub in_reply_to: Option<String>,
}

pub fn header(part: &MessagePart, name: &str) -> Option<String> {
    part.headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub fn headers(part: &MessagePart) -> Headers {
    Headers {
        from: header(part, "From").unwrap_or_default(),
        to: header(part, "To").unwrap_or_default(),
        cc: header(part, "Cc").unwrap_or_default(),
        subject: header(part, "Subject").unwrap_or_default(),
        date: header(part, "Date").unwrap_or_default(),
        message_id: header(part, "Message-ID"),
        references: header(part, "References"),
        in_reply_to: header(part, "In-Reply-To"),
    }
}

/// `internalDate` is epoch milliseconds as a string; return RFC 3339 UTC.
pub fn internal_date(ms: &str) -> String {
    let millis = ms.trim().parse::<i64>().ok();
    millis
        .and_then(DateTime::from_timestamp_millis)
        .map(|dt| dt.to_rfc3339_opts(SecondsFormat::Secs, true))
        .unwrap_or_else(|| ms.to_string())
}

pub fn decode_data(data: &str) -> Option<Vec<u8>> {
    let cleaned: String = data.chars().filter(|c| !c.is_whitespace()).collect();
    URL_SAFE_NO_PAD
        .decode(cleaned.as_bytes())
        .or_else(|_| base64::engine::general_purpose::STANDARD.decode(cleaned.as_bytes()))
        .ok()
}

pub fn decode_text(data: &str) -> Option<String> {
    decode_data(data).and_then(|bytes| String::from_utf8(bytes).ok())
}

fn find_ascii_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    if needle.is_empty() || from >= haystack.len() {
        return None;
    }
    let hay = haystack.as_bytes();
    let pat = needle.as_bytes();
    if pat.len() > hay.len() {
        return None;
    }
    (from..=hay.len().saturating_sub(pat.len())).find(|&i| {
        hay[i..i + pat.len()]
            .iter()
            .zip(pat)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

fn strip_element(html: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}");
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = find_ascii_ci(rest, &open, 0) {
        out.push_str(&rest[..start]);
        let after_open = match rest[start..].find('>') {
            Some(end) => start + end + 1,
            None => break,
        };
        let after_close = find_ascii_ci(rest, &close, after_open)
            .and_then(|close_start| rest[close_start..].find('>').map(|end| close_start + end + 1))
            .unwrap_or(rest.len());
        rest = &rest[after_close..];
    }
    out.push_str(rest);
    out
}

fn tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (i, c) in s.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return Some(i),
            None => {}
        }
    }
    None
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let pat = format!("{name}=");
    let idx = find_ascii_ci(tag, &pat, 0)?;
    let rest = tag[idx + pat.len()..].trim_start();
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let rest = &rest[quote.len_utf8()..];
        let end = rest.find(quote)?;
        Some(rest[..end].to_string())
    } else {
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn images_to_alt(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = find_ascii_ci(rest, "<img", 0) {
        out.push_str(&rest[..start]);
        let Some(end) = tag_end(&rest[start..]) else {
            out.push_str(&rest[start..]);
            return out;
        };
        let tag = &rest[start..start + end + 1];
        out.push_str(&attr(tag, "alt").unwrap_or_default());
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

/// Convert an HTML mail body to markdown. Scripts and styles are dropped and images keep only
/// their alt text.
pub fn html_to_markdown(html: &str) -> String {
    let html = strip_element(&strip_element(html, "script"), "style");
    let html = images_to_alt(&html);
    let markdown = html2md::parse_html(&html);
    let markdown = markdown.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(markdown.len());
    let mut blank = 0;
    for line in markdown.lines() {
        let trimmed = line.trim_end();
        if trimmed.trim().is_empty() {
            blank += 1;
            if blank > 2 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(trimmed);
        out.push('\n');
    }
    out.trim().to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertedBody {
    pub markdown: String,
    pub truncated: bool,
}

fn truncate_chars(input: &str, max_bytes: usize) -> (String, bool) {
    if input.len() <= max_bytes {
        return (input.to_string(), false);
    }
    let mut end = 0;
    for (idx, ch) in input.char_indices() {
        let next = idx + ch.len_utf8();
        if next > max_bytes {
            break;
        }
        end = next;
    }
    (input[..end].to_string(), true)
}

/// The raw body text of a message part: prefer plain text, else converted HTML. `None` when a
/// message has no body at all.
pub fn raw_body_markdown(part: &MessagePart) -> Option<String> {
    fn walk(part: &MessagePart, plain: &mut Option<String>, html: &mut Option<String>) {
        let is_attachment = part
            .filename
            .as_deref()
            .is_some_and(|name| !name.trim().is_empty());
        if !is_attachment {
            let mime = part.mime_type.as_deref().unwrap_or("");
            if let Some(data) = part.body.as_ref().and_then(|b| b.data.as_deref()) {
                if mime.eq_ignore_ascii_case("text/plain") && plain.is_none() {
                    if let Some(text) = decode_text(data) {
                        if !text.trim().is_empty() {
                            *plain = Some(text);
                        }
                    }
                } else if mime.eq_ignore_ascii_case("text/html") && html.is_none() {
                    if let Some(text) = decode_text(data) {
                        if !text.trim().is_empty() {
                            *html = Some(text);
                        }
                    }
                }
            }
        }
        for child in &part.parts {
            walk(child, plain, html);
        }
    }
    let (mut plain, mut html) = (None, None);
    walk(part, &mut plain, &mut html);
    plain.or_else(|| html.map(|h| html_to_markdown(&h)))
}

pub fn body_markdown(part: &MessagePart, max_bytes: usize) -> ConvertedBody {
    let raw = raw_body_markdown(part).unwrap_or_default();
    let (markdown, truncated) = truncate_chars(&raw, max_bytes);
    ConvertedBody { markdown, truncated }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b64(text: &str) -> String {
        URL_SAFE_NO_PAD.encode(text.as_bytes())
    }

    fn part(mime: &str, text: &str, children: Vec<MessagePart>) -> MessagePart {
        MessagePart {
            mime_type: Some(mime.into()),
            body: Some(PartBody { data: Some(b64(text)), ..Default::default() }),
            parts: children,
            ..Default::default()
        }
    }

    #[test]
    fn headers_and_date_convert() {
        let mut p = MessagePart::default();
        p.headers = vec![
            Header { name: "From".into(), value: "A <a@b.test>".into() },
            Header { name: "To".into(), value: "c@d.test".into() },
            Header { name: "Cc".into(), value: "e@f.test".into() },
            Header { name: "Subject".into(), value: "Hello".into() },
            Header { name: "Date".into(), value: "Sat, 12 Dec 2026 08:31:00 +0000".into() },
        ];
        let h = headers(&p);
        assert_eq!(h.from, "A <a@b.test>");
        assert_eq!(h.to, "c@d.test");
        assert_eq!(h.cc, "e@f.test");
        assert_eq!(h.subject, "Hello");
        assert_eq!(h.date, "Sat, 12 Dec 2026 08:31:00 +0000");
        assert_eq!(internal_date("1797064260000"), "2026-12-12T08:31:00Z");
    }

    #[test]
    fn multipart_alternative_yields_one_plain_body() {
        let p = MessagePart {
            mime_type: Some("multipart/alternative".into()),
            parts: vec![
                part("text/plain", "plain wins", vec![]),
                part("text/html", "<p>html loses</p>", vec![]),
            ],
            ..Default::default()
        };
        let body = body_markdown(&p, DEFAULT_BODY_CAP);
        assert_eq!(body.markdown, "plain wins");
        assert!(!body.truncated);
    }

    #[test]
    fn nested_multipart_finds_the_text_part() {
        let p = MessagePart {
            mime_type: Some("multipart/mixed".into()),
            parts: vec![MessagePart {
                mime_type: Some("multipart/alternative".into()),
                parts: vec![
                    MessagePart { filename: Some("note.txt".into()), ..part("text/plain", "attachment text", vec![]) },
                    part("text/html", "<h1>Title</h1><p>Read <b>this</b></p>", vec![]),
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let body = body_markdown(&p, DEFAULT_BODY_CAP);
        assert!(body.markdown.contains("Title"), "{}", body.markdown);
        assert!(body.markdown.contains("**this**"), "{}", body.markdown);
        assert!(!body.markdown.contains("attachment text"));
    }

    #[test]
    fn html_conversion_keeps_structure_and_drops_scripts_and_images_src() {
        let html = "<html><head><style>body{color:red}</style><script>alert('x')</script></head>\
            <body><h2>Hello</h2><ul><li>One</li><li>Two</li></ul><p>See <a href=\"https://x.test\">link</a> &amp; &lt;tag&gt;</p>\
            <img src=\"https://tracker/x.png\" alt=\"Logo\"><br><em>em</em></body></html>";
        let md = html_to_markdown(html);
        assert!(md.contains("Hello") && md.contains("----------"), "heading: {md}");
        assert!(md.contains("One"), "{md}");
        assert!(md.contains("[link](https://x.test)"), "{md}");
        assert!(md.contains('&'), "entity decoded: {md}");
        assert!(md.contains("tag"), "{md}");
        assert!(md.contains("Logo"), "{md}");
        assert!(!md.contains("color:red"), "{md}");
        assert!(!md.contains("alert"), "{md}");
        assert!(!md.contains("tracker"), "{md}");
        assert!(md.contains("*em*"), "{md}");
    }

    #[test]
    fn a_huge_html_body_is_capped_and_marked() {
        let mut html = String::from("<p>");
        html.push_str(&"a".repeat(2 * 1024 * 1024));
        html.push_str("</p>");
        let p = MessagePart {
            mime_type: Some("multipart/alternative".into()),
            parts: vec![part("text/html", &html, vec![])],
            ..Default::default()
        };
        let body = body_markdown(&p, DEFAULT_BODY_CAP);
        assert!(body.truncated);
        assert!(body.markdown.len() <= DEFAULT_BODY_CAP);
    }

    #[test]
    fn a_message_without_a_body_yields_an_empty_body() {
        let p = MessagePart {
            mime_type: Some("text/plain".into()),
            body: None,
            ..Default::default()
        };
        let body = body_markdown(&p, DEFAULT_BODY_CAP);
        assert_eq!(body.markdown, "");
        assert!(!body.truncated);
    }
}
