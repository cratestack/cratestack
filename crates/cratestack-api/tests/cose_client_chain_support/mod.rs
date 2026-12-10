//! Shared by `cose_client_chain_{rest,rpc}.rs` (cratestack#1009): the
//! generated server's `@stream` behind an `EnvelopeLayer` in chain mode, a
//! hop in front of it that can cut, shuffle and forge the signed stream, and
//! the cases both transports run (`chain_cases!`). The invoking file
//! provides `serve(Mutation) -> SocketAddr` and
//! `ticks(addr, StreamConsumption, count) -> Vec<Seen>`.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::time::Duration;

use cratestack::StreamCadence;
use cratestack::axum::Router;
use cratestack::axum::body::{Body, to_bytes};
use cratestack::axum::extract::Request;
use cratestack::axum::http::{HeaderValue, header};
use cratestack::axum::middleware::{Next, from_fn};
use cratestack::cose::CoseEnvelope;
use cratestack::envelope_layer::{EnvelopeLayerBuilder, EnvelopeMode};
use cratestack_client_rust::CborSeqChunkDecoder;

use crate::cose_client_support::{Kind, layer, serve as serve_router};

const COSE_SEQ: &str = "application/vnd.cratestack.cose-seq+cbor-seq";

/// What the caller of a stream saw: items, then how it ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Seen {
    Item(i64),
    Unverified,
    Incomplete,
    Other(String),
}

/// What the hop does to a signed answer. With 5 ticks and a checkpoint every
/// 2 items the frames are `0 1 cp(2) 2 3 cp(4) 4 terminal(5)`.
#[derive(Debug, Clone, Copy)]
pub enum Mutation {
    Pass,
    SwapFirstTwo,
    DropSecond,
    InjectAfterFirst,
    ReplaceSecondWithFirst,
    DropTerminal,
    CutInsideTerminal,
    /// A forged unsigned `Tag(48900)` error where the terminal belongs.
    ForgeErrorAtEnd,
    /// Bytes after the terminal checkpoint.
    AppendAfterTerminal,
}

fn mutate(mut frames: Vec<Vec<u8>>, mutation: Mutation) -> Vec<u8> {
    match mutation {
        Mutation::Pass => {}
        Mutation::SwapFirstTwo => frames.swap(0, 1),
        Mutation::DropSecond => drop(frames.remove(1)),
        Mutation::InjectAfterFirst => frames.insert(1, frames[0].clone()),
        Mutation::ReplaceSecondWithFirst => frames[1] = frames[0].clone(),
        Mutation::DropTerminal => drop(frames.pop()),
        Mutation::CutInsideTerminal => {
            let last = frames.pop().expect("a terminal");
            frames.push(last[..last.len() / 2].to_vec());
        }
        Mutation::ForgeErrorAtEnd => {
            frames.pop();
            frames.push(vec![
                0xd9, 0xbf, 0x04, 0xa1, 0x64, b'c', b'o', b'd', b'e', 0x60,
            ]);
        }
        Mutation::AppendAfterTerminal => frames.push(vec![0x04]),
    }
    frames.concat()
}

fn split(body: &[u8]) -> Vec<Vec<u8>> {
    CborSeqChunkDecoder::new().feed_chunk(body).expect("frames")
}

/// `router` behind a chain-mode layer (a checkpoint every 2 items) and a hop
/// that applies `mutation` to the signed stream it carries.
pub async fn serve(
    router: Router,
    generated: impl FnOnce(CoseEnvelope, EnvelopeMode, &'static str) -> EnvelopeLayerBuilder,
    mutation: Mutation,
) -> SocketAddr {
    let cadence = StreamCadence {
        items: 2,
        bytes: usize::MAX,
        interval: Duration::from_secs(3600),
    };
    let layered = router.layer(layer(Kind::Ed25519, |envelope, policy, audience| {
        generated(envelope, policy, audience).stream_checkpoint(cadence)
    }));
    let hop = layered.layer(from_fn(move |request: Request, next: Next| async move {
        let mut response = next.run(request).await;
        let signed = response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_some_and(|value| value.as_bytes() == COSE_SEQ.as_bytes());
        if !signed || matches!(mutation, Mutation::Pass) {
            return response;
        }
        let (mut parts, body) = response.into_parts();
        let body = to_bytes(body, usize::MAX).await.expect("the stream ends");
        let rewritten = mutate(split(&body), mutation);
        parts.headers.remove(header::CONTENT_LENGTH);
        parts
            .headers
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(COSE_SEQ));
        response = cratestack::axum::response::Response::from_parts(parts, Body::from(rewritten));
        response
    }));
    serve_router(hop).await
}

