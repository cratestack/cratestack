//! Chain mode on both transports (ADR 0006 §6, cratestack#1008): a signed
//! request that asks for `application/vnd.cratestack.cose-seq+cbor-seq` gets
//! its `@stream` answer as bare items, signed checkpoints and a mandatory
//! terminal checkpoint.

use std::time::Duration;

use cratestack_core::{CratestackError, StreamCadence};
use http::StatusCode;
use tower::ServiceExt;

use super::chain_support::*;
use super::chain_verify::*;
use super::support::*;
use crate::transport::StreamedResponseMarker;

fn quiet() -> StreamCadence {
    StreamCadence {
        items: 1000,
        bytes: usize::MAX,
        interval: Duration::from_secs(3600),
    }
}

async fn signed_stream(
    surface: Surface,
    handler: Handler,
    cadence: StreamCadence,
) -> (Answer, cratestack_core::RequestDigest) {
    let router = surface.router(surface.layer(cadence), handler);
    let (request, digest) = surface.request(COSE_SEQ).await;
    (send(&router, request).await, digest)
}

#[tokio::test]
async fn a_stream_is_bare_items_and_a_terminal_checkpoint_on_both_transports() {
    for surface in [Surface::Rest, Surface::Rpc] {
        let (answer, digest) = signed_stream(surface, numbers(3), quiet()).await;
        assert_eq!(answer.status, StatusCode::OK, "{surface:?}");
        assert_eq!(answer.content_type(), COSE_SEQ, "{surface:?}");
        assert_eq!(
            answer.seen("cratestack-payload-type"),
            "application/cbor-seq"
        );
        assert!(answer.headers.get("content-length").is_none());
        // Items stay exactly as the handler wrote them.
        assert_eq!(&answer.body[..3], &[1, 2, 3], "{surface:?}");
        let opened = verify(
            &answer.body,
            &surface.call(),
            digest,
            answer.status,
            &client_envelope(),
        )
        .await
        .expect("verifies");
        assert_eq!(
            opened.items.iter().map(|item| item[0]).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert_eq!((opened.checkpoints, opened.end), (1, End::Complete));
    }
}

#[tokio::test]
async fn an_empty_stream_is_only_its_terminal_checkpoint() {
    let (answer, digest) = signed_stream(Surface::Rest, numbers(0), quiet()).await;
    let opened = verify(
        &answer.body,
        &Surface::Rest.call(),
        digest,
        answer.status,
        &client_envelope(),
    )
    .await
    .expect("verifies");
    assert_eq!(
        (opened.items.len(), opened.checkpoints, opened.end),
        (0, 1, End::Complete)
    );
}

#[tokio::test]
async fn the_cadence_puts_checkpoints_between_items() {
    let cadence = StreamCadence {
        items: 2,
        ..quiet()
    };
    for surface in [Surface::Rest, Surface::Rpc] {
        let (answer, digest) = signed_stream(surface, numbers(5), cadence).await;
        let opened = verify(
            &answer.body,
            &surface.call(),
            digest,
            answer.status,
            &client_envelope(),
        )
        .await
        .expect("verifies");
        // After items 2 and 4, then the terminal one after 5.
        assert_eq!(
            (opened.items.len(), opened.checkpoints),
            (5, 3),
            "{surface:?}"
        );
    }
}

#[tokio::test]
async fn a_mid_stream_failure_ends_in_a_signed_error_not_the_48900_sentinel() {
    let failing = items(|| {
        vec![
            Ok(serde_json::json!(1)),
            Err(CratestackError::NotFound("no such row".to_owned())),
            Ok(serde_json::json!(3)),
        ]
    });
    for surface in [Surface::Rest, Surface::Rpc] {
        let (answer, digest) = signed_stream(surface, failing.clone(), quiet()).await;
        assert!(
            !frames(&answer.body)
                .iter()
                .any(|frame| frame.starts_with(&[0xd9, 0xbf, 0x04])),
            "no unsigned sentinel on the wire"
        );
        let opened = verify(
            &answer.body,
            &surface.call(),
            digest,
            answer.status,
            &client_envelope(),
        )
        .await
        .expect("verifies");
        assert_eq!(opened.items.len(), 1, "nothing follows the failure");
        assert_eq!(
            opened.end,
            End::Failed("not_found".to_owned()),
            "{surface:?}"
        );
    }
}

/// The idempotency layer, inside this one, decides to buffer by the marker,
/// and the generated routers' own layers read it too: chain mode keeps it.
#[tokio::test]
async fn the_streamed_response_marker_survives_chaining() {
    let surface = Surface::Rest;
    let router = surface.router(surface.layer(quiet()), numbers(1));
    let (request, _) = surface.request(COSE_SEQ).await;
    let response = router.oneshot(request).await.expect("infallible");
    assert!(
        response
            .extensions()
            .get::<StreamedResponseMarker>()
            .is_some()
    );
}

#[tokio::test]
async fn without_the_opt_in_a_signed_request_still_gets_one_sealed_message() {
    for surface in [Surface::Rest, Surface::Rpc] {
        let router = surface.router(surface.layer(quiet()), numbers(3));
        let (request, _) = surface.request(SIGN1).await;
        let answer = send(&router, request).await;
        assert_eq!(answer.status, StatusCode::NOT_ACCEPTABLE, "{surface:?}");
        assert!(answer.is_sealed());
    }
}

#[tokio::test]
async fn a_chain_request_for_an_answer_that_is_not_a_stream_is_sealed_as_before() {
    let one_message = std::sync::Arc::new(|| {
        let mut response = axum::response::Response::new(axum::body::Body::from(PAYLOAD));
        response.headers_mut().insert(
            http::header::CONTENT_TYPE,
            http::HeaderValue::from_static("application/cbor"),
        );
        response
    });
    let surface = Surface::Rest;
    let router = surface.router(surface.layer(quiet()), one_message);
    let (request, digest) = surface.request(COSE_SEQ).await;
    let answer = send(&router, request).await;
    assert!(answer.is_sealed());
    let call = Call::new(http::Method::GET, "/stream", &[]);
    assert_eq!(
        call.open(digest, answer.status, answer.body)
            .await
            .expect("opens")
            .as_ref(),
        PAYLOAD
    );
}
