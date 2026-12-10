//! Shared by `cose_client_resume_{rest,rpc}.rs` (cratestack#1019): a
//! `@stream(resumable)` producer behind an `EnvelopeLayer` in chain mode
//! (a checkpoint every 10 items), a hop that drops the first stream after its
//! eighth checkpoint (the link dying at 80%), and the cases both transports
//! run (`resume_cases!`). The invoking file provides
//! `serve() -> SocketAddr` (its generated router, behind [`serve_resumable`])
//! and `read(runtime, Stream, count) -> Read`.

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
/// `Tag(48901)`, the head of a checkpoint.
const CHECKPOINT: [u8; 3] = [0xd9, 0xbf, 0x05];

pub const TOTAL: i64 = 100;
pub const EVERY: usize = 10;

/// Which stream a case reads.
#[derive(Debug, Clone, Copy)]
pub enum Stream {
    Feed,
    Other,
    Plain,
}

/// What a read of a stream ended as: the ids it yielded, then its end.
#[derive(Debug, PartialEq, Eq)]
pub struct Read {
    pub ids: Vec<i64>,
    pub end: End,
}

#[derive(Debug, PartialEq, Eq)]
pub enum End {
    Complete,
    /// The body stopped short of its terminal checkpoint.
    Incomplete,
    Unverified,
    /// The call was refused or failed: its message.
    Failed(String),
}

/// `router` behind a chain-mode layer, and a hop that cuts the **first**
/// stream (any request without `Cratestack-Resume`) after its
/// `cut_after`-th checkpoint, when `cut_after` is `Some`.
pub async fn serve_resumable(
    router: Router,
    generated: impl FnOnce(CoseEnvelope, EnvelopeMode, &'static str) -> EnvelopeLayerBuilder,
    cut_after: Option<usize>,
) -> SocketAddr {
    let cadence = StreamCadence {
        items: EVERY as u32,
        bytes: usize::MAX,
        interval: Duration::from_secs(3600),
    };
    let layered = router.layer(layer(Kind::Ed25519, |envelope, policy, audience| {
        generated(envelope, policy, audience).stream_checkpoint(cadence)
    }));
    let hop = layered.layer(from_fn(move |request: Request, next: Next| async move {
        let resumes = request.headers().contains_key("cratestack-resume");
        let response = next.run(request).await;
        let signed = response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_some_and(|value| value.as_bytes() == COSE_SEQ.as_bytes());
        let Some(cut) = cut_after.filter(|_| signed && !resumes) else {
            return response;
        };
        let (mut parts, body) = response.into_parts();
        let body = to_bytes(body, usize::MAX).await.expect("the stream ends");
        let frames = CborSeqChunkDecoder::new()
            .feed_chunk(&body)
            .expect("frames");
        let mut kept = Vec::new();
        let mut checkpoints = 0;
        for frame in frames {
            let is_checkpoint = frame.starts_with(&CHECKPOINT);
            kept.extend(frame);
            checkpoints += usize::from(is_checkpoint);
            if checkpoints == cut {
                break;
            }
        }
        parts.headers.remove(header::CONTENT_LENGTH);
        parts
            .headers
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(COSE_SEQ));
        cratestack::axum::response::Response::from_parts(parts, Body::from(kept))
    }));
    serve_router(hop).await
}

/// The three procedures of the fixtures; `$m` is the generated server module.
/// A resumable stream yields ids after its cursor (a keyset on `id`).
#[macro_export]
macro_rules! resume_procedures {
    ($m:ident) => {
        #[derive(Clone, Default)]
        struct Procedures;

        fn ids_after(count: i64, resume: Option<cratestack::ResumeFrom>) -> std::ops::Range<i64> {
            let after = resume.map_or(0, |from| {
                i64::from_be_bytes(from.cursor.as_ref().try_into().expect("an 8-byte cursor"))
            });
            after + 1..count + 1
        }

        impl $m::cratestack_schema::procedures::ProcedureRegistry for Procedures {
            fn feed(
                &self,
                _db: &$m::cratestack_schema::Cratestack,
                _ctx: &CratestackContext,
                args: $m::cratestack_schema::procedures::feed::Args,
                resume: Option<cratestack::ResumeFrom>,
                _authorized: $m::cratestack_schema::procedures::feed::Authorized,
            ) -> impl cratestack::futures::Stream<
                Item = Result<$m::cratestack_schema::Item, CratestackError>,
            > + Send {
                cratestack::async_stream::stream! {
                    for id in ids_after(args.count, resume) {
                        yield Ok($m::cratestack_schema::Item { id });
                    }
                }
            }

            fn feed_cursor(item: &$m::cratestack_schema::Item) -> Option<Vec<u8>> {
                Some(item.id.to_be_bytes().to_vec())
            }

            fn other(
                &self,
                _db: &$m::cratestack_schema::Cratestack,
                _ctx: &CratestackContext,
                args: $m::cratestack_schema::procedures::other::Args,
                resume: Option<cratestack::ResumeFrom>,
                _authorized: $m::cratestack_schema::procedures::other::Authorized,
            ) -> impl cratestack::futures::Stream<
                Item = Result<$m::cratestack_schema::Item, CratestackError>,
            > + Send {
                cratestack::async_stream::stream! {
                    for id in ids_after(args.count, resume) {
                        yield Ok($m::cratestack_schema::Item { id });
                    }
                }
            }

            fn other_cursor(item: &$m::cratestack_schema::Item) -> Option<Vec<u8>> {
                Some(item.id.to_be_bytes().to_vec())
            }

            fn plain(
                &self,
                _db: &$m::cratestack_schema::Cratestack,
                _ctx: &CratestackContext,
                args: $m::cratestack_schema::procedures::plain::Args,
                _authorized: $m::cratestack_schema::procedures::plain::Authorized,
            ) -> impl cratestack::futures::Stream<
                Item = Result<$m::cratestack_schema::Item, CratestackError>,
            > + Send {
                cratestack::async_stream::stream! {
                    for id in 1..=args.count {
                        yield Ok($m::cratestack_schema::Item { id });
                    }
                }
            }
        }
    };
}

