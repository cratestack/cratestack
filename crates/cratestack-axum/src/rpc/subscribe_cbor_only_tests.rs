use axum::body::to_bytes;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use cratestack_codec_cbor::CborCodec;
use cratestack_core::rpc::RpcErrorBody;
use cratestack_core::{CratestackCodec, CratestackError};

use axum::http::Extensions;

use super::*;

fn accept(value: &'static str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(header::ACCEPT, HeaderValue::from_static(value));
    headers
}

#[test]
fn only_the_cbor_sequence_binding_is_negotiated() {
    for value in [
        "application/cbor-seq",
        "*/*",
        "text/event-stream, application/cbor-seq",
    ] {
        assert_eq!(
            negotiate_cbor_only_subscribe_binding(&accept(value)).unwrap(),
            SubscribeBinding::CborSeq,
            "{value}"
        );
    }
    for value in ["text/event-stream", "application/json"] {
        let error = negotiate_cbor_only_subscribe_binding(&accept(value)).unwrap_err();
        assert_eq!(error.status_code(), StatusCode::NOT_ACCEPTABLE, "{value}");
    }
    assert!(negotiate_cbor_only_subscribe_binding(&HeaderMap::new()).is_err());
}

#[tokio::test]
async fn a_refusal_is_cbor_with_its_own_status_and_challenge() {
    let response =
        encode_cbor_only_subscribe_error(&CratestackError::Unauthorized("sign in".into()));
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/cbor");
    let vary: Vec<_> = response.headers().get_all(header::VARY).iter().collect();
    assert_eq!(vary, ["Accept"]);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body: RpcErrorBody = CborCodec.decode(&body).expect("CBOR");
    assert_eq!(body.code, "unauthenticated");
}

#[tokio::test]
async fn a_failed_open_is_a_cbor_refusal() {
    let response = serve_cbor_only_subscription::<u8, _>(
        SubscribeBinding::CborSeq,
        &Extensions::new(),
        None,
        async { Err(CratestackError::Forbidden("no".into())) },
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/cbor");
}
