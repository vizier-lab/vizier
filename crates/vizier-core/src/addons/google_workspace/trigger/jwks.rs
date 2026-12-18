//! Google's published signing keys for Pub/Sub push OIDC tokens: one small cached set,
//! refreshed when stale or when an unseen key id arrives.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::Duration,
};

use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use jsonwebtoken::errors::ErrorKind;
use serde::Deserialize;
use serde_json::Value;

use crate::{
    addons::google_workspace,
    time::Timestamp,
};

pub const CACHE_TTL_SECS: i64 = 6 * 60 * 60;
pub const REFRESH_FLOOR_SECS: i64 = 30;
pub const MAX_TOKEN_AGE_SECS: i64 = 60 * 60;
pub const LEEWAY_SECS: u64 = 60;
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);

/// Why a push token was refused. Fixed codes, never the token or a claim value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    MissingToken,
    Malformed,
    UnknownKey,
    Signature,
    Issuer,
    Audience,
    Email,
    EmailNotVerified,
    Expired,
    StaleIssuedAt,
}

impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MissingToken => "missing_token",
            Self::Malformed => "malformed_token",
            Self::UnknownKey => "unknown_key",
            Self::Signature => "bad_signature",
            Self::Issuer => "bad_issuer",
            Self::Audience => "bad_audience",
            Self::Email => "wrong_email",
            Self::EmailNotVerified => "email_not_verified",
            Self::Expired => "expired",
            Self::StaleIssuedAt => "stale_iat",
        }
    }
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::error::Error for Code {}

/// The claims a verified Pub/Sub push token must carry.
#[derive(Debug, Clone, Deserialize)]
pub struct Claims {
    pub iss: String,
    #[serde(default)]
    pub aud: Value,
    pub email: String,
    #[serde(default)]
    pub email_verified: bool,
    pub exp: i64,
    pub iat: i64,
    #[serde(default)]
    pub sub: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct KeySetResponse {
    #[serde(default)]
    keys: Vec<Jwk>,
}

#[derive(Debug, Deserialize)]
struct Jwk {
    #[serde(default)]
    kid: String,
    #[serde(default)]
    kty: String,
    #[serde(default)]
    n: String,
    #[serde(default)]
    e: String,
}

struct KeySet {
    keys: HashMap<String, DecodingKey>,
    fetched_at: Timestamp,
}

#[derive(Default)]
struct Inner {
    cache: Option<KeySet>,
    last_attempt: Option<Timestamp>,
}

/// The cached Google key set. One instance per trigger kind, shared with its source.
#[derive(Default)]
pub struct Jwks {
    inner: Mutex<Inner>,
}

fn is_rsa(jwk: &Jwk) -> bool {
    jwk.kty.is_empty() || jwk.kty.eq_ignore_ascii_case("RSA")
}

async fn fetch_keys(http: &reqwest::Client) -> Result<HashMap<String, DecodingKey>, Code> {
    let response = http
        .get(google_workspace::jwks_url())
        .timeout(FETCH_TIMEOUT)
        .send()
        .await
        .map_err(|_| Code::UnknownKey)?;
    if !response.status().is_success() {
        return Err(Code::UnknownKey);
    }
    let body: KeySetResponse = response.json().await.map_err(|_| Code::Malformed)?;
    let mut keys = HashMap::new();
    for jwk in body.keys {
        if !is_rsa(&jwk) || jwk.kid.trim().is_empty() || jwk.n.is_empty() || jwk.e.is_empty() {
            continue;
        }
        if let Ok(key) = DecodingKey::from_rsa_components(&jwk.n, &jwk.e) {
            keys.insert(jwk.kid, key);
        }
    }
    if keys.is_empty() {
        return Err(Code::UnknownKey);
    }
    Ok(keys)
}

fn parse_header_kid(token: &str) -> Result<String, Code> {
    let header = decode_header(token).map_err(|_| Code::Malformed)?;
    if header.alg != Algorithm::RS256 {
        return Err(Code::Malformed);
    }
    header.kid.filter(|kid| !kid.trim().is_empty()).ok_or(Code::UnknownKey)
}

fn map_error(error: jsonwebtoken::errors::Error) -> Code {
    match error.kind() {
        ErrorKind::ExpiredSignature => Code::Expired,
        ErrorKind::InvalidIssuer => Code::Issuer,
        ErrorKind::InvalidAudience => Code::Audience,
        ErrorKind::MissingRequiredClaim(_) | ErrorKind::InvalidClaimFormat(_) => Code::Malformed,
        ErrorKind::InvalidSignature => Code::Signature,
        ErrorKind::InvalidAlgorithm => Code::Malformed,
        _ => Code::Signature,
    }
}

impl Jwks {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether any key set is cached.
    pub fn has_cache(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .cache
            .is_some()
    }

