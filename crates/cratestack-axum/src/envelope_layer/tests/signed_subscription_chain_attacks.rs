//! What a chain verifier must reject on a subscription (cratestack#1020):
//! each attack is cut from a real answer of the layer, and a Mac0 envelope,
//! which cannot sign a chain, is refused as a stream always was.

use axum::Router;
use cratestack_core::RequestDigest;
use http::{Method, StatusCode};

use super::chain_verify::{Fail, Opened, frames, verify};
use super::composite_support::{MAC0, mac0_client, mac0_server};
use super::fixtures::Hits;
use super::signed_subscription_chain::*;
use super::signed_subscription_support::*;
use super::support::*;
use crate::envelope_layer::{EnvelopeLayer, EnvelopeMode};

/// ready, checkpoint(1), three events, `end`, terminal checkpoint.
struct Served {
    frames: Vec<Vec<u8>>,
    call: Call,
    digest: RequestDigest,
}

impl Served {
    async fn new() -> Self {
        let (request, call, digest) = open_chain(Method::POST, MARKED).await;
        let answer = send(&served(Serve::Many), request).await;
        let frames = frames(&answer.body);
        assert_eq!(frames.len(), 7);
        assert!(checkpoint_tag(&frames[1]) && checkpoint_tag(&frames[6]));
        Self {
            frames,
            call,
            digest,
        }
    }

    async fn verify(&self, frames: &[Vec<u8>]) -> Result<Opened, Fail> {
        let client = super::cose_support::client_envelope();
        verify(
            &frames.concat(),
            &self.call,
            self.digest,
            StatusCode::OK,
            &client,
        )
        .await
    }
}

#[tokio::test]
async fn the_untouched_subscription_verifies() {
    let served = Served::new().await;
    assert!(served.verify(&served.frames).await.is_ok());
}

#[tokio::test]
async fn a_tampered_event_breaks_the_chain() {
    let served = Served::new().await;
    let mut wire = served.frames.clone();
    // One byte of an event's value, still valid CBOR of the same length.
    let last = wire[3].len() - 1;
    wire[3][last] ^= 0x01;
    assert_eq!(served.verify(&wire).await.unwrap_err(), Fail::ChainMismatch);
}

#[tokio::test]
async fn a_dropped_event_breaks_the_chain() {
    let served = Served::new().await;
    let mut wire = served.frames.clone();
    wire.remove(3);
    assert_eq!(served.verify(&wire).await.unwrap_err(), Fail::ChainMismatch);
}

#[tokio::test]
async fn reordered_events_break_the_chain() {
    let served = Served::new().await;
    let mut wire = served.frames.clone();
    wire.swap(2, 3);
    assert_eq!(served.verify(&wire).await.unwrap_err(), Fail::ChainMismatch);
}

#[tokio::test]
async fn an_injected_event_breaks_the_chain() {
    let served = Served::new().await;
    let mut wire = served.frames.clone();
    wire.insert(4, wire[3].clone());
    assert_eq!(served.verify(&wire).await.unwrap_err(), Fail::ChainMismatch);
}

#[tokio::test]
async fn a_truncated_subscription_is_incomplete() {
    let served = Served::new().await;
    // Without the terminal checkpoint, and cut anywhere before it.
    for keep in 1..served.frames.len() - 1 {
        let cut = &served.frames[..keep];
        assert_eq!(
            served.verify(cut).await.unwrap_err(),
            Fail::Incomplete,
            "keep {keep}"
        );
    }
}

#[tokio::test]
async fn a_replay_under_another_request_does_not_verify() {
    let served = Served::new().await;
    let other = cratestack_cose::request_digest(b"another open");
    let client = super::cose_support::client_envelope();
    let result = verify(
        &served.frames.concat(),
        &served.call,
        other,
        StatusCode::OK,
        &client,
    )
    .await;
    assert!(result.is_err());
}

/// A Mac0 holder could forge a chain, so the answer is the sealed `406` every
/// stream of a Mac0 envelope has been, in Mac0.
#[tokio::test]
async fn a_mac0_envelope_still_refuses_a_subscription_chain() {
    let layer = EnvelopeLayer::builder(mac0_server(), AUDIENCE, CONTRACTS)
        .policy(EnvelopeMode::Required)
        .rpc("")
        .subscriptions(TABLE)
        .build()
        .expect("layer");
    let router: Router = router(layer, &Hits::default(), Serve::Many);
    let call = chain_call(&Method::POST, MARKED);
    let sealed = super::composite_support::seal(&mac0_client(), &call, PAYLOAD).await;
    let mut request = http::Request::builder()
        .method(Method::POST)
        .uri(MARKED_PATH)
        .header(http::header::CONTENT_TYPE, MAC0)
        .header(
            http::header::ACCEPT,
            "application/vnd.cratestack.cose-seq+cbor-seq, application/cose; cose-type=\"cose-mac0\"",
        )
        .body(axum::body::Body::from(sealed))
        .expect("request");
    request.headers_mut();
    let answer = send(&router, request).await;
    assert_eq!(answer.status, StatusCode::NOT_ACCEPTABLE);
    assert_eq!(answer.content_type(), MAC0);
}
