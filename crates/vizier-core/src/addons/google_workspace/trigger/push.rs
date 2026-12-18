//! Pub/Sub push notifications: verify Google's OIDC token, decode the wrapped body, and wake
//! the source. The notification itself starts no run.

use base64::{Engine as _, engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD}};
use serde::Deserialize;
use tokio::sync::Notify;

use super::jwks::{Code, Jwks};
use crate::{
    dependencies::VizierDependencies,
    schema::Trigger,
    triggers::{Intake, PushRefusal, PushRequest},
};

pub const REASON: &str = "pubsub notification";
pub const MAX_BODY_BYTES: usize = 512 * 1024;
pub const AUDIENCE_PATH: &str = "/api/v1/hooks";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Notification {
    #[serde(rename = "emailAddress")]
    pub email_address: String,
    #[serde(rename = "historyId")]
    pub history_id: String,
}

#[derive(Debug, Deserialize)]
struct Wrapped {
    message: Option<WrappedMessage>,
}

#[derive(Debug, Deserialize)]
struct WrappedMessage {
    #[serde(default)]
    data: Option<String>,
    #[serde(default, rename = "messageId")]
    message_id: Option<String>,
}

fn text_setting(trigger: &Trigger, key: &str) -> Option<String> {
    trigger
        .settings
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// The audience this trigger accepts: its configured value, else its own hook address.
pub fn expected_audience(trigger: &Trigger, request: &PushRequest) -> Option<String> {
    if let Some(configured) = text_setting(trigger, "push_audience") {
        return Some(configured);
    }
    let base = request.base_url.as_deref()?.trim().trim_end_matches('/');
    if base.is_empty() {
        return None;
    }
    Some(format!("{base}{AUDIENCE_PATH}/{}", trigger.id))
}

pub fn service_account(trigger: &Trigger) -> Option<String> {
    text_setting(trigger, "push_service_account")
}

pub fn bearer_token(request: &PushRequest) -> Option<&str> {
    let value = request.header("authorization")?.trim();
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim()).filter(|t| !t.is_empty())
}

/// Decode `message.data`: standard or URL-safe base64, padded or unpadded.
pub fn decode_data(data: &str) -> Option<Vec<u8>> {
    let cleaned: String = data.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return None;
    }
    URL_SAFE_NO_PAD
        .decode(cleaned.as_bytes())
        .or_else(|_| STANDARD.decode(cleaned.as_bytes()))
        .or_else(|_| URL_SAFE.decode(cleaned.as_bytes()))
        .or_else(|_| STANDARD_NO_PAD.decode(cleaned.as_bytes()))
        .ok()
}

/// The decoded mailbox notification in a wrapped Pub/Sub body.
pub fn decode_notification(body: &[u8]) -> Result<Notification, BodyError> {
    let wrapped: Wrapped = serde_json::from_slice(body).map_err(|_| BodyError::NotJson)?;
    let message = wrapped.message.ok_or(BodyError::Malformed)?;
    let data = message.data.as_deref().ok_or(BodyError::Malformed)?;
    let decoded = decode_data(data).ok_or(BodyError::Malformed)?;
    let notification: Notification =
        serde_json::from_slice(&decoded).map_err(|_| BodyError::Malformed)?;
    if notification.email_address.trim().is_empty() || notification.history_id.trim().is_empty() {
        return Err(BodyError::Malformed);
    }
    Ok(notification)
}