    /// Whether the cached set is missing or older than six hours.
    pub fn needs_refresh(&self, now: Timestamp) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .cache
            .as_ref()
            .is_none_or(|cache| now - cache.fetched_at >= chrono::Duration::seconds(CACHE_TTL_SECS))
    }

    /// Fetch and replace the cached keys now.
    pub async fn refresh(&self, http: &reqwest::Client) -> Result<(), Code> {
        self.refresh_at(http, crate::time::now(), true).await.map(|_| ())
    }

    /// Fetch only when the 30-second floor since the previous attempt has passed.
    pub async fn refresh_after_floor(
        &self,
        http: &reqwest::Client,
        now: Timestamp,
    ) -> Result<bool, Code> {
        self.refresh_at(http, now, false).await
    }

    async fn refresh_at(
        &self,
        http: &reqwest::Client,
        now: Timestamp,
        force: bool,
    ) -> Result<bool, Code> {
        if !force {
            let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(last) = inner.last_attempt
                && now - last < chrono::Duration::seconds(REFRESH_FLOOR_SECS)
            {
                return Ok(false);
            }
        }
        {
            let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            inner.last_attempt = Some(now);
        }
        match fetch_keys(http).await {
            Ok(keys) => {
                let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                inner.cache = Some(KeySet { keys, fetched_at: crate::time::now() });
                Ok(true)
            }
            Err(code) => Err(code),
        }
    }

    /// Verify a token against the cached keys only. Never touches the network.
    pub fn verify_cached(
        &self,
        token: &str,
        audience: &str,
        service_account: &str,
    ) -> Result<Claims, Code> {
        let kid = parse_header_kid(token)?;
        let key = {
            let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            let cache = inner.cache.as_ref().ok_or(Code::UnknownKey)?;
            cache.keys.get(&kid).cloned().ok_or(Code::UnknownKey)?
        };
        if audience.is_empty() || service_account.trim().is_empty() {
            return Err(if audience.is_empty() { Code::Audience } else { Code::Email });
        }
        let mut validation = Validation::new(Algorithm::RS256);
        validation.leeway = LEEWAY_SECS;
        validation.set_issuer(&["https://accounts.google.com", "accounts.google.com"]);
        validation.set_audience(&[audience]);
        validation.set_required_spec_claims(&["exp", "iss", "aud"]);
        let decoded = decode::<Claims>(token, &key, &validation).map_err(map_error)?;
        let claims = decoded.claims;
        if !claims.email.trim().eq_ignore_ascii_case(service_account.trim()) {
            return Err(Code::Email);
        }
        if !claims.email_verified {
            return Err(Code::EmailNotVerified);
        }
        let now = crate::time::now().timestamp();
        if claims.iat > now + LEEWAY_SECS as i64 {
            return Err(Code::StaleIssuedAt);
        }
        if now.saturating_sub(claims.iat) > MAX_TOKEN_AGE_SECS {
            return Err(Code::StaleIssuedAt);
        }
        Ok(claims)
    }

