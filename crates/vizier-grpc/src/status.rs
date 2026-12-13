//! `ServiceError` as a gRPC status.
//!
//! The code says what kind of failure it was; the REST JSON envelope (`status`, `message`,
//! `code`, `data`) rides along as binary metadata, so a gRPC client reads `capability_unavailable`,
//! `token_in_use` and the rest exactly as a REST client does.

use tonic::{Code, Status, metadata::MetadataValue};
use vizier_core::service::ServiceError;

/// The binary metadata key holding the JSON envelope.
pub const ERROR_METADATA: &str = "vizier-error-bin";

/// The gRPC code for a service error.
pub fn code(e: &ServiceError) -> Code {
    match e {
        ServiceError::Unauthorized(_) => Code::Unauthenticated,
        ServiceError::Forbidden(_) | ServiceError::MissingPermission { .. } => Code::PermissionDenied,
        ServiceError::NotFound(_) | ServiceError::Gone { .. } => Code::NotFound,
        // An `Invalid` carries its own HTTP status; its code follows that status.
        ServiceError::Invalid { status, .. } => match *status {
            401 => Code::Unauthenticated,
            403 => Code::PermissionDenied,
            404 | 410 => Code::NotFound,
            409 => Code::AlreadyExists,
            413 | 429 => Code::ResourceExhausted,
            416 => Code::OutOfRange,
            422 => Code::FailedPrecondition,
            503 => Code::Unavailable,
            s if s >= 500 => Code::Internal,
            _ => Code::InvalidArgument,
        },
        ServiceError::Conflict { .. } => Code::AlreadyExists,
        ServiceError::Unprocessable { .. } => Code::FailedPrecondition,
        ServiceError::TooLarge(_) | ServiceError::RateLimited(_) => Code::ResourceExhausted,
        ServiceError::Unavailable(_) => Code::Unavailable,
        ServiceError::Internal(_) => Code::Internal,
    }
}

/// The status a handler returns for `e`, with the REST envelope in [`ERROR_METADATA`].
pub fn status(e: &ServiceError) -> Status {
    let (_, envelope) = vizier_http::error::envelope(e);
    with_envelope(code(e), e.message(), &envelope)
}

/// A status carrying `envelope`, for failures that start outside the service layer (a request
/// that does not convert, a missing credential) so they look like the REST answer too.
pub fn with_envelope(code: Code, message: &str, envelope: &serde_json::Value) -> Status {
    let mut status = Status::new(code, message);
    match serde_json::to_vec(envelope) {
        Ok(bytes) => {
            status
                .metadata_mut()
                .insert_bin(ERROR_METADATA, MetadataValue::from_bytes(&bytes));
        }
        Err(e) => tracing::warn!("couldn't encode an error envelope: {e}"),
    }
    status
}

/// The REST envelope a status carries, if any: what a client (or the conformance harness) reads.
pub fn envelope(status: &Status) -> Option<serde_json::Value> {
    let value = status.metadata().get_bin(ERROR_METADATA)?;
    let bytes = value.to_bytes().ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn check(e: ServiceError, code: Code, http: u16) {
        let s = status(&e);
        assert_eq!(s.code(), code, "{e:?}");
        assert_eq!(s.message(), e.message());
        let env = envelope(&s).expect("the envelope rides along");
        assert_eq!(env, vizier_http::error::envelope(&e).1);
        assert_eq!(env["status"], json!(http));
    }

    #[test]
    fn unauthorized_is_unauthenticated() {
        check(ServiceError::Unauthorized("who?".into()), Code::Unauthenticated, 401);
    }

    #[test]
    fn forbidden_and_missing_permission_are_permission_denied() {
        check(ServiceError::Forbidden("no".into()), Code::PermissionDenied, 403);
        check(
            ServiceError::MissingPermission { permission: "roles:manage".into(), message: "needs roles".into() },
            Code::PermissionDenied,
            403,
        );
    }

    #[test]
    fn not_found_and_gone_are_not_found() {
        check(ServiceError::NotFound("nope".into()), Code::NotFound, 404);
        let gone = ServiceError::Gone { code: "attach_removed".into(), message: "gone".into() };
        check(gone.clone(), Code::NotFound, 410);
        assert_eq!(envelope(&status(&gone)).unwrap()["code"], json!("attach_removed"));
    }

    #[test]
    fn invalid_is_invalid_argument() {
        check(ServiceError::invalid("bad"), Code::InvalidArgument, 400);
        check(
            ServiceError::Invalid { status: 400, message: "bad".into(), code: Some("bad_name".into()) },
            Code::InvalidArgument,
            400,
        );
    }

    #[test]
    fn conflict_is_already_exists_with_its_data() {
        let e = ServiceError::Conflict {
            message: "in use".into(),
            code: Some("token_in_use".into()),
            data: Some(json!({ "agent_id": "a" })),
        };
        check(e.clone(), Code::AlreadyExists, 409);
        let env = envelope(&status(&e)).unwrap();
        assert_eq!((env["code"].clone(), env["data"]["agent_id"].clone()), (json!("token_in_use"), json!("a")));
    }

    #[test]
    fn unprocessable_is_failed_precondition() {
        let e = ServiceError::Unprocessable {
            code: "capability_unavailable".into(),
            message: "not in this build".into(),
            data: json!({ "capability": "addon/docker", "flag": "addon-docker" }),
        };
        check(e.clone(), Code::FailedPrecondition, 422);
        assert_eq!(envelope(&status(&e)).unwrap()["data"]["flag"], json!("addon-docker"));
    }

    #[test]
    fn too_large_and_rate_limited_are_resource_exhausted() {
        check(ServiceError::TooLarge("big".into()), Code::ResourceExhausted, 413);
        check(ServiceError::RateLimited("slow down".into()), Code::ResourceExhausted, 429);
    }

    #[test]
    fn unavailable_is_unavailable() {
        check(ServiceError::Unavailable("later".into()), Code::Unavailable, 503);
    }

    #[test]
    fn internal_is_internal() {
        check(ServiceError::Internal("boom".into()), Code::Internal, 500);
    }
}
