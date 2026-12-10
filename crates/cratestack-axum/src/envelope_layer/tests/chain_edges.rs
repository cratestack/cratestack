//! Chain mode at the edges (cratestack#1008): framing that does not follow
//! chunks, the time cadence, a signer that fails mid-stream, a Mac0 envelope,
//! and the cadence the builder accepts.

use std::time::Duration;

use cratestack_core::StreamCadence;
use cratestack_cose::CoseEnvelope;
use futures_util::stream::{self, StreamExt};
use http::StatusCode;
use tower::ServiceExt;

use super::chain_support::*;
use super::chain_verify::*;
use super::support::*;
use crate::envelope_layer::{EnvelopeLayer, EnvelopeMode, SealContext, ServerEnvelope};

const QUIET: StreamCadence = StreamCadence {
    items: 1000,
    bytes: usize::MAX,
    interval: Duration::from_secs(3600),
};

/// Items are found by parsing, not by chunk: one item split over chunks, and
/// several items in one chunk, chain exactly like one item per chunk.
#[tokio::test]
async fn framing_ignores_how_the_handler_chunked_its_body() {
    let whole = items_wire();
    let bodies = [
        vec![whole.concat()],
        whole
            .iter()
            .flat_map(|item| item.iter().map(|byte| vec![*byte]))
            .collect(),
        vec![vec![1, 2], vec![0x62, b'h'], vec![b'i', 3]],
    ];
    for chunks in bodies {
        let surface = Surface::Rest;
        let router = surface.router(surface.layer(QUIET), raw(chunks));
        let (request, digest) = surface.request(COSE_SEQ).await;
        let answer = send(&router, request).await;
        let opened = verify(
            &answer.body,
            &surface.call(),
            digest,
            answer.status,
            &client_envelope(),
        )
        .await
        .expect("verifies");
        assert_eq!(opened.items, items_wire());
    }
}

fn items_wire() -> Vec<Vec<u8>> {
    vec![vec![1], vec![2], vec![0x62, b'h', b'i'], vec![3]]
}

/// A body that stops inside an item is a failure the client can verify, not
/// a silent cut.
#[tokio::test]
async fn half_an_item_ends_in_a_signed_error() {
    let surface = Surface::Rpc;
    let router = surface.router(surface.layer(QUIET), raw(vec![vec![1], vec![0x62, b'h']]));
    let (request, digest) = surface.request(COSE_SEQ).await;
    let answer = send(&router, request).await;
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
        (opened.items, opened.end),
        (vec![vec![1]], End::Failed("internal".to_owned()))
    );
}

/// A stream with nothing more to say still gets its item covered: after
/// `interval`, without waiting for the next item or the end.
#[tokio::test(start_paused = true)]
async fn the_interval_checkpoints_a_slow_stream() {
    let hang: Handler = std::sync::Arc::new(|| {
        let source = stream::iter([Ok(serde_json::json!(1))]).chain(stream::pending());
        crate::transport::encode_cbor_sequence_stream_response(
            cratestack_codec_cbor::CborCodec,
            StatusCode::OK,
            source,
        )
        .expect("streams")
    });
    let cadence = StreamCadence {
        interval: Duration::from_secs(2),
        ..QUIET
    };
    let surface = Surface::Rest;
    let router = surface.router(surface.layer(cadence), hang);
    let (request, _) = surface.request(COSE_SEQ).await;
    let started = tokio::time::Instant::now();
    let mut body = router
        .oneshot(request)
        .await
        .expect("infallible")
        .into_body()
        .into_data_stream();
    assert_eq!(body.next().await.expect("item").expect("ok").as_ref(), &[1]);
    let checkpoint = body.next().await.expect("checkpoint").expect("ok");
    assert!(
        checkpoint.starts_with(&[0xd9, 0xbf, 0x05]),
        "{checkpoint:02x?}"
    );
    assert!(started.elapsed() >= Duration::from_secs(2));
}

/// A Mac0 holder could forge a chain, so a Mac0 envelope offers no sealer:
/// the layer then answers the sealed `406` a stream has always been.
#[test]
fn a_mac0_envelope_offers_no_chain_sealer() {
    let signer = cratestack_cose::HmacSigner::new(cratestack_cose::CoseAlg::Hmac256_256, [7u8; 32])
        .expect("signer");
    let envelope = CoseEnvelope::server(
        cratestack_cose::CoseMode::Mac0,
        std::sync::Arc::new(signer),
        std::sync::Arc::new(cratestack_cose::StaticVerifierResolver::new()),
        std::sync::Arc::new(cratestack_core::InMemoryNonceStore::new()),
    )
    .build()
    .expect("envelope");
    let call = Surface::Rest.call();
    let bind = call.binding(Some(cratestack_core::ResponseBinding {
        request: cratestack_cose::request_digest(b"x"),
        status: 200,
    }));
    let sealer = ServerEnvelope::stream_sealer(&envelope, &bind, QUIET, &SealContext::empty());
    assert!(sealer.expect("not misuse").is_none());
}

#[test]
fn a_zero_in_the_cadence_is_refused_at_build() {
    for cadence in [
        StreamCadence { items: 0, ..QUIET },
        StreamCadence { bytes: 0, ..QUIET },
        StreamCadence {
            interval: Duration::ZERO,
            ..QUIET
        },
    ] {
        let built = EnvelopeLayer::builder(server_envelope(), AUDIENCE, CONTRACTS)
            .policy(EnvelopeMode::Required)
            .rpc("")
            .stream_checkpoint(cadence)
            .build();
        assert!(built.is_err(), "{cadence:?}");
    }
}
