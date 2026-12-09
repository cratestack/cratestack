//! A domain error through every server-side encoder: REST answers the
//! application's status and bytes exactly, whatever codec the router has and
//! whatever `Accept` says; the RPC binding carries it whole in the
//! `domainError` member of its error body, unary and as a batch frame.

use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;
use cratestack_core::rpc::RpcErrorBody;
use cratestack_core::{
    CratestackCodec, CratestackError, DOMAIN_ERROR_HEADER, DomainError, RouteTransportCapabilities,
};

const BODY: &str = r#"{"error":{"code":"customer_service_window_closed","message":"More than 24 hours since the customer's last message: send a template.","retryable":false,"may_have_been_sent":false,"field":null,"step":null,"resumable":null,"graph":{"code":131047,"subcode":null,"fbtrace_id":"AbCdEf","details":"…"},"request_id":"req_01J8Z6Q4M3"}}"#;

const CAPABILITIES: RouteTransportCapabilities = RouteTransportCapabilities {
    request_types: &["application/cbor", "application/json"],
    response_types: &["application/cbor", "application/json"],
    default_response_type: "application/cbor",
    supports_sequence_response: true,
};

fn window_closed() -> CratestackError {
    DomainError::json(410, "customer_service_window_closed", BODY)
        .and_then(|domain| domain.with_header("Retry-After", "60"))
        .expect("valid domain error")
        .into_error()
}

fn accept(value: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(header::ACCEPT, HeaderValue::from_str(value).unwrap());
    headers
}

fn header_of<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
    response.headers().get(name).and_then(|v| v.to_str().ok())
}

async fn bytes(response: Response) -> Vec<u8> {
    axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body")
        .to_vec()
}

async fn assert_raw(response: Response) {
    assert_eq!(response.status(), StatusCode::GONE);
    assert_eq!(
        header_of(&response, "content-type"),
        Some("application/json")
    );
    assert_eq!(
        header_of(&response, DOMAIN_ERROR_HEADER),
        Some("customer_service_window_closed")
    );
    assert_eq!(header_of(&response, "retry-after"), Some("60"));
    assert_eq!(bytes(response).await, BODY.as_bytes());
}

#[tokio::test]
async fn rest_answers_the_status_and_the_bytes_whatever_the_codec() {
    for accept_value in ["application/cbor", "application/json"] {
        let headers = accept(accept_value);
        let result: Result<(), _> = Err(window_closed());
        assert_raw(crate::encode_transport_result_with_status_for(
            &CborCodec,
            &headers,
            &CAPABILITIES,
            StatusCode::OK,
            result,
        ))
        .await;
    }
    assert_raw(crate::encode_codec_result::<_, ()>(
        &JsonCodec,
        Err(window_closed()),
    ))
    .await;
    let sequence: Result<Vec<u8>, _> = Err(window_closed());
    assert_raw(crate::encode_transport_sequence_result_with_status_for(
        &CborCodec,
        &accept("application/cbor-seq"),
        &CAPABILITIES,
        StatusCode::OK,
        sequence,
    ))
    .await;
    let middleware = crate::middleware_error::middleware_error_response(
        &HeaderMap::new(),
        "/api/procedures/send",
        window_closed(),
    );
    assert_raw(middleware).await;
}

async fn assert_rpc_body(response: Response, codec: &impl CratestackCodec) {
    assert_eq!(response.status(), StatusCode::GONE);
    assert_eq!(header_of(&response, "retry-after"), Some("60"));
    assert_eq!(header_of(&response, DOMAIN_ERROR_HEADER), None);
    let body: RpcErrorBody = codec.decode(&bytes(response).await).expect("rpc body");
    assert_eq!(
        (body.code.as_str(), body.message.as_str()),
        ("not_found", "Gone")
    );
    let domain = body.domain_error().expect("domainError member");
    assert_eq!(domain.status(), StatusCode::GONE);
    assert_eq!(domain.code(), "customer_service_window_closed");
    assert_eq!(domain.body_bytes(), BODY.as_bytes());
}

#[tokio::test]
async fn rpc_carries_the_handler_answer_whole_in_its_error_body() {
    let headers = accept("application/cbor");
    let handler = crate::encode_transport_result_with_status_for::<_, ()>(
        &CborCodec,
        &headers,
        &CAPABILITIES,
        StatusCode::OK,
        Err(window_closed()),
    );
    let converted = crate::rpc::convert_handler_error_response(handler, &CborCodec, &headers).await;
    assert_rpc_body(converted, &CborCodec).await;

    let direct = crate::rpc::encode_rpc_error(&JsonCodec, &HeaderMap::new(), &window_closed());
    assert_rpc_body(direct, &JsonCodec).await;
    let middleware = crate::middleware_error::middleware_error_response(
        &accept("application/json"),
        "/rpc/procedure.send",
        window_closed(),
    );
    assert_rpc_body(middleware, &JsonCodec).await;
}

#[tokio::test]
async fn a_batch_frame_carries_the_member() {
    let headers = accept("application/cbor");
    let handler = crate::encode_transport_result_with_status_for::<_, ()>(
        &CborCodec,
        &headers,
        &CAPABILITIES,
        StatusCode::OK,
        Err(window_closed()),
    );
    let converted = crate::rpc::convert_handler_error_response(handler, &CborCodec, &headers).await;
    let frame = crate::rpc::response_to_frame(7, converted, &CborCodec, &headers).await;
    let error = frame.error.expect("error frame");
    let domain = error.domain_error().expect("domainError member");
    assert_eq!((domain.status().as_u16(), domain.body()), (410, BODY));
}
