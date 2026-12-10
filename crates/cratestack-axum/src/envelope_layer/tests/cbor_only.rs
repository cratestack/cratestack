//! `CborOnlyLayer` in front of the envelope layer: its unsigned refusals are
//! CBOR even for a caller that asks for JSON.

use http::{Method, StatusCode, header};

use super::fixtures::{Hits, rpc_router};
use super::support::*;
use crate::cbor_only::CborOnlyLayer;
use crate::envelope_layer::{EnvelopeLayer, EnvelopeMode};

fn router(hits: &Hits) -> axum::Router {
    let layer = EnvelopeLayer::builder(server_envelope(), AUDIENCE, CONTRACTS)
        .policy(EnvelopeMode::Required)
        .rpc("")
        .build()
        .expect("layer");
    rpc_router(layer, hits).layer(CborOnlyLayer::new())
}

#[tokio::test]
async fn an_unsigned_call_asking_for_json_is_refused_in_cbor() {
    let hits = Hits::default();
    let mut request = plain_request(Method::POST, "/rpc/procedure.notify", PAYLOAD);
    request.headers_mut().insert(
        header::ACCEPT,
        "application/json, application/cbor".parse().unwrap(),
    );
    let answer = send(&router(&hits), request).await;
    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    assert_eq!(answer.content_type(), "application/cbor");
    assert_eq!(error_code(&answer.body), "unauthenticated");
    assert_eq!(hits.get(), 0);
}

#[tokio::test]
async fn a_json_body_never_reaches_the_envelope() {
    let hits = Hits::default();
    let mut request = plain_request(Method::POST, "/rpc/procedure.notify", PAYLOAD);
    request
        .headers_mut()
        .insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    let answer = send(&router(&hits), request).await;
    assert_eq!(answer.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(answer.content_type(), "application/cbor");
    assert_eq!(hits.get(), 0);
}
