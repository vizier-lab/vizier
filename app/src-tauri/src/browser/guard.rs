//! What a page in an agent's browser must not reach: the app itself.

use url::Url;

/// Agent browser windows are labelled `browser-<n>`. No capability lists them, and the app
/// refuses their commands and its own URL schemes.
pub const WINDOW_PREFIX: &str = "browser-";

pub fn is_agent_window(label: &str) -> bool {
    label.starts_with(WINDOW_PREFIX)
}

/// The windows that show Vizier's own page.
pub const MAIN: &str = "main";
pub const ISLAND: &str = "companion";

pub fn is_our_window(label: &str) -> bool {
    label == MAIN || label == ISLAND
}

/// The app's own schemes. Windows serves each as `http(s)://<scheme>.localhost`. `vizier-page` is
/// not one of them: it is for these windows, and serves a project's files to who has the address.
const APP_SCHEMES: [&str; 6] = ["tauri", "ipc", "asset", "vizier-asset", "vizier-app", "vizier-project"];

/// Whether an agent's page may load `url`. Other local addresses stay reachable.
pub fn may_navigate(url: &Url) -> bool {
    match url.scheme() {
        "http" | "https" => !url.host_str().is_some_and(|host| {
            let host = host.trim_end_matches('.').to_ascii_lowercase();
            APP_SCHEMES
                .iter()
                .any(|scheme| host.strip_suffix(".localhost").is_some_and(|name| name == *scheme))
        }),
        "about" | "data" | "blob" => true,
        // Anything else would open another program or read a file.
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(url: &str) -> bool {
        may_navigate(&Url::parse(url).unwrap())
    }

    #[test]
    fn only_our_two_windows_are_ours() {
        assert!(is_our_window(MAIN) && is_our_window(ISLAND));
        for label in ["browser-1", "browser-companion", "companion-1", "main ", ""] {
            assert!(!is_our_window(label), "{label}");
        }
        assert!(!is_agent_window(ISLAND));
    }

    #[test]
    fn web_and_local_pages_load() {
        for url in [
            "https://example.com/a",
            "http://localhost:4790/form.html",
            "http://app.localhost:3000/",
            "http://192.168.1.2/",
            "http://vizier-page.localhost/t/index.html",
            "about:blank",
        ] {
            assert!(allowed(url), "{url}");
        }
    }

    #[test]
    fn the_app_and_other_programs_do_not() {
        for url in [
            "tauri://localhost/",
            "http://tauri.localhost/",
            "https://TAURI.localhost./",
            "ipc://localhost/browser_call",
            "http://ipc.localhost/x",
            "vizier-asset://localhost/api/v1/files/x",
            "http://vizier-asset.localhost/api/v1/files/x",
            "vizier-app://localhost/",
            "http://vizier-project.localhost/t/index.html",
            "asset://localhost/x",
            "file:///etc/passwd",
            "mailto:someone@example.com",
        ] {
            assert!(!allowed(url), "{url}");
        }
    }
}
