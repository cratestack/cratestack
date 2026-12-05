//! `CratestackError::with_details`: details on every variant that can show
//! them, none on the ones that must not, the size bound, both wire shapes.

use serde_json::json;

use super::*;
use crate::rpc::{RpcErrorBody, rpc_code};

#[test]
fn details_keep_the_status_code_and_message() {
    let error = CratestackError::Validation("bad".into()).with_details(json!({"at": 3}));
    assert_eq!(error.code(), "VALIDATION_ERROR");
    assert_eq!(error.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error.public_message(), "bad");
    assert_eq!(rpc_code(&error), "invalid_argument");
    assert!(matches!(error.peel(), CratestackError::Validation(_)));
}

#[test]
fn rpc_body_and_rest_envelope_carry_the_details() {
    let error = CratestackError::Conflict("taken".into()).with_details(json!({"rule": "unique"}));
    let body = RpcErrorBody::from_cratestack(&error);
    assert_eq!(body.code, "conflict");
    assert_eq!(body.details, Some(json!({"rule": "unique"})));
    let response = error.into_response();
    assert_eq!(response.code, "CONFLICT");
    assert_eq!(
        response.details,
        Some(crate::Value::from_plain_json(json!({"rule": "unique"})))
    );
}

#[test]
fn an_error_without_details_encodes_as_before() {
    let error = CratestackError::NotFound("gone".into());
    assert_eq!(RpcErrorBody::from_cratestack(&error).details, None);
    let json = serde_json::to_value(RpcErrorBody::from_cratestack(&error)).unwrap();
    assert_eq!(json, json!({"code": "not_found", "message": "gone"}));
}

#[test]
fn a_second_call_replaces_the_first() {
    let error = CratestackError::BadRequest("x".into())
        .with_details(json!({"a": 1}))
        .with_details(json!({"b": 2}));
    assert_eq!(error.public_details(), Some(&json!({"b": 2})));
}

#[test]
fn operator_only_errors_ignore_details_and_never_leak() {
    let secret = "pan = 4111-1111-1111-1111";
    for error in [
        CratestackError::Internal(secret.into()),
        CratestackError::Database(secret.into()),
        CratestackError::Codec(secret.into()),
    ] {
        let error = error.with_details(json!({"rule": "r"}));
        assert!(error.public_details().is_none());
        let body = RpcErrorBody::from_cratestack(&error);
        assert_eq!(body.details, None);
        assert!(!serde_json::to_string(&body).unwrap().contains("4111"));
        assert_eq!(error.into_response().details, None);
    }
}

#[test]
fn details_over_the_bound_are_dropped_and_the_error_is_unchanged() {
    let big = json!({"blob": "x".repeat(MAX_ERROR_DETAILS_BYTES)});
    let error = CratestackError::Validation("bad".into()).with_details(big);
    assert!(error.public_details().is_none());
    assert!(matches!(error, CratestackError::Validation(_)));
    let kept = CratestackError::Validation("bad".into())
        .with_details(json!({"a": 1}))
        .with_details(json!({"blob": "x".repeat(MAX_ERROR_DETAILS_BYTES)}));
    assert_eq!(kept.public_details(), Some(&json!({"a": 1})));
}

#[test]
fn null_details_are_dropped() {
    let error = CratestackError::NotFound("n".into()).with_details(json!(null));
    assert!(matches!(error, CratestackError::NotFound(_)));
}

#[test]
fn an_auth_error_becomes_a_refusal_with_the_details() {
    let error = CratestackError::Forbidden("no".into()).with_details(json!({"rule": "r"}));
    assert!(matches!(error, CratestackError::AuthRefused(_)));
    assert_eq!(error.status_code(), StatusCode::FORBIDDEN);
    let body = RpcErrorBody::from_cratestack(&error);
    assert_eq!(body.code, "permission_denied");
    assert_eq!(body.details, Some(json!({"rule": "r"})));
}

#[test]
fn a_stream_end_keeps_its_own_details() {
    let end = StreamEndNotice::new(StreamEndReason::CredentialExpired).into_error();
    let kept = end.with_details(json!({"x": 1}));
    let body = RpcErrorBody::from_cratestack(&kept);
    assert_eq!(body.details, Some(json!({"reason": "credential_expired"})));
}

#[test]
fn a_typed_conflict_keeps_its_sqlstate_under_details() {
    let info = DbErrorInfo::new("serialization").with_sqlstate("40001");
    let error = CratestackError::ConflictTyped(info).with_details(json!({"a": 1}));
    assert_eq!(error.db_sqlstate(), Some("40001"));
    assert_eq!(error.code(), "CONFLICT");
}
