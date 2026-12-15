//! The two pages the public OAuth callback renders. Fixed text only: no query string, code,
//! state, account address or provider error can reach either page.

fn escape(input: &str) -> String {
    input
        .chars()
        .flat_map(|c| match c {
            '&' => "&amp;".chars().collect::<Vec<_>>(),
            '<' => "&lt;".chars().collect(),
            '>' => "&gt;".chars().collect(),
            '"' => "&quot;".chars().collect(),
            '\'' => "&#39;".chars().collect(),
            other => vec![other],
        })
        .collect()
}

/// The success page, with a link back to the agent.
pub fn oauth_done(agent_id: &str) -> String {
    let href = format!("/agents/{}", escape(agent_id));
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Connected</title></head>\
         <body><p>Google Workspace is connected. You can close this window.</p>\
         <p><a href=\"{href}\">Back to the agent</a></p></body></html>"
    )
}

/// The single refusal page for unknown, used, expired, deleted and provider-refused callbacks.
pub fn oauth_retry() -> String {
    "<!doctype html><html><head><meta charset=\"utf-8\"><title>Sign-in link expired</title></head>\
     <body><p>This sign-in link is no longer valid.</p></body></html>"
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neither_page_contains_the_query_string() {
        let done = oauth_done("agent-1");
        let retry = oauth_retry();
        for page in [&done, &retry] {
            for needle in ["code=", "state=", "?code", "secret-code", "access_denied"] {
                assert!(!page.contains(needle), "{needle} leaked into {page}");
            }
        }
        assert!(done.contains("Google Workspace is connected. You can close this window."));
        assert!(retry.contains("This sign-in link is no longer valid."));
        assert!(done.contains("/agents/agent-1"));
    }

    #[test]
    fn an_agent_id_is_escaped_in_the_link() {
        let page = oauth_done("a\"<b>");
        assert!(!page.contains("a\"<b>"));
        assert!(page.contains("a&quot;&lt;b&gt;"));
    }
}
