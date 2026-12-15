//! The one OAuth client: PKCE, state, code exchange and refresh, driven by a kind's
//! [`OAuthSpec`] alone. Nothing here names a provider.

use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::integrations::kind::{OAuthSpec, string_setting};

const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OAuthError {
    /// The provider refused the grant: sign in again.
    InvalidGrant,
    /// The provider refused the request for another reason; the code is a fixed provider error
    /// identifier, never a response body.
    Rejected(String),
    /// A network or provider outage; retry later.
    Transient,
    /// The settings or the provider's answer cannot be used.
    Unusable,
}

impl std::fmt::Display for OAuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidGrant => write!(f, "the grant was refused; sign in again"),
            Self::Rejected(code) => write!(f, "the provider refused the request ({code})"),
            Self::Transient => write!(f, "the provider could not be reached"),
            Self::Unusable => write!(f, "the OAuth response cannot be used"),
        }
    }
}

impl std::error::Error for OAuthError {}

/// What a token endpoint returned, plus the profile address when the flow read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthGrant {
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<i64>,
    #[serde(default)]
    pub scope: Option<String>,
    /// The connected account address, when the provider's profile call answered it.
    #[serde(default)]
    pub account: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    scope: Option<String>,
    error: Option<String>,
}

/// 32 random bytes as an opaque state or PKCE verifier: base64url, no padding, 43 chars.
pub fn random_token() -> Result<String, OAuthError> {
    let mut bytes = [0u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| OAuthError::Unusable)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// A fresh state value.
pub fn generate_state() -> Result<String, OAuthError> {
    random_token()
}

/// A fresh PKCE verifier (43 unreserved characters).
pub fn generate_pkce_verifier() -> Result<String, OAuthError> {
    random_token()
}

/// `base64url(sha256(verifier))` without padding.
pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, verifier.as_bytes()).as_ref())
}

/// SHA-256 of the state value, as lowercase hex.
pub fn hash_state(state: &str) -> String {
    digest::digest(&digest::SHA256, state.as_bytes())
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The authorization URL built from the kind's spec, its current scopes and the settings.
pub fn authorize_url(
    spec: &OAuthSpec,
    settings: &Value,
    redirect_uri: &str,
    state: &str,
    challenge: &str,
    scopes: &[&str],
) -> Result<String, OAuthError> {
    let client_id = string_setting(settings, spec.client_id_field).ok_or(OAuthError::Unusable)?;
    let mut url = url::Url::parse(spec.authorize_url).map_err(|_| OAuthError::Unusable)?;
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("client_id", client_id)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("response_type", "code")
            .append_pair("scope", &scopes_joined(scopes))
            .append_pair("state", state)
            .append_pair("code_challenge", challenge)
            .append_pair("code_challenge_method", "S256");
        for (key, value) in spec.authorize_params {
            query.append_pair(key, value);
        }
    }
    Ok(url.into())
}

/// `client_secret` from the settings, if present.
pub fn client_secret(settings: &Value, spec: &OAuthSpec) -> Option<String> {
    string_setting(settings, spec.client_secret_field).map(str::to_string)
}

fn parse_token_response(status: reqwest::StatusCode, body: &str) -> Result<OAuthGrant, OAuthError> {
    let parsed: TokenResponse = serde_json::from_str(body).map_err(|_| {
        if status.is_server_error() {
            OAuthError::Transient
        } else {
            OAuthError::Unusable
        }
    })?;
    if status.is_success() {
        return Ok(OAuthGrant {
            refresh_token: parsed.refresh_token.filter(|s| !s.is_empty()),
            access_token: parsed.access_token.filter(|s| !s.is_empty()),
            expires_in: parsed.expires_in,
            scope: parsed.scope,
            account: None,
        });
    }
    if status.is_server_error() {
        return Err(OAuthError::Transient);
    }
    let code = parsed.error.unwrap_or_else(|| "rejected".into());
    if code == "invalid_grant" {
        Err(OAuthError::InvalidGrant)
    } else {
        Err(OAuthError::Rejected(code))
    }
}

async fn token_request(
    http: &reqwest::Client,
    token_url: &str,
    form: &[(&str, String)],
) -> Result<OAuthGrant, OAuthError> {
    let encoded = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form.iter().map(|(key, value)| (*key, value.as_str())))
        .finish();
    let response = http
        .post(token_url)
        .timeout(TIMEOUT)
        .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(encoded)
        .send()
        .await
        .map_err(|_| OAuthError::Transient)?;
    let status = response.status();
    let body = response.text().await.map_err(|_| OAuthError::Transient)?;
    parse_token_response(status, &body)
}

/// Exchange an authorization code for tokens.
#[allow(clippy::too_many_arguments)]
pub async fn exchange(
    http: &reqwest::Client,
    spec: &OAuthSpec,
    settings: &Value,
    redirect_uri: &str,
    code: &str,
    verifier: &str,
) -> Result<OAuthGrant, OAuthError> {
    let client_id = string_setting(settings, spec.client_id_field).ok_or(OAuthError::Unusable)?;
    let mut form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code.to_string()),
        ("redirect_uri", redirect_uri.to_string()),
        ("client_id", client_id.to_string()),
        ("code_verifier", verifier.to_string()),
    ];
    if let Some(secret) = client_secret(settings, spec) {
        form.push(("client_secret", secret));
    }
    token_request(http, spec.token_url, &form).await
}

