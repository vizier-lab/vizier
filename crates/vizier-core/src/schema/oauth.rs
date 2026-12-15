//! One started OAuth authorization, stored until the callback consumes it.

/// The stored shape of a pending authorization. Times are milliseconds since the epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthPending {
    pub state_hash: String,
    pub integration_id: String,
    pub agent_id: String,
    pub person: String,
    pub redirect_uri: String,
    /// The PKCE verifier, in clear only in this value; storage seals it.
    pub code_verifier: String,
    pub created_at: i64,
    pub expires_at: i64,
    pub used_at: Option<i64>,
}
