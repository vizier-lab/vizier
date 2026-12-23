//! The files of an app version: the page, which the driver and the frame see as
//! [`PAGE_PATH`], and any number of other files kept in the manifest's `assets` map. What is
//! here is pure, so the manifest can check paths in every build.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The path the page answers to. It keeps its own storage, so versions made before files
/// existed need nothing.
pub const PAGE_PATH: &str = "index.html";

/// Longest path kept, in characters: a bound on a name, not a quota.
const MAX_PATH_CHARS: usize = 1024;

/// One file of a version besides the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AssetRef {
    /// Hex sha256 of the bytes, which names the blob; equal bytes are stored once per app.
    pub sha256: String,
    pub media_type: String,
    pub size: u64,
}

/// Why a path cannot name a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathRefusal {
    Invalid(String),
    /// HTML other than the page: the page is the app's only document.
    Html,
}

impl PathRefusal {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "file_path_invalid",
            Self::Html => "file_html",
        }
    }

    pub fn message(&self, path: &str) -> String {
        match self {
            Self::Invalid(why) => format!("`{path}` is not a file path: {why}"),
            Self::Html => format!(
                "`{path}` is HTML; the page ({PAGE_PATH}) is the app's only document"
            ),
        }
    }
}

/// `path` when it may name a file of an app, the page included. Refused rather than rewritten,
/// so what the driver wrote is exactly what the page imports.
pub fn clean_path(path: &str) -> Result<&str, PathRefusal> {
    let invalid = |why: &str| Err(PathRefusal::Invalid(why.into()));
    if path.is_empty() {
        return invalid("it is empty");
    }
    if path.chars().count() > MAX_PATH_CHARS {
        return invalid(&format!("it is longer than {MAX_PATH_CHARS} characters"));
    }
    if path.starts_with('/') || path.ends_with('/') {
        return invalid("it must be relative, with no leading or trailing /");
    }
    if path.contains('\\') {
        return invalid("use / between folders");
    }
    if path.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c)) {
        return invalid("it holds a control character or one of < > : \" | ? *");
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return invalid("a folder name is empty, . or ..");
        }
    }
    if path != PAGE_PATH && is_html(path) {
        return Err(PathRefusal::Html);
    }
    Ok(path)
}

fn is_html(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm")
}

/// The type a file is served with, from its extension. Browsers refuse module scripts and
/// streamed WebAssembly of the wrong type, and the frame sends `nosniff`.
pub fn media_type(path: &str) -> String {
    let lower = path.to_ascii_lowercase();
    let base = if lower.ends_with(".js") || lower.ends_with(".mjs") || lower.ends_with(".cjs") {
        "text/javascript".to_string()
    } else if lower.ends_with(".wasm") {
        "application/wasm".to_string()
    } else {
        mime_guess::from_path(path)
            .first_raw()
            .unwrap_or("application/octet-stream")
            .to_string()
    };
    if is_text_type(&base) && !base.contains("charset") {
        format!("{base}; charset=utf-8")
    } else {
        base
    }
}

/// Whether a type is one the driver can read and write as text.
pub fn is_text_type(media_type: &str) -> bool {
    let essence = media_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    essence.starts_with("text/")
        || matches!(
            essence.as_str(),
            "application/json"
                | "application/javascript"
                | "application/xml"
                | "application/manifest+json"
                | "image/svg+xml"
        )
        || essence.ends_with("+json")
        || essence.ends_with("+xml")
}

/// Whether a file of `media_type` holding `bytes` is text: a text type and valid UTF-8.
pub fn is_text(media_type: &str, bytes: &[u8]) -> bool {
    is_text_type(media_type) && std::str::from_utf8(bytes).is_ok()
}

/// Hex sha256 of `bytes`.
pub fn digest(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_that_name_files() {
        for good in ["index.html", "main.js", "src/main.js", "a/b/c.d.e", "lib/three.module.js", "x y.png"] {
            assert_eq!(clean_path(good), Ok(good), "{good}");
        }
    }

    #[test]
    fn paths_that_escape_or_are_malformed_are_refused() {
        for bad in [
            "", "/a.js", "a.js/", "a\\b.js", "C:x.js", "a//b.js", "./a.js", "a/../b.js", "..",
            "a\u{1}b", "a?b", "a*b", "a|b", "a<b", "a\"b",
        ] {
            assert!(matches!(clean_path(bad), Err(PathRefusal::Invalid(_))), "{bad:?}");
        }
        assert!(clean_path(&"x".repeat(MAX_PATH_CHARS + 1)).is_err());
    }

    #[test]
    fn only_the_page_may_be_html() {
        assert_eq!(clean_path("index.html"), Ok("index.html"));
        for html in ["about.html", "a/index.html", "x.HTM", "INDEX.HTML"] {
            assert_eq!(clean_path(html), Err(PathRefusal::Html), "{html}");
        }
    }

    #[test]
    fn types_follow_the_extension() {
        assert_eq!(media_type("a.js"), "text/javascript; charset=utf-8");
        assert_eq!(media_type("a.mjs"), "text/javascript; charset=utf-8");
        assert_eq!(media_type("a.wasm"), "application/wasm");
        assert_eq!(media_type("a.css"), "text/css; charset=utf-8");
        assert_eq!(media_type("a.json"), "application/json; charset=utf-8");
        assert_eq!(media_type("a.svg"), "image/svg+xml; charset=utf-8");
        assert_eq!(media_type("a.png"), "image/png");
        assert_eq!(media_type("noext"), "application/octet-stream");
        assert_eq!(media_type("a.unknownext"), "application/octet-stream");
        assert_eq!(media_type("index.html"), "text/html; charset=utf-8");
    }

    #[test]
    fn text_is_a_text_type_holding_utf8() {
        assert!(is_text("text/javascript; charset=utf-8", b"let a = 1;"));
        assert!(is_text("image/svg+xml", b"<svg/>"));
        assert!(!is_text("text/css", &[0xff, 0xfe, 0x00]));
        assert!(!is_text("image/png", b"plain"));
        assert!(!is_text("application/octet-stream", b"plain"));
    }
}
