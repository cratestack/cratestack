//! A signed open of a subscription that asks for a chain (cratestack#1020,
//! ADR 0006 §6): the cbor-seq frames stay bare, a signed checkpoint covers
//! them, and a quiet subscription is still checkpointed by the clock. The
//! wire is verified by `chain_verify`, written from the ADR's formulas alone.

use std::time::Duration;

use axum::Router;
use bytes::Bytes;
use cratestack_core::RequestDigest;
use futures_util::StreamExt;
use http::{Method, StatusCode, header};
use tower::ServiceExt;

use super::chain_support::COSE_SEQ;
use super::chain_verify::{End, Opened, frames, verify};
use super::fixtures::Hits;
use super::signed_subscription_support::*;
use super::support::*;

const ASK: &str = "application/vnd.cratestack.cose-seq+cbor-seq, \
                   application/cose; cose-type=\"cose-sign1\"";

/// The call as a chain open binds it: a CBOR open, answered in cbor-seq.
pub fn chain_call(method: &Method, op: &str) -> Call {
    let route: &'static str = Box::leak(format!("subscribe/{op}").into_boxed_str());
    Call::new(method.clone(), route, &[]).types("application/cbor", "application/cbor-seq")
}

/// A signed open of `op` asking for a chain, and its digest.
pub async fn open_chain(method: Method, op: &str) -> (axum::extract::Request, Call, RequestDigest) {
    let call = chain_call(&method, op);
    let payload: &[u8] = if method == Method::POST { PAYLOAD } else { &[] };
    let sealed = call.seal(payload).await;
    let digest = cratestack_cose::request_digest(&sealed);
    let mut request = cose_request(method, &format!("/rpc/subscribe/{op}"), sealed);
    request
        .headers_mut()
        .insert(header::ACCEPT, ASK.parse().unwrap());
    (request, call, digest)
}

pub fn served(serve: Serve) -> Router {
    router(builder().build().expect("layer"), &Hits::default(), serve)
}

/// What a chain open of `op` answers, verified.
pub async fn verified(router: &Router, method: Method, op: &str) -> (Answer, Opened) {
    let (request, call, digest) = open_chain(method, op).await;
    let answer = send(router, request).await;
    assert_eq!(answer.status, StatusCode::OK);
    let opened = verify(
        &answer.body,
        &call,
        digest,
        answer.status,
        &super::cose_support::client_envelope(),
    )
    .await
    .expect("the chain verifies");
    (answer, opened)
}

#[tokio::test]
async fn a_chain_open_streams_signed_frames_for_a_marked_and_an_unmarked_op() {
    for method in [Method::GET, Method::POST] {
        for op in [MARKED, UNMARKED] {
            let at = format!("{method} {op}");
            let (answer, opened) = verified(&served(Serve::Many), method.clone(), op).await;
            assert_eq!(answer.content_type(), COSE_SEQ, "{at}");
            assert_eq!(answer.seen("cratestack-payload-type"), CBOR_SEQ, "{at}");
            assert_eq!(answer.seen("cratestack-frames"), "<absent>", "{at}");
            assert_eq!(
                answer.seen("x-seen-accept"),
                "application/cbor-seq, application/cbor",
                "the handler is offered cbor-seq first: {at}"
            );
            // ready, three events and `end`: five bare frames, a null-free chain.
            assert_eq!(opened.items.len(), 5, "{at}");
            assert_eq!(opened.end, End::Complete, "{at}");
        }
    }
}

#[tokio::test]
async fn the_handler_is_shown_cbor_seq_and_the_verified_principal() {
    let (request, ..) = open_chain(Method::POST, MARKED).await;
    let router = served(Serve::Many);
    let response = router.clone().oneshot(request).await.expect("infallible");
    // The test handler echoes what it saw in `x-seen-*` headers.
    let seen = |name: &str| {
        response
            .headers()
            .get(name)
            .map(|v| v.to_str().unwrap().to_owned())
    };
    assert!(seen("x-seen-accept").unwrap().starts_with(CBOR_SEQ));
    assert_eq!(seen("x-seen-principal").as_deref(), Some(CLIENT_PRINCIPAL));
    assert_ne!(seen("x-seen-deadline-ms").as_deref(), Some("<none>"));
}

/// `ready` is covered at once: a client's open resolves on it, so it does not
/// wait out the interval.
#[tokio::test]
async fn the_ready_frame_is_checkpointed_at_once() {
    let (answer, opened) = verified(&served(Serve::Many), Method::POST, MARKED).await;
    let wire = frames(&answer.body);
    assert!(checkpoint_tag(&wire[1]), "{:02x?}", wire[1]);
    assert!(!checkpoint_tag(&wire[0]));
    // ready's, then only the terminal one: the three events were not due.
    assert_eq!(opened.checkpoints, 2);
}

pub fn checkpoint_tag(frame: &[u8]) -> bool {
    frame.starts_with(&[0xd9, 0xbf, 0x05])
}

#[tokio::test(start_paused = true)]
async fn an_idle_subscription_is_checkpointed_by_the_clock() {
    let (request, ..) = open_chain(Method::POST, MARKED).await;
    let router = served(Serve::ThenQuiet);
    let response = router.oneshot(request).await.expect("infallible");
    let mut body = response.into_body().into_data_stream();
    let started = tokio::time::Instant::now();
    let mut wire: Vec<Bytes> = Vec::new();
    let mut at = Vec::new();
    // ready, its checkpoint, the one event, the clock's checkpoint, then the
    // 15 s keep-alive and the checkpoint that covers it, 2 s later.
    for _ in 0..6 {
        let chunk = body.next().await.expect("a frame").expect("ok");
        at.push(started.elapsed());
        wire.push(chunk);
    }
    assert!(checkpoint_tag(&wire[1]), "ready is checkpointed at once");
    assert_eq!(at[1], Duration::ZERO);
    assert!(!checkpoint_tag(&wire[2]), "the event");
    assert!(checkpoint_tag(&wire[3]), "{:02x?}", wire[3]);
    assert_eq!(
        at[3],
        Duration::from_secs(2),
        "the interval, with no item due"
    );
    assert_eq!(
        wire[4].as_ref(),
        &[0xf6],
        "the keep-alive is a chained item"
    );
    assert_eq!(at[4], Duration::from_secs(15));
    assert!(checkpoint_tag(&wire[5]));
    assert_eq!(at[5], Duration::from_secs(17));
}

#[tokio::test(start_paused = true)]
async fn a_quiet_subscription_that_the_lifetime_ends_verifies_as_a_whole() {
    let layer = builder()
        .max_signed_stream_life(life(5))
        .build()
        .expect("layer");
    let router = router(layer, &Hits::default(), Serve::ThenQuiet);
    let (request, call, digest) = open_chain(Method::POST, MARKED).await;
    let answer = send(&router, request).await;
    let opened = verify(
        &answer.body,
        &call,
        digest,
        answer.status,
        &super::cose_support::client_envelope(),
    )
    .await
    .expect("verifies");
    // ready, event, and the lifetime's terminal `unavailable` frame.
    assert_eq!(opened.items.len(), 3);
    assert_eq!(opened.end, End::Complete);
    // ready's, the clock's after the event, the one after the error frame, the end.
    assert!(
        frames(&answer.body)
            .iter()
            .filter(|f| checkpoint_tag(f))
            .count()
            >= 3
    );
}
