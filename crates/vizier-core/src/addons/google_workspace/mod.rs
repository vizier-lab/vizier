//! Google Workspace: the OAuth endpoints, the API client, Gmail read/draft helpers and the
//! body conversion. The integration kind itself lives beside the other kinds.

pub mod calendar;
pub mod client;
pub mod convert;
pub mod drive;
pub mod gmail;
pub mod trigger;

/// A base URL for a local fake Google used by tests. Read only when set; production sees the
/// real Google endpoints.
pub const STUB_ENV: &str = "VIZIER_GOOGLE_STUB";

pub const DEFAULT_AUTHORIZE_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const DEFAULT_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const DEFAULT_ACCOUNT_URL: &str = "https://www.googleapis.com/oauth2/v2/userinfo";
pub const DEFAULT_API_BASE: &str = "https://gmail.googleapis.com/gmail/v1";
pub const DEFAULT_CALENDAR_BASE: &str = "https://www.googleapis.com/calendar/v3";
pub const DEFAULT_DRIVE_BASE: &str = "https://www.googleapis.com/drive/v3";
pub const DEFAULT_SHEETS_BASE: &str = "https://sheets.googleapis.com/v4";
pub const DEFAULT_JWKS_URL: &str = "https://www.googleapis.com/oauth2/v3/certs";
pub const DEFAULT_PUBSUB_BASE: &str = "https://pubsub.googleapis.com/v1";

pub fn stub_base() -> Option<String> {
    std::env::var(STUB_ENV)
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
}

fn leaked(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

pub fn authorize_url() -> &'static str {
    match stub_base() {
        Some(base) => leaked(format!("{base}/oauth/authorize")),
        None => DEFAULT_AUTHORIZE_URL,
    }
}

pub fn token_url() -> &'static str {
    match stub_base() {
        Some(base) => leaked(format!("{base}/token")),
        None => DEFAULT_TOKEN_URL,
    }
}

pub fn account_url() -> &'static str {
    match stub_base() {
        Some(base) => leaked(format!("{base}/userinfo")),
        None => DEFAULT_ACCOUNT_URL,
    }
}

pub fn api_base() -> String {
    match stub_base() {
        Some(base) => format!("{base}/gmail/v1"),
        None => DEFAULT_API_BASE.to_string(),
    }
}

/// Percent-encode one URL path segment, keeping the characters Google ids and sheet ranges use.
pub(crate) fn encode_path_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'@' | b':' | b'!' | b'$' | b'&' | b'\'' | b'(' | b')' | b'*' | b'+' | b',' | b';' | b'=');
        if keep {
            out.push(byte as char);
        } else {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

pub fn calendar_base() -> String {
    match stub_base() {
        Some(base) => format!("{base}/calendar/v3"),
        None => DEFAULT_CALENDAR_BASE.to_string(),
    }
}

pub fn drive_base() -> String {
    match stub_base() {
        Some(base) => format!("{base}/drive/v3"),
        None => DEFAULT_DRIVE_BASE.to_string(),
    }
}

pub fn sheets_base() -> String {
    match stub_base() {
        Some(base) => format!("{base}/sheets/v4"),
        None => DEFAULT_SHEETS_BASE.to_string(),
    }
}

pub fn jwks_url() -> String {
    match stub_base() {
        Some(base) => format!("{base}/oauth2/v3/certs"),
        None => DEFAULT_JWKS_URL.to_string(),
    }
}

pub fn pubsub_base() -> String {
    match stub_base() {
        Some(base) => format!("{base}/v1"),
        None => DEFAULT_PUBSUB_BASE.to_string(),
    }
}