/// The tests both transports run.
#[macro_export]
macro_rules! chain_cases {
    () => {
        use cratestack_client_rust::StreamConsumption::{Optimistic, Verified};
        use $crate::cose_client_chain_support::Seen::{Incomplete, Item, Unverified};

        fn ids(range: std::ops::Range<i64>) -> Vec<Seen> {
            range.map(Item).collect()
        }

        async fn run(
            mutation: Mutation,
            mode: cratestack_client_rust::StreamConsumption,
        ) -> Vec<Seen> {
            ticks(serve(mutation).await, mode, 5).await
        }

        #[tokio::test]
        async fn a_signed_stream_round_trips_in_both_modes() {
            for mode in [Verified, Optimistic] {
                assert_eq!(run(Mutation::Pass, mode).await, ids(0..5), "{mode:?}");
            }
        }

        #[tokio::test]
        async fn a_reordered_pair_is_rejected_in_both_modes() {
            assert_eq!(run(Mutation::SwapFirstTwo, Verified).await, [Unverified]);
            assert_eq!(
                run(Mutation::SwapFirstTwo, Optimistic).await,
                [Item(1), Item(0), Unverified]
            );
        }

        #[tokio::test]
        async fn a_dropped_item_is_rejected_in_both_modes() {
            assert_eq!(run(Mutation::DropSecond, Verified).await, [Unverified]);
            assert_eq!(
                run(Mutation::DropSecond, Optimistic).await,
                [Item(0), Unverified]
            );
        }

        #[tokio::test]
        async fn an_injected_item_is_rejected_in_both_modes() {
            assert_eq!(
                run(Mutation::InjectAfterFirst, Verified).await,
                [Unverified]
            );
            assert_eq!(
                run(Mutation::InjectAfterFirst, Optimistic).await,
                [Item(0), Item(0), Item(1), Unverified]
            );
        }

        #[tokio::test]
        async fn a_tampered_item_is_rejected_in_both_modes() {
            assert_eq!(
                run(Mutation::ReplaceSecondWithFirst, Verified).await,
                [Unverified]
            );
            assert_eq!(
                run(Mutation::ReplaceSecondWithFirst, Optimistic).await,
                [Item(0), Item(0), Unverified]
            );
        }

        #[tokio::test]
        async fn a_stream_without_its_terminal_checkpoint_is_incomplete() {
            // Item 4 is past the last checkpoint that verified: Verified never
            // yields it, Optimistic did and then fails.
            let verified = [Item(0), Item(1), Item(2), Item(3), Incomplete];
            assert_eq!(run(Mutation::DropTerminal, Verified).await, verified);
            let optimistic = [Item(0), Item(1), Item(2), Item(3), Item(4), Incomplete];
            assert_eq!(run(Mutation::DropTerminal, Optimistic).await, optimistic);
            for mode in [Verified, Optimistic] {
                let seen = run(Mutation::CutInsideTerminal, mode).await;
                assert_eq!(seen.last(), Some(&Incomplete), "{mode:?}");
            }
        }

        #[tokio::test]
        async fn a_forged_error_and_trailing_bytes_are_rejected() {
            for mode in [Verified, Optimistic] {
                for mutation in [Mutation::ForgeErrorAtEnd, Mutation::AppendAfterTerminal] {
                    let seen = run(mutation, mode).await;
                    assert_eq!(seen.last(), Some(&Unverified), "{mode:?} {mutation:?}");
                }
            }
        }
    };
}
