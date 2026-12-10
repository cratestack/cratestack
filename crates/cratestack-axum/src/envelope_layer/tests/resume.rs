//! `Cratestack-Resume` (ADR 0006 §6, cratestack#1019): a stream dropped
//! after a checkpoint continues from it, on both transports, and the chain
//! the client already verified keeps verifying.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use http::StatusCode;

use super::chain_support::{COSE_SEQ, Surface};
use super::resume_support::*;
use super::support::*;

const SURFACES: [Surface; 2] = [Surface::Rest, Surface::Rpc];

fn producer(cursors: bool) -> (Producer, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let producer = Producer {
        hits: hits.clone(),
        cursors,
    };
    (producer, hits)
}

/// A whole first stream, verified from `h0`.
async fn first(surface: Surface, router: &axum::Router) -> Verified {
    let who = ask(Who::Alice);
    let (request, digest) = who.request(surface).await;
    let answer = send(router, request).await;
    assert_eq!(answer.status, StatusCode::OK, "{surface:?}");
    verify(&answer.body, &who, surface, digest, None)
        .await
        .expect("the first stream verifies")
}

fn checkpoint_at(stream: &Verified, seq: u64) -> Cp {
    stream
        .checkpoints
        .iter()
        .find(|cp| cp.seq == seq && !cp.terminal)
        .expect("a checkpoint there")
        .clone()
}

#[tokio::test]
async fn a_stream_dropped_at_80_percent_resumes_with_exactly_the_remaining_items() {
    for surface in SURFACES {
        let (producer, _) = producer(true);
        let router = router(surface, RESUMABLE, producer);
        let whole = first(surface, &router).await;
        assert_eq!(whole.items.len() as u64, TOTAL);
        // Every checkpoint but the terminal one carries a resume cursor.
        let (last, rest) = whole.checkpoints.split_last().expect("checkpoints");
        assert!(last.terminal && !last.resume, "{surface:?}");
        assert!(
            rest.iter().all(|cp| cp.resume && !cp.terminal),
            "{surface:?}"
        );

        let at80 = checkpoint_at(&whole, 80);
        let mut again = ask(Who::Alice);
        again.resume = vec![header_of(&at80.frame)];
        let (request, digest) = again.request(surface).await;
        let answer = send(&router, request).await;
        assert_eq!(answer.status, StatusCode::OK, "{surface:?}");
        assert_eq!(answer.content_type(), COSE_SEQ, "{surface:?}");
        let rest = verify(&answer.body, &again, surface, digest, Some((80, at80.hash)))
            .await
            .expect("the resumed chain continues from the verified checkpoint");

        // Exactly the remaining 20 items, and what the client has plus
        // what arrived is the whole stream.
        assert_eq!(rest.items, whole.items[80..], "{surface:?}");
        let seqs: Vec<u64> = rest.checkpoints.iter().map(|cp| cp.seq).collect();
        assert_eq!(seqs, [90, 100, 100], "{surface:?}");
    }
}

#[tokio::test]
async fn a_resumed_stream_can_itself_be_dropped_and_resumed() {
    for surface in SURFACES {
        let (producer, _) = producer(true);
        let router = router(surface, RESUMABLE, producer);
        let whole = first(surface, &router).await;
        let at30 = checkpoint_at(&whole, 30);
        let mut second = ask(Who::Alice);
        second.resume = vec![header_of(&at30.frame)];
        let (request, digest) = second.request(surface).await;
        let answer = send(&router, request).await;
        let verified = verify(
            &answer.body,
            &second,
            surface,
            digest,
            Some((30, at30.hash)),
        )
        .await
        .expect("verifies");
        // The resumed stream's checkpoints are resumable in turn.
        let at60 = checkpoint_at(&verified, 60);
        let mut third = ask(Who::Alice);
        third.resume = vec![header_of(&at60.frame)];
        let (request, digest) = third.request(surface).await;
        let answer = send(&router, request).await;
        let rest = verify(&answer.body, &third, surface, digest, Some((60, at60.hash)))
            .await
            .expect("verifies");
        assert_eq!(rest.items, whole.items[60..], "{surface:?}");
    }
}

#[tokio::test]
async fn resuming_at_the_last_checkpoint_is_an_empty_stream_with_its_terminal_checkpoint() {
    for surface in SURFACES {
        let (producer, _) = producer(true);
        let router = router(surface, RESUMABLE, producer);
        let whole = first(surface, &router).await;
        let at_end = checkpoint_at(&whole, TOTAL);
        let mut again = ask(Who::Alice);
        again.resume = vec![header_of(&at_end.frame)];
        let (request, digest) = again.request(surface).await;
        let answer = send(&router, request).await;
        assert_eq!(answer.status, StatusCode::OK, "{surface:?}");
        let rest = verify(
            &answer.body,
            &again,
            surface,
            digest,
            Some((TOTAL, at_end.hash)),
        )
        .await
        .expect("verifies");
        assert!(rest.items.is_empty(), "{surface:?}");
        assert_eq!(rest.checkpoints.len(), 1, "{surface:?}");
    }
}

#[tokio::test]
async fn without_the_header_a_resumable_stream_starts_from_the_top() {
    for surface in SURFACES {
        let (producer, hits) = producer(true);
        let router = router(surface, RESUMABLE, producer);
        let whole = first(surface, &router).await;
        assert_eq!(whole.items.len() as u64, TOTAL);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn a_producer_without_cursors_issues_checkpoints_that_cannot_be_resumed() {
    for surface in SURFACES {
        let (producer, hits) = producer(false);
        let router = router(surface, RESUMABLE, producer);
        let whole = first(surface, &router).await;
        assert!(whole.checkpoints.iter().all(|cp| !cp.resume), "{surface:?}");
        let mut again = ask(Who::Alice);
        again.resume = vec![header_of(&checkpoint_at(&whole, 80).frame)];
        let (request, _) = again.request(surface).await;
        let answer = send(&router, request).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{surface:?}");
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "the handler did not run again"
        );
    }
}