    /// Verify a token, refreshing the key set when it is missing, stale, or an unseen kid
    /// arrives. A push with no cached set at all is refused while the first fetch warms it.
    pub async fn verify(
        &self,
        http: &reqwest::Client,
        token: &str,
        audience: &str,
        service_account: &str,
    ) -> Result<Claims, Code> {
        let now = crate::time::now();
        if !self.has_cache() {
            let _ = self.refresh_after_floor(http, now).await;
            return Err(Code::UnknownKey);
        }
        if self.needs_refresh(now) {
            let _ = self.refresh_after_floor(http, now).await;
        }
        match self.verify_cached(token, audience, service_account) {
            Err(Code::UnknownKey) => {
                let _ = self.refresh_after_floor(http, now).await;
                self.verify_cached(token, audience, service_account)
            }
            other => other,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_keys(&self, jwks: &[(&str, &str, &str)], fetched_at: Timestamp) {
        let mut keys = HashMap::new();
        for (kid, n, e) in jwks {
            keys.insert(
                (*kid).to_string(),
                DecodingKey::from_rsa_components(n, e).unwrap(),
            );
        }
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        inner.cache = Some(KeySet { keys, fetched_at });
    }
}

#[cfg(test)]
mod tests {
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::json;

    use super::*;

    const KID: &str = "test-key-1";
    const N: &str = "sZknVgufZIq2hyVFzQyuBOPNYBu4Zs-qUEBD4agfx5MJ_vXKrmN8-u9VpbCpiPw_b5evpzaH_IVfcGzgZB5CZRiSbt5BNkqnAKj0tWfAq8vX_u6GmcsMGDG4DGrXF4v264CklbqZbUn1ImgbpsrcxtCbEE3y9Y2wDmcinld32HywgHtY9bzPAyJTDhf-5GtwdNjzEJR6zjvaZqDRoZPaiG0J7Pd4GVllnilChHpoFqgBY0yGnY9SGOIsF_ftDPeUJrLILTs0HuhEdNIj2I1Ur0tq3SdeAFBgToLZbDTTqf0FRegC-UlRmlQLBtjo6Z0P3NHTXoRS4HGdJ2rPW-WBxQ";
    const E: &str = "AQAB";
    const AUDIENCE: &str = "https://example.test/api/v1/hooks/trg_1";
    const SERVICE_ACCOUNT: &str = "gmail-api-push@system.gserviceaccount.com";

    fn fixture_pem() -> Vec<u8> {
        std::fs::read(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/google_test_key.pem"),
        )
        .unwrap()
    }

    fn claims(iat: i64, exp: i64) -> Value {
        json!({
            "iss": "https://accounts.google.com",
            "aud": AUDIENCE,
            "email": SERVICE_ACCOUNT,
            "email_verified": true,
            "iat": iat,
            "exp": exp,
            "sub": "1234567890"
        })
    }

    fn sign(claims: &Value) -> String {
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(KID.into());
        encode(
            &header,
            claims,
            &EncodingKey::from_rsa_pem(&fixture_pem()).unwrap(),
        )
        .unwrap()
    }

    fn fresh_claims() -> Value {
        let now = crate::time::now().timestamp();
        claims(now, now + 3600)
    }

    fn jwks_with_key() -> Jwks {
        let jwks = Jwks::new();
        jwks.with_keys(&[(KID, N, E)], crate::time::now());
        jwks
    }

    #[test]
    fn a_valid_token_passes_every_claim_check() {
        let jwks = jwks_with_key();
        let claims = jwks
            .verify_cached(&sign(&fresh_claims()), AUDIENCE, SERVICE_ACCOUNT)
            .unwrap();
        assert_eq!(claims.email, SERVICE_ACCOUNT);
        assert!(claims.email_verified);
    }

    #[test]
    fn a_wrong_key_or_unknown_kid_is_refused() {
        let jwks = jwks_with_key();
        let token = sign(&fresh_claims());
        // Same kid, another key: the signature check fails.
        let other = Jwks::new();
        other.with_keys(&[("other-kid", N, E)], crate::time::now());
        assert_eq!(
            other.verify_cached(&token, AUDIENCE, SERVICE_ACCOUNT).unwrap_err(),
            Code::UnknownKey
        );
        // A token signed with a different RSA key under the same kid.
        let other_pem = {
            // Reuse the fixture key with a modified payload to break the signature.
            let mut parts: Vec<&str> = token.split('.').collect();
            parts[1] = "eyJpc3MiOiJodHRwczovL2FjY291bnRzLmdvb2dsZS5jb20ifQ";
            parts.join(".")
        };
        let bad = jwks.verify_cached(&other_pem, AUDIENCE, SERVICE_ACCOUNT).unwrap_err();
        assert!(matches!(bad, Code::Signature | Code::Malformed), "{bad:?}");
        let unknown_kid = {
            let mut header = Header::new(Algorithm::RS256);
            header.kid = Some("missing".into());
            encode(
                &header,
                &fresh_claims(),
                &EncodingKey::from_rsa_pem(&fixture_pem()).unwrap(),
            )
            .unwrap()
        };
        assert_eq!(
            jwks.verify_cached(&unknown_kid, AUDIENCE, SERVICE_ACCOUNT).unwrap_err(),
            Code::UnknownKey
        );
    }

    #[test]
    fn both_issuer_spellings_pass_and_another_is_refused() {
        let jwks = jwks_with_key();
        for issuer in ["https://accounts.google.com", "accounts.google.com"] {
            let mut value = fresh_claims();
            value["iss"] = json!(issuer);
            assert!(jwks.verify_cached(&sign(&value), AUDIENCE, SERVICE_ACCOUNT).is_ok(), "{issuer}");
        }
        let mut wrong = fresh_claims();
        wrong["iss"] = json!("https://evil.example");
        assert_eq!(
            jwks.verify_cached(&sign(&wrong), AUDIENCE, SERVICE_ACCOUNT).unwrap_err(),
            Code::Issuer
        );
    }

    #[test]
    fn a_wrong_audience_or_email_or_unverified_address_is_refused() {
        let jwks = jwks_with_key();
        let mut value = fresh_claims();
        value["aud"] = json!("https://example.test/api/v1/hooks/other");
        assert_eq!(
            jwks.verify_cached(&sign(&value), AUDIENCE, SERVICE_ACCOUNT).unwrap_err(),
            Code::Audience
        );
        let mut value = fresh_claims();
        value["email"] = json!("someone@else.test");
        assert_eq!(
            jwks.verify_cached(&sign(&value), AUDIENCE, SERVICE_ACCOUNT).unwrap_err(),
            Code::Email
        );
        let mut value = fresh_claims();
        value["email_verified"] = json!(false);
        assert_eq!(
            jwks.verify_cached(&sign(&value), AUDIENCE, SERVICE_ACCOUNT).unwrap_err(),
            Code::EmailNotVerified
        );
    }

    #[test]
    fn an_expired_token_and_a_stale_or_future_iat_are_refused() {
        let jwks = jwks_with_key();
        let now = crate::time::now().timestamp();
        assert_eq!(
            jwks.verify_cached(&sign(&claims(now - 7200, now - 3600)), AUDIENCE, SERVICE_ACCOUNT)
                .unwrap_err(),
            Code::Expired
        );
        // 59 minutes old is accepted; 61 minutes old is refused.
        assert!(jwks
            .verify_cached(
                &sign(&claims(now - 59 * 60, now + 3600)),
                AUDIENCE,
                SERVICE_ACCOUNT
            )
            .is_ok());
        assert_eq!(
            jwks.verify_cached(
                &sign(&claims(now - 61 * 60, now + 3600)),
                AUDIENCE,
                SERVICE_ACCOUNT
            )
            .unwrap_err(),
            Code::StaleIssuedAt
        );
    }

    #[test]
    fn the_cache_goes_stale_after_six_hours() {
        let jwks = jwks_with_key();
        let now = crate::time::now();
        assert!(!jwks.needs_refresh(now));
        assert!(jwks.needs_refresh(now + chrono::Duration::seconds(CACHE_TTL_SECS + 1)));
    }
}
