//! A domain error decoded from hand-built answers shaped exactly as the
//! server writes them: REST raw and marked, an RPC unary body, a batch frame,
//! a subscription `err` frame, and the FFI wire.

use std::collections::HashMap;
use std::marker::PhantomData;

use cratestack_codec_cbor::CborCodec;
use cratestack_core::rpc::{RpcErrorBody, RpcResponseFrame};
use cratestack_core::{CratestackCodec, DOMAIN_ERROR_HEADER, DomainError};

use crate::client::decode::{decode_typed_response, remote_error_from_response};
use crate::error::ClientError;
use crate::rpc::batch_call::BatchHandle;
use crate::rpc::batch_results::BatchResults;
use crate::rpc::error::{RpcClientError, decode_rpc_unary_response};
use crate::runtime::wire::{
    RuntimeErrorCode, RuntimeErrorWire, RuntimeHeader, RuntimeResponseWire,
};
use crate::subscription::rpc_error_to_client;

const BODY: &str = r#"{"error":{"code":"customer_service_window_closed","retryable":false,"graph":{"code":131047}}}"#;

fn header(name: &str, value: &str) -> RuntimeHeader {
    RuntimeHeader {
        name: name.to_owned(),
        value: value.to_owned(),
    }
}

fn domain() -> DomainError {
    DomainError::json(410, "customer_service_window_closed", BODY).expect("valid")
}

fn answer(headers: Vec<RuntimeHeader>, body: Vec<u8>) -> RuntimeResponseWire {
    RuntimeResponseWire {
        status_code: 410,
        headers,
        body,
    }
}

fn assert_domain(found: Option<&DomainError>) {
    let found = found.expect("a domain error");
    assert_eq!(found.status().as_u16(), 410);
    assert_eq!(found.code(), "customer_service_window_closed");
    assert_eq!(found.content_type(), "application/json");
    assert_eq!(found.body_bytes(), BODY.as_bytes());
}

#[test]
fn a_marked_rest_answer_is_a_domain_error() {
    let raw = answer(
        vec![
            header("Content-Type", "application/json"),
            header("Cratestack-Domain-Error", "customer_service_window_closed"),
        ],
        BODY.as_bytes().to_vec(),
    );
    let error = decode_typed_response::<_, ()>(&CborCodec, &raw).unwrap_err();
    assert_domain(error.domain_error());
    assert_domain(remote_error_from_response(&CborCodec, &raw).domain_error());
    // Without the marker the same body is what it always was.
    let unmarked = answer(
        vec![header("content-type", "application/json")],
        BODY.into(),
    );
    let error = remote_error_from_response(&CborCodec, &unmarked);
    assert!(matches!(error, ClientError::Remote { error: None, .. }));
}

#[test]
fn an_rpc_unary_body_is_a_domain_error() {
    let body = RpcErrorBody::from_cratestack(&domain().into_error());
    let raw = answer(
        vec![header("content-type", "application/cbor")],
        CborCodec.encode(&body).expect("encode"),
    );
    let error = decode_rpc_unary_response::<_, ()>(&CborCodec, &raw).unwrap_err();
    assert_domain(error.domain_error());
    assert!(!error.to_string().contains("retryable"), "{error}");
}

#[test]
fn a_batch_frame_and_a_subscription_frame_are_domain_errors() {
    let body = RpcErrorBody::from_cratestack(&domain().into_error());
    let frame = RpcResponseFrame {
        id: 1,
        output: None,
        error: Some(body.clone()),
    };
    let mut results = BatchResults::new(
        CborCodec,
        "application/cbor".to_owned(),
        HashMap::from([(1, frame)]),
        HashMap::new(),
    );
    let handle = BatchHandle::<()> {
        id: 1,
        _output: PhantomData,
    };
    let error = results.take(handle).unwrap_err();
    assert!(matches!(error, RpcClientError::Domain(_)));
    assert_domain(error.domain_error());
    assert_domain(rpc_error_to_client(body).domain_error());
}

#[test]
fn the_ffi_wire_carries_the_exact_bytes() {
    let wire = RuntimeErrorWire::from(ClientError::Domain(domain()));
    assert_eq!(wire.code, RuntimeErrorCode::Remote);
    assert_eq!(wire.http_status, Some(410));
    assert_eq!(
        wire.remote_code.as_deref(),
        Some("customer_service_window_closed")
    );
    assert_eq!(wire.remote_body.as_deref(), Some(BODY.as_bytes()));
    assert!(!wire.message.contains("retryable"));
    assert!(DOMAIN_ERROR_HEADER.eq_ignore_ascii_case("Cratestack-Domain-Error"));
}
