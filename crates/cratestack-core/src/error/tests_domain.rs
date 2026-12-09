//! `DomainError`: what construction refuses, how the error reads through
//! `CratestackError`, and both wire forms (the RPC body's and the REST
//! envelope's `domainError` member) read back, over JSON and CBOR.

use serde_json::json;

use super::*;
use crate::rpc::{RpcErrorBody, rpc_code, rpc_code_for_status};

const BODY: &str = r#"{"error":{"code":"customer_service_window_closed","message":"More than 24 hours since the customer's last message: send a template.","retryable":false,"graph":{"code":131047,"subcode":null}}}"#;

fn window_closed() -> DomainError {
    DomainError::json(410, "customer_service_window_closed", BODY).expect("valid")
}

#[test]
fn construction_refuses_non_error_statuses() {
    for status in [100, 200, 204, 302, 399, 600, 999] {
        assert_eq!(
            DomainError::json(status, "c", "{}"),
            Err(DomainErrorInvalid::Status(status))
        );
    }
    for status in [400, 410, 413, 428, 502, 504, 599] {
        assert!(DomainError::json(status, "c", "{}").is_ok(), "{status}");
    }
}

#[test]
fn construction_refuses_bad_codes_content_types_and_bodies() {
    for code in ["", "has space", "new\nline", "é", "x".repeat(129).as_str()] {
        assert_eq!(
            DomainError::json(400, code, "{}"),
            Err(DomainErrorInvalid::Code)
        );
    }
    assert!(DomainError::json(400, "a.b:c-d_9", "{}").is_ok());
    for content_type in ["", "json", "/json", "application/", "text/plain\r\nx: y"] {
        assert_eq!(
            DomainError::new(400, "c", content_type, "{}"),
            Err(DomainErrorInvalid::ContentType)
        );
    }
    assert!(DomainError::new(400, "c", "text/plain; charset=utf-8", "x").is_ok());
    assert_eq!(
        DomainError::json(400, "c", vec![0xff, 0xfe]),
        Err(DomainErrorInvalid::BodyNotUtf8)
    );
    assert_eq!(
        DomainError::json(400, "c", vec![b' '; MAX_DOMAIN_ERROR_BODY_BYTES + 1]),
        Err(DomainErrorInvalid::BodyTooLarge {
            limit: MAX_DOMAIN_ERROR_BODY_BYTES
        })
    );
}

#[test]
fn headers_refuse_framing_and_the_marker() {
    let domain = window_closed()
        .with_header("Retry-After", "30")
        .expect("valid");
    assert_eq!(
        domain.headers(),
        [("retry-after".to_owned(), "30".to_owned())]
    );
    for name in [
        "Content-Type",
        "content-length",
        DOMAIN_ERROR_HEADER,
        "bad name",
    ] {
        assert!(window_closed().with_header(name, "x").is_err(), "{name}");
    }
    assert!(window_closed().with_header("x-a", "line\nbreak").is_err());
}

#[test]
fn the_error_keeps_the_status_and_never_shows_the_body() {
    let error = window_closed().into_error();
    assert_eq!(error.status_code(), StatusCode::GONE);
    assert_eq!(error.code(), "DOMAIN_ERROR");
    assert_eq!(error.public_message(), "Gone");
    assert_eq!(error.detail(), Some("customer_service_window_closed"));
    assert_eq!(rpc_code(&error), "not_found");
    assert!(error.is_idempotency_replayable());
    for shown in [error.to_string(), format!("{error:?}")] {
        assert!(!shown.contains("24 hours"), "{shown}");
        assert!(shown.contains("customer_service_window_closed"), "{shown}");
    }
    let still = window_closed().into_error().with_details(json!({"x": 1}));
    assert_eq!(still.domain_error(), Some(&window_closed()));
}

#[test]
fn the_rpc_body_carries_the_member_over_json_and_cbor() {
    let body = RpcErrorBody::from_cratestack(&window_closed().into_error());
    assert_eq!(body.code, "not_found");
    assert_eq!(body.message, "Gone");
    let json = serde_json::to_vec(&body).expect("json");
    let read: RpcErrorBody = serde_json::from_slice(&json).expect("json back");
    assert_eq!(read.domain_error(), Some(window_closed()));
    let cbor = minicbor_serde::to_vec(&body).expect("cbor");
    let read: RpcErrorBody = minicbor_serde::from_slice(&cbor).expect("cbor back");
    let domain = read.domain_error().expect("member");
    assert_eq!(domain.body_bytes(), BODY.as_bytes());
    assert_eq!(domain.status().as_u16(), 410);
}

#[test]
fn the_envelope_carries_the_member_and_a_refusal_cannot_forge_it() {
    let envelope = window_closed().into_error().into_response();
    assert_eq!(envelope.code, "DOMAIN_ERROR");
    let json = serde_json::to_vec(&envelope).expect("json");
    let read: CratestackErrorResponse = serde_json::from_slice(&json).expect("back");
    assert_eq!(read.domain_error(), Some(window_closed()));
    let forged = AuthRefusal::unauthenticated("no").with_member(
        DOMAIN_ERROR_MEMBER,
        crate::Value::from_plain_json(json!({})),
    );
    assert!(forged.members().is_empty());
}

#[test]
fn a_rest_answer_is_read_back_from_its_marker() {
    let headers = [
        ("Content-Type", "application/json"),
        ("Cratestack-Domain-Error", "c"),
    ];
    let domain = DomainError::from_http_headers(422, headers, b"{\"a\":1}").expect("marked");
    assert_eq!((domain.code(), domain.body()), ("c", "{\"a\":1}"));
    assert!(DomainError::from_http_headers(422, [("content-type", "x/y")], b"{}").is_none());
    assert!(DomainError::from_member(&json!({"status": 200, "code": "c"})).is_none());
}

#[test]
fn statuses_map_to_rpc_codes() {
    for (status, code) in [
        (401, "unauthenticated"),
        (403, "permission_denied"),
        (404, "not_found"),
        (405, "invalid_argument"),
        (409, "conflict"),
        (410, "not_found"),
        (413, "invalid_argument"),
        (422, "invalid_argument"),
        (428, "failed_precondition"),
        (429, "resource_exhausted"),
        (500, "internal"),
        (502, "internal"),
        (503, "unavailable"),
        (504, "unavailable"),
    ] {
        assert_eq!(rpc_code_for_status(status), code, "{status}");
    }
}