/// Refresh an access token from the stored refresh token.
pub async fn refresh(
    http: &reqwest::Client,
    spec: &OAuthSpec,
    settings: &Value,
    refresh_token: &str,
) -> Result<OAuthGrant, OAuthError> {
    let client_id = string_setting(settings, spec.client_id_field).ok_or(OAuthError::Unusable)?;
    let mut form = vec![
        ("grant_type", "refresh_token".to_string()),
        ("refresh_token", refresh_token.to_string()),
        ("client_id", client_id.to_string()),
    ];
    if let Some(secret) = client_secret(settings, spec) {
        form.push(("client_secret", secret));
    }
    token_request(http, spec.token_url, &form).await
}

/// Read the connected account address from the kind's profile endpoint.
pub async fn fetch_account(
    http: &reqwest::Client,
    account_url: &str,
    access_token: &str,
) -> Result<Option<String>, OAuthError> {
    let response = http
        .get(account_url)
        .timeout(TIMEOUT)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|_| OAuthError::Transient)?;
    if !response.status().is_success() {
        return Err(OAuthError::Transient);
    }
    let body: Value = response.json().await.map_err(|_| OAuthError::Unusable)?;
    Ok(["email", "emailAddress", "account"]
        .iter()
        .find_map(|key| body.get(*key).and_then(Value::as_str))
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string))
}

/// The client handle used by the flow service and the addon client.
#[derive(Clone)]
pub struct OAuthClient {
    http: reqwest::Client,
}

impl OAuthClient {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }

    pub fn default_client() -> Self {
        Self::new(reqwest::Client::new())
    }

    pub fn authorize_url(
        &self,
        spec: &OAuthSpec,
        settings: &Value,
        redirect_uri: &str,
        state: &str,
        challenge: &str,
        scopes: &[&str],
    ) -> Result<String, OAuthError> {
        authorize_url(spec, settings, redirect_uri, state, challenge, scopes)
    }

    pub async fn exchange(
        &self,
        spec: &OAuthSpec,
        settings: &Value,
        redirect_uri: &str,
        code: &str,
        verifier: &str,
    ) -> Result<OAuthGrant, OAuthError> {
        exchange(&self.http, spec, settings, redirect_uri, code, verifier).await
    }

    pub async fn refresh(
        &self,
        spec: &OAuthSpec,
        settings: &Value,
        refresh_token: &str,
    ) -> Result<OAuthGrant, OAuthError> {
        refresh(&self.http, spec, settings, refresh_token).await
    }

    pub async fn fetch_account(
        &self,
        account_url: &str,
        access_token: &str,
    ) -> Result<Option<String>, OAuthError> {
        fetch_account(&self.http, account_url, access_token).await
    }
}

/// The scopes text joined by spaces, read through the kind's `scopes()` in the flow service.
/// Kept here so the descriptor and the URL builder share one join rule.
pub fn scopes_joined(scopes: &[&str]) -> String {
    scopes.join(" ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn spec() -> OAuthSpec {
        OAuthSpec {
            authorize_url: "https://provider.example/authorize",
            token_url: "https://provider.example/token",
            client_id_field: "client_id",
            client_secret_field: "client_secret",
            refresh_token_field: "refresh_token",
            account_field: "account",
            granted_scopes_field: "granted_scopes",
            authorize_params: &[("access_type", "offline"), ("prompt", "consent")],
        }
    }

    #[test]
    fn state_and_verifier_are_random_and_unreserved() {
        let a = generate_state().unwrap();
        let b = generate_state().unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')));
        assert_eq!(hash_state(&a).len(), 64);
        assert_ne!(hash_state(&a), a);
    }

    #[test]
    fn challenge_is_unpadded_sha256_base64url() {
        let challenge = pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(!challenge.ends_with('='));
    }

    #[test]
    fn authorize_url_carries_the_contract_parameters() {
        let settings = json!({"client_id": "cid", "client_secret": "sec"});
        let url = authorize_url(
            &spec(),
            &settings,
            "http://127.0.0.1:9999/cb",
            "st",
            "ch",
            &["scope.a", "scope.b"],
        )
        .unwrap();
        let parsed = url::Url::parse(&url).unwrap();
        let pairs: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(pairs["client_id"], "cid");
        assert_eq!(pairs["redirect_uri"], "http://127.0.0.1:9999/cb");
        assert_eq!(pairs["response_type"], "code");
        assert_eq!(pairs["state"], "st");
        assert_eq!(pairs["code_challenge"], "ch");
        assert_eq!(pairs["code_challenge_method"], "S256");
        assert_eq!(pairs["access_type"], "offline");
        assert_eq!(pairs["prompt"], "consent");
        assert_eq!(pairs["scope"], "scope.a scope.b");
    }

    #[test]
    fn a_missing_client_id_is_unusable() {
        assert_eq!(
            authorize_url(&spec(), &json!({}), "http://x/cb", "st", "ch", &["a"]),
            Err(OAuthError::Unusable)
        );
    }
}