fn notification_message_id(body: &[u8]) -> Option<String> {
    let wrapped: Wrapped = serde_json::from_slice(body).ok()?;
    wrapped
        .message
        .and_then(|message| message.message_id)
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyError {
    /// The body is not JSON: the sender already proved itself, so it is told `415`.
    NotJson,
    /// A JSON body that is not a wrapped notification.
    Malformed,
}

fn verified_claims(
    trigger: &Trigger,
    request: &PushRequest,
    jwks: &Jwks,
) -> Result<(), Code> {
    let token = bearer_token(request).ok_or(Code::MissingToken)?;
    let audience = expected_audience(trigger, request).ok_or(Code::Audience)?;
    let service_account = service_account(trigger).ok_or(Code::Email)?;
    jwks.verify_cached(token, &audience, &service_account).map(|_| ())
}

async fn verified_claims_with_refresh(
    deps: &VizierDependencies,
    trigger: &Trigger,
    request: &PushRequest,
    jwks: &Jwks,
) -> Result<(), Code> {
    let token = bearer_token(request).ok_or(Code::MissingToken)?;
    let audience = expected_audience(trigger, request).ok_or(Code::Audience)?;
    let service_account = service_account(trigger).ok_or(Code::Email)?;
    if !jwks.has_cache() {
        // Fail closed on the first delivery; the fetch warms the cache for Pub/Sub's retry.
        let _ = jwks.refresh_after_floor(&deps.http, crate::time::now()).await;
        return Err(Code::UnknownKey);
    }
    jwks.verify(&deps.http, token, &audience, &service_account)
        .await
        .map(|_| ())
}

fn finish(
    body: &[u8],
    account: &str,
    wake: &Notify,
) -> Result<Intake, PushRefusal> {
    let notification = match decode_notification(body) {
        Ok(notification) => notification,
        Err(BodyError::NotJson) => return Err(PushRefusal::UnsupportedType),
        Err(BodyError::Malformed) => return Ok(Intake::Reject),
    };
    if account.trim().is_empty()
        || !notification
            .email_address
            .trim()
            .eq_ignore_ascii_case(account.trim())
    {
        return Ok(Intake::Reject);
    }
    let Some(message_id) = notification_message_id(body) else {
        return Ok(Intake::Reject);
    };
    wake.notify_one();
    Ok(Intake::Ignore {
        reason: REASON.to_string(),
        delivery_id: Some(message_id),
    })
}

/// Header-only authentication: signature, issuer, audience, service account and time.
pub fn authenticates_without_body(
    trigger: &Trigger,
    request: &PushRequest,
    jwks: &Jwks,
) -> bool {
    verified_claims(trigger, request, jwks).is_ok()
}

/// Handle one push without a database lookup (the kind's synchronous entry).
pub fn receive(
    trigger: &Trigger,
    request: &PushRequest,
    account: &str,
    jwks: &Jwks,
    wake: &Notify,
) -> Result<Intake, PushRefusal> {
    if verified_claims(trigger, request, jwks).is_err() {
        return Ok(Intake::Reject);
    }
    if request.body.len() > MAX_BODY_BYTES {
        return Err(PushRefusal::TooLarge);
    }
    finish(&request.body, account, wake)
}

/// Handle one push with the runtime handles: refresh keys and look up the connected account.
pub async fn receive_with_deps(
    deps: &VizierDependencies,
    trigger: &Trigger,
    request: &PushRequest,
    account: &str,
    jwks: &Jwks,
    wake: &Notify,
) -> Result<Intake, PushRefusal> {
    if let Err(code) = verified_claims_with_refresh(deps, trigger, request, jwks).await {
        tracing::debug!(trigger = %trigger.slug, reason = code.as_str(), "Google push refused");
        return Ok(Intake::Reject);
    }
    if request.body.len() > MAX_BODY_BYTES {
        return Err(PushRefusal::TooLarge);
    }
    finish(&request.body, account, wake)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
    use serde_json::json;

    use super::*;
    use crate::{
        schema::{OverlapPolicy, Requester},
        time::now,
    };

    const KID: &str = "test-key-1";
    const N: &str = "sZknVgufZIq2hyVFzQyuBOPNYBu4Zs-qUEBD4agfx5MJ_vXKrmN8-u9VpbCpiPw_b5evpzaH_IVfcGzgZB5CZRiSbt5BNkqnAKj0tWfAq8vX_u6GmcsMGDG4DGrXF4v264CklbqZbUn1ImgbpsrcxtCbEE3y9Y2wDmcinld32HywgHtY9bzPAyJTDhf-5GtwdNjzEJR6zjvaZqDRoZPaiG0J7Pd4GVllnilChHpoFqgBY0yGnY9SGOIsF_ftDPeUJrLILTs0HuhEdNIj2I1Ur0tq3SdeAFBgToLZbDTTqf0FRegC-UlRmlQLBtjo6Z0P3NHTXoRS4HGdJ2rPW-WBxQ";
    const E: &str = "AQAB";
    const AUDIENCE: &str = "https://example.test/api/v1/hooks/trg_1";
    const SERVICE_ACCOUNT: &str = "gmail-api-push@system.gserviceaccount.com";
    const ACCOUNT: &str = "person@example.com";

    fn pem() -> Vec<u8> {
        std::fs::read(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/google_test_key.pem"),
        )
        .unwrap()
    }

    fn trigger() -> Trigger {
        Trigger {
            id: "trg_1".into(),
            agent_id: "a".into(),
            slug: "mail".into(),
            kind: "google_workspace_gmail".into(),
            title: "Mail".into(),
            instruction: "Summarise".into(),
            settings: json!({
                "push_audience": AUDIENCE,
                "push_service_account": SERVICE_ACCOUNT
            }),
            requester: Requester::User("owner".into()),
            delivers_to: None,
            is_active: true,
            awaiting_approval: false,
            needs_attention: None,
            secret_held: false,
            overlap: OverlapPolicy::Wait,
            hourly_limit: Some(20),
            cooldown_secs: 0,
            triage: None,
            summary_hours: None,
            last_summary_at: None,
            created_at: now(),
            last_fired_at: None,
        }
    }

    fn jwt() -> String {
        let now = now().timestamp();
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(KID.into());
        encode(
            &header,
            &json!({
                "iss": "https://accounts.google.com",
                "aud": AUDIENCE,
                "email": SERVICE_ACCOUNT,
                "email_verified": true,
                "iat": now,
                "exp": now + 3600
            }),
            &EncodingKey::from_rsa_pem(&pem()).unwrap(),
        )
        .unwrap()
    }

    fn jwks() -> Jwks {
        let jwks = Jwks::new();
        jwks.with_keys(&[(KID, N, E)], now());
        jwks
    }

    fn wrapped(email: &str, message_id: &str, data_b64: Option<String>) -> Vec<u8> {
        let notification = json!({"emailAddress": email, "historyId": "987"});
        let data = data_b64.unwrap_or_else(|| {
            base64::engine::general_purpose::STANDARD.encode(notification.to_string())
        });
        serde_json::to_vec(&json!({
            "message": {"data": data, "messageId": message_id, "publishTime": "2026-12-12T08:31:02.114Z"},
            "subscription": "projects/p/subscriptions/gmail"
        }))
        .unwrap()
    }

    fn request(token: &str, body: Vec<u8>) -> PushRequest {
        PushRequest {
            headers: vec![
                ("authorization".into(), format!("Bearer {token}")),
                ("content-type".into(), "application/json".into()),
            ],
            body,
            path_secret: None,
            received_at: now(),
            base_url: None,
        }
    }

    #[test]
    fn a_valid_push_is_ignored_with_its_message_id_and_wakes_once() {
        let trigger = trigger();
        let jwks = jwks();
        let wake = Notify::new();
        let req = request(&jwt(), wrapped(ACCOUNT, "1353", None));
        let intake = receive(&trigger, &req, ACCOUNT, &jwks, &wake).unwrap();
        assert_eq!(
            intake,
            Intake::Ignore {
                reason: REASON.into(),
                delivery_id: Some("1353".into())
            }
        );
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            assert!(tokio::time::timeout(Duration::from_millis(100), wake.notified()).await.is_ok());
            assert!(tokio::time::timeout(Duration::from_millis(50), wake.notified()).await.is_err());
        });
    }

    #[test]
    fn url_safe_unpadded_base64_is_accepted_too() {
        let trigger = trigger();
        let jwks = jwks();
        let wake = Notify::new();
        let notification = json!({"emailAddress": ACCOUNT, "historyId": "987"}).to_string();
        let url_safe = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(notification.as_bytes());
        let std_b64 = base64::engine::general_purpose::STANDARD.encode(notification.as_bytes());
        for data in [url_safe, std_b64] {
            let req = request(&jwt(), wrapped(ACCOUNT, "m1", Some(data)));
            assert!(matches!(
                receive(&trigger, &req, ACCOUNT, &jwks, &wake),
                Ok(Intake::Ignore { .. })
            ));
        }
    }

    #[test]
    fn a_malformed_body_or_wrong_mailbox_is_refused() {
        let trigger = trigger();
        let jwks = jwks();
        let wake = Notify::new();
        let garbage = request(&jwt(), b"not json".to_vec());
        assert_eq!(
            receive(&trigger, &garbage, ACCOUNT, &jwks, &wake),
            Err(PushRefusal::UnsupportedType)
        );
        let shape = request(&jwt(), br#"{"message":{}}"#.to_vec());
        assert_eq!(receive(&trigger, &shape, ACCOUNT, &jwks, &wake), Ok(Intake::Reject));
        let wrong = request(&jwt(), wrapped("other@example.com", "m1", None));
        assert_eq!(receive(&trigger, &wrong, ACCOUNT, &jwks, &wake), Ok(Intake::Reject));
    }

    #[test]
    fn a_bad_token_is_refused_before_the_body_is_read() {
        let trigger = trigger();
        let jwks = jwks();
        let wake = Notify::new();
        let req = request("not-a-jwt", wrapped(ACCOUNT, "m1", None));
        assert_eq!(receive(&trigger, &req, ACCOUNT, &jwks, &wake), Ok(Intake::Reject));
        let huge = request("not-a-jwt", vec![b'x'; MAX_BODY_BYTES + 1]);
        assert_eq!(
            receive(&trigger, &huge, ACCOUNT, &jwks, &wake),
            Ok(Intake::Reject),
            "an unauthenticated oversized body is the same miss, not 413"
        );
        let ok_huge = request(&jwt(), vec![b'x'; MAX_BODY_BYTES + 1]);
        assert_eq!(
            receive(&trigger, &ok_huge, ACCOUNT, &jwks, &wake),
            Err(PushRefusal::TooLarge)
        );
    }

    #[tokio::test]
    async fn header_only_authentication_needs_no_body() {
        let base_trigger = trigger();
        let jwks = jwks();
        let req = request(&jwt(), Vec::new());
        assert!(authenticates_without_body(&base_trigger, &req, &jwks));
        let wrong = request("nope", Vec::new());
        assert!(!authenticates_without_body(&base_trigger, &wrong, &jwks));

        // The default audience is the trigger's own hook address.
        let mut settings_trigger = trigger();
        settings_trigger.settings = json!({"push_service_account": SERVICE_ACCOUNT});
        let now = now().timestamp();
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(KID.into());
        let token = encode(
            &header,
            &json!({
                "iss": "accounts.google.com",
                "aud": "http://127.0.0.1:8080/api/v1/hooks/trg_1",
                "email": SERVICE_ACCOUNT,
                "email_verified": true,
                "iat": now,
                "exp": now + 3600
            }),
            &EncodingKey::from_rsa_pem(&pem()).unwrap(),
        )
        .unwrap();
        let mut req = request(&token, Vec::new());
        req.base_url = Some("http://127.0.0.1:8080".into());
        assert!(authenticates_without_body(&settings_trigger, &req, &jwks));
    }
}
