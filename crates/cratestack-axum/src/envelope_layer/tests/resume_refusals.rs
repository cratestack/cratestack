//! `Cratestack-Resume` refusals (cratestack#1019): each is a `400` and the
//! handler never runs. A forged checkpoint, one of another principal or of
//! another request shape, a terminal one, a malformed or repeated header, an
//! operation that is not resumable, a request that is not a signed stream.
//! A signed request's refusal is sealed, and says the same thing for all of
//! the verification failures.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bytes::Bytes;
use cratestack_core::ResponseBinding;
use http::{Method, StatusCode};

use super::chain_support::Surface;
use super::resume_support::*;
use super::support::*;
use crate::envelope_layer::EnvelopeMode;

use super::resume_world::*;

#[tokio::test]
async fn a_checkpoint_with_a_flipped_bit_in_its_signature_or_payload_is_refused() {
    for surface in SURFACES {
        let w = world(surface).await;
        let frame = w.checkpoint(80).frame;
        // The signature is the tail; the payload (with the hash) before it.
        for at in [frame.len() - 1, frame.len() - 40, frame.len() / 2] {
            w.rejects(
                w.resume(Who::Alice, vec![header_of(&flip(&frame, at))]),
                "tampered",
            )
            .await;
        }
    }
}

#[tokio::test]
async fn a_checkpoint_re_signed_by_a_registered_client_key_is_refused() {
    for surface in SURFACES {
        let w = world(surface).await;
        let frame = w.checkpoint(80).frame;
        // The genuine payload, sealed again by Alice's key (which the
        // server's resolver knows) under the binding of the first stream:
        // exactly what any registered client can make. Only the server's
        // own key may vouch for a checkpoint.
        let call = w.first.0.call(surface);
        let bind = call.binding(Some(ResponseBinding {
            request: w.first.1,
            status: 200,
        }));
        let alice = client(Who::Alice);
        let opened = alice
            .open_response(Bytes::copy_from_slice(&frame[3..]), &bind)
            .await
            .expect("the genuine checkpoint opens");
        let sealed = alice
            .seal_response(&opened.payload, &bind)
            .await
            .expect("sealed");
        let mut forged = vec![0xd9, 0xbf, 0x05];
        forged.extend_from_slice(&sealed);
        assert_ne!(forged, frame);
        w.rejects(
            w.resume(Who::Alice, vec![header_of(&forged)]),
            "client-signed",
        )
        .await;
    }
}

#[tokio::test]
async fn another_principals_checkpoint_is_refused_like_a_forgery() {
    for surface in SURFACES {
        let w = world(surface).await;
        let frame = w.checkpoint(80).frame;
        // Bob is a registered, authenticated client, and the checkpoint is
        // genuine; it is Alice's stream.
        w.rejects(
            w.resume(Who::Bob, vec![header_of(&frame)]),
            "another principal",
        )
        .await;
        // And Alice can still resume it.
        let (request, _) = w
            .resume(Who::Alice, vec![header_of(&frame)])
            .request(surface)
            .await;
        assert_eq!(send(&w.router, request).await.status, StatusCode::OK);
    }
}

#[tokio::test]
async fn a_checkpoint_of_another_request_shape_is_refused() {
    for surface in SURFACES {
        let w = world(surface).await;
        let frame = w.checkpoint(80).frame;
        // The same operation under another query: another binding.
        let ask = Ask {
            query: Some("x=1"),
            ..w.resume(Who::Alice, vec![header_of(&frame)])
        };
        w.rejects(ask, "another query").await;
    }
}

#[tokio::test]
async fn the_terminal_checkpoint_has_nothing_to_resume() {
    for surface in SURFACES {
        let w = world(surface).await;
        w.rejects(
            w.resume(Who::Alice, vec![header_of(&w.terminal().frame)]),
            "terminal",
        )
        .await;
    }
}

#[tokio::test]
async fn a_missing_empty_malformed_oversized_or_repeated_header_is_refused() {
    for surface in SURFACES {
        let w = world(surface).await;
        let good = header_of(&w.checkpoint(80).frame);
        let half = good[..good.len() / 2].to_owned();
        let cases = [
            ("empty", vec![String::new()]),
            ("not base64", vec!["!!!not base64!!!".to_owned()]),
            ("padded", vec![format!("{good}==")]),
            ("truncated", vec![half]),
            ("oversized", vec!["A".repeat(9000)]),
            ("repeated", vec![good.clone(), good.clone()]),
            ("repeated, one bad", vec![good.clone(), "AAAA".to_owned()]),
        ];
        for (what, values) in cases {
            w.rejects(w.resume(Who::Alice, values), what).await;
        }
    }
}

#[tokio::test]
async fn an_operation_that_is_not_resumable_refuses_the_header() {
    for surface in SURFACES {
        let w = world(surface).await;
        let hits = Arc::new(AtomicUsize::new(0));
        // The same server key and the same checkpoint, an empty table.
        let bare = router(surface, &[], producer(&hits));
        let frame = w.checkpoint(80).frame;
        let message = w
            .refused(&bare, w.resume(Who::Alice, vec![header_of(&frame)]), "bare")
            .await;
        assert!(message.contains("cannot be resumed"), "{message}");
        assert!(message.contains("@stream(resumable)"), "{message}");
        assert_eq!(hits.load(Ordering::SeqCst), 0);
        // Without the header it still streams, from the top.
        let (request, _) = ask(Who::Alice).request(surface).await;
        assert_eq!(send(&bare, request).await.status, StatusCode::OK);
    }
}

#[tokio::test]
async fn a_request_that_does_not_ask_for_a_signed_stream_refuses_the_header() {
    for surface in SURFACES {
        let w = world(surface).await;
        let frame = w.checkpoint(80).frame;
        let ask = Ask {
            accept: SIGN1,
            ..w.resume(Who::Alice, vec![header_of(&frame)])
        };
        let message = w.refused(&w.router, ask, "no chain").await;
        assert!(message.contains("needs a signed stream"), "{message}");
    }
}

#[tokio::test]
async fn an_unsigned_request_cannot_resume() {
    let hits = Arc::new(AtomicUsize::new(0));
    let router = router_in(
        Surface::Rest,
        RESUMABLE,
        producer(&hits),
        EnvelopeMode::Optional,
    );
    let request = http::Request::builder()
        .method(Method::GET)
        .uri("/stream")
        .header("Cratestack-Resume", "AAAA")
        .body(axum::body::Body::empty())
        .expect("request");
    let answer = send(&router, request).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}
