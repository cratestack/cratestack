//! The composite envelope through the layer, over REST and RPC: a Sign1
//! request is answered with Sign1 and a Mac0 request with Mac0, each
//! verified by the matching client (cratestack#1078).

use cratestack_cose::request_digest;
use http::{Method, StatusCode, header};

use super::composite_support::*;
use super::fixtures::{Hits, REST_ROUTES, rest_router, rpc_router};
use super::support::*;
use crate::envelope_layer::{EnvelopeLayer, EnvelopeMode};

fn layer() -> EnvelopeLayer {
    EnvelopeLayer::builder(composite(), AUDIENCE, CONTRACTS)
        .policy(EnvelopeMode::Required)
        .rest("", &REST_ROUTES)
        .build()
        .expect("the composite is a valid layer envelope")
}

fn request(method: Method, uri: &str, body: bytes::Bytes, media: &str) -> axum::extract::Request {
    let mut req = cose_request(method, uri, body);
    req.headers_mut()
        .insert(header::CONTENT_TYPE, media.parse().expect("value"));
    req.headers_mut()
        .insert(header::ACCEPT, media.parse().expect("value"));
    req
}

#[tokio::test]
async fn a_sign1_request_is_answered_with_sign1() {
    let hits = Hits::default();
    let call = Call::new(Method::POST, "/widgets", &[]);
    let sealed = seal(&sign1_client(), &call, PAYLOAD).await;
    let answer = send(
        &rest_router(layer(), &hits),
        request(Method::POST, "/widgets", sealed.clone(), SIGN1),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.content_type(), SIGN1);
    assert_eq!(answer.seen("x-seen-principal"), CLIENT_PRINCIPAL);
    assert_eq!(answer.seen("x-seen-signer-alg"), "-19");
    let payload = open(
        &sign1_client(),
        &call,
        request_digest(&sealed),
        answer.status,
        answer.body.clone(),
    )
    .await
    .expect("the Sign1 client verifies the answer");
    assert_eq!(payload.as_ref(), PAYLOAD);
    let as_mac0 = open(
        &mac0_client(),
        &call,
        request_digest(&sealed),
        answer.status,
        answer.body,
    )
    .await;
    assert!(as_mac0.is_err(), "and it is not a Mac0 message");
}

#[tokio::test]
async fn a_mac0_request_is_answered_with_mac0() {
    let hits = Hits::default();
    let call = Call::new(Method::POST, "/widgets", &[]);
    let sealed = seal(&mac0_client(), &call, PAYLOAD).await;
    let answer = send(
        &rest_router(layer(), &hits),
        request(Method::POST, "/widgets", sealed.clone(), MAC0),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.content_type(), MAC0);
    assert_eq!(answer.seen("x-seen-principal"), mac_principal());
    assert_eq!(answer.seen("x-seen-signer-alg"), "5");
    let payload = open(
        &mac0_client(),
        &call,
        request_digest(&sealed),
        answer.status,
        answer.body.clone(),
    )
    .await
    .expect("the Mac0 client verifies the answer");
    assert_eq!(payload.as_ref(), PAYLOAD);
    let as_sign1 = open(
        &sign1_client(),
        &call,
        request_digest(&sealed),
        answer.status,
        answer.body,
    )
    .await;
    assert!(as_sign1.is_err(), "and it is not a Sign1 message");
}

#[tokio::test]
async fn the_tag_decides_not_the_declared_content_type() {
    // A Mac0 message under a Sign1 `Content-Type` is still a Mac0 request.
    let hits = Hits::default();
    let call = Call::new(Method::POST, "/widgets", &[]);
    let sealed = seal(&mac0_client(), &call, PAYLOAD).await;
    let answer = send(
        &rest_router(layer(), &hits),
        request(Method::POST, "/widgets", sealed.clone(), SIGN1),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(
        answer.content_type(),
        MAC0,
        "answered in the request's form"
    );
    assert_eq!(answer.seen("x-seen-principal"), mac_principal());
}

#[tokio::test]
async fn both_message_types_work_over_rpc_on_one_router() {
    let hits = Hits::default();
    let layer = EnvelopeLayer::builder(composite(), AUDIENCE, CONTRACTS)
        .policy(EnvelopeMode::Required)
        .rpc("")
        .build()
        .expect("layer");
    let router = rpc_router(layer, &hits);
    let call = Call::new(Method::POST, "procedure.notify", &[]);
    for (client, media, principal) in [
        (sign1_client(), SIGN1, CLIENT_PRINCIPAL.to_owned()),
        (mac0_client(), MAC0, mac_principal()),
    ] {
        let sealed = seal(&client, &call, PAYLOAD).await;
        let answer = send(
            &router,
            request(Method::POST, "/rpc/procedure.notify", sealed.clone(), media),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK, "{media}");
        assert_eq!(answer.content_type(), media);
        assert_eq!(answer.seen("x-seen-principal"), principal);
        open(
            &client,
            &call,
            request_digest(&sealed),
            answer.status,
            answer.body,
        )
        .await
        .expect("verifies");
    }
    assert_eq!(hits.get(), 2);
}
