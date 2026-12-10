//! Which requests take the streamed form, and which routers can serve it.

use axum::body::Body;
use axum::http::{HeaderMap, header};
use cratestack_codec_json::JsonCodec;

use super::super::{cbor_frame_headers, is_cbor_seq_batch, serve_cbor_seq_batch};
use super::echo;

#[tokio::test]
async fn a_router_without_a_cbor_codec_refuses_before_reading() {
    let refused = serve_cbor_seq_batch(&JsonCodec, Body::empty(), echo(std::sync::Arc::default()));
    assert!(matches!(
        refused,
        Err(cratestack_core::CratestackError::UnsupportedMediaType(_))
    ));
}

#[test]
fn only_the_cbor_seq_content_type_selects_the_streamed_form() {
    let with = |value: &str| {
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_TYPE, value.parse().unwrap());
        headers
    };
    assert!(is_cbor_seq_batch(&with("application/cbor-seq")));
    assert!(is_cbor_seq_batch(&with(
        "Application/CBOR-Seq; charset=binary"
    )));
    assert!(!is_cbor_seq_batch(&with("application/cbor")));
    assert!(!is_cbor_seq_batch(&with("application/json")));
    assert!(!is_cbor_seq_batch(&HeaderMap::new()));
    let frame = cbor_frame_headers(&with("application/cbor-seq"));
    assert_eq!(frame[header::CONTENT_TYPE], "application/cbor");
    assert_eq!(frame[header::ACCEPT], "application/cbor");
}