/// The tests both transports run.
#[macro_export]
macro_rules! resume_cases {
    () => {
        use cratestack_client_rust::ResumeTracker;
        use $crate::cose_client_resume_support::TOTAL;

        fn runtime(addr: std::net::SocketAddr) -> cratestack_client_rust::CratestackClient {
            cose_client_support::runtime(
                addr,
                cose_client_support::client_envelope(
                    cose_client_support::Kind::Ed25519,
                    cose_client_support::AUDIENCE,
                ),
            )
        }

        fn ids(range: std::ops::RangeInclusive<i64>) -> Vec<i64> {
            range.collect()
        }

        /// The first stream dies after its checkpoint at 80; what the caller
        /// verified is in `tracker`.
        async fn dropped_at_80() -> (std::net::SocketAddr, ResumeTracker, Read) {
            let addr = serve(Some(8)).await;
            let tracker = ResumeTracker::new();
            let first = read(
                runtime(addr).with_resume_tracker(&tracker),
                Stream::Feed,
                TOTAL,
            )
            .await;
            (addr, tracker, first)
        }

        #[tokio::test]
        async fn a_whole_stream_is_unchanged_by_resume_tracking() {
            let addr = serve(None).await;
            let tracker = ResumeTracker::new();
            let whole = read(
                runtime(addr).with_resume_tracker(&tracker),
                Stream::Feed,
                TOTAL,
            )
            .await;
            assert_eq!(
                whole,
                Read {
                    ids: ids(1..=TOTAL),
                    end: End::Complete
                }
            );
            // The terminal checkpoint is not resumable; the periodic one at 100 is.
            assert_eq!(tracker.latest().expect("a checkpoint").seq(), 100);
        }

        #[tokio::test]
        async fn a_stream_dropped_at_80_percent_resumes_with_exactly_the_remaining_items() {
            let (addr, tracker, first) = dropped_at_80().await;
            assert_eq!(
                first,
                Read {
                    ids: ids(1..=80),
                    end: End::Incomplete
                }
            );
            let token = tracker.latest().expect("a verified checkpoint");
            assert_eq!(token.seq(), 80);

            let rest = read(runtime(addr).resuming(token), Stream::Feed, TOTAL).await;
            assert_eq!(
                rest,
                Read {
                    ids: ids(81..=TOTAL),
                    end: End::Complete
                }
            );
        }

        #[tokio::test]
        async fn a_resumed_stream_that_drops_again_resumes_from_its_own_checkpoint() {
            let (addr, tracker, _) = dropped_at_80().await;
            let token = tracker.latest().expect("a verified checkpoint");
            // 100 items, the resumed chain has checkpoints at 90 and 100.
            let second = ResumeTracker::new();
            let rest = read(
                runtime(addr).with_resume_tracker(&second).resuming(token),
                Stream::Feed,
                TOTAL,
            )
            .await;
            assert_eq!(rest.end, End::Complete);
            assert_eq!(second.latest().expect("a checkpoint").seq(), 100);
            let empty = read(
                runtime(addr).resuming(second.latest().unwrap()),
                Stream::Feed,
                TOTAL,
            )
            .await;
            assert_eq!(
                empty,
                Read {
                    ids: vec![],
                    end: End::Complete
                }
            );
        }

        #[tokio::test]
        async fn a_forged_checkpoint_is_refused() {
            let (addr, tracker, _) = dropped_at_80().await;
            let genuine = tracker.latest().expect("a verified checkpoint");
            let mut checkpoint = genuine.checkpoint().clone();
            let mut frame = checkpoint.frame.to_vec();
            let last = frame.len() - 1;
            frame[last] ^= 1;
            checkpoint.frame = frame.into();
            let forged = cratestack_client_rust::ResumeToken::from_checkpoint(checkpoint);
            let refused = read(runtime(addr).resuming(forged), Stream::Feed, TOTAL).await;
            assert!(matches!(refused.end, End::Failed(_)), "{refused:?}");
            assert!(refused.ids.is_empty(), "{refused:?}");
        }

        #[tokio::test]
        async fn a_checkpoint_of_another_operation_is_refused() {
            let (addr, tracker, _) = dropped_at_80().await;
            let token = tracker.latest().expect("a verified checkpoint");
            let refused = read(runtime(addr).resuming(token), Stream::Other, TOTAL).await;
            assert!(matches!(refused.end, End::Failed(_)), "{refused:?}");
            assert!(refused.ids.is_empty(), "{refused:?}");
        }

        #[tokio::test]
        async fn a_stream_that_is_not_resumable_refuses_the_header() {
            let (addr, tracker, _) = dropped_at_80().await;
            let token = tracker.latest().expect("a verified checkpoint");
            let refused = read(runtime(addr).resuming(token), Stream::Plain, TOTAL).await;
            let End::Failed(message) = &refused.end else {
                panic!("{refused:?}")
            };
            assert!(message.contains("cannot be resumed"), "{message}");
            assert!(refused.ids.is_empty(), "{refused:?}");
        }
    };
}
