//! Both consumption modes against every way a signed stream can be touched:
//! the bytes are written by the real `ChainSealer`, cut and shuffled here,
//! and read through `ChainStream::pump`.

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use cratestack_core::{
    Binding, BoundHeaders, InMemoryNonceStore, PathParams, StreamCadence, StreamEnd, StreamSealer,
};
use cratestack_cose::{CoseEnvelope, CoseMode, Ed25519Signer, StaticVerifierResolver};
use futures_util::stream;

use super::{ChainStream, StreamConsumption};
use crate::error::ClientError;

pub(super) const OTHER: StreamConsumption = StreamConsumption::Optimistic;
pub(super) const BOTH: [StreamConsumption; 2] = [StreamConsumption::Verified, OTHER];

pub(super) fn key(seed: u8) -> Ed25519Signer {
    Ed25519Signer::from_seed(&[seed; 32])
}

pub(super) fn binding(request: u8) -> Binding<'static> {
    Binding {
        audience: Cow::Borrowed("payments"),
        method: Cow::Borrowed("POST"),
        route: Cow::Borrowed("procedure.list"),
        path_params: PathParams::EMPTY,
        query: None,
        contract_sha: [3; 32],
        payload_media_type: Cow::Borrowed("application/cbor-seq"),
        bound_headers: BoundHeaders::NONE,
        response: Some(cratestack_core::ResponseBinding {
            request: cratestack_cose::request_digest(&[request]),
            status: 200,
        }),
    }
}

pub(super) fn client_pinning(server: &Ed25519Signer) -> CoseEnvelope {
    CoseEnvelope::client(
        CoseMode::Sign1,
        Arc::new(key(9)),
        Arc::new(StaticVerifierResolver::new().with_key(server.verify_key())),
    )
    .build()
    .unwrap()
}

/// 1, 2, checkpoint(2), 3, terminal(3), as the server writes them.
pub(super) async fn frames(request: u8, end: StreamEnd) -> Vec<Vec<u8>> {
    let server = CoseEnvelope::server(
        CoseMode::Sign1,
        Arc::new(key(1)),
        Arc::new(StaticVerifierResolver::new()),
        Arc::new(InMemoryNonceStore::new()),
    )
    .build()
    .unwrap();
    let cadence = StreamCadence {
        items: 2,
        bytes: usize::MAX,
        interval: Duration::from_secs(60),
    };
    let mut sealer = server
        .chain_sealer(&binding(request), cadence)
        .unwrap()
        .unwrap();
    let mut out = Vec::new();
    for item in [1u8, 2, 3] {
        let sealed = sealer.seal_item(Bytes::from(vec![item])).await.unwrap();
        out.push(sealed.item.to_vec());
        out.extend(sealed.checkpoint.map(|c| c.to_vec()));
    }
    out.push(Box::new(sealer).finish(end).await.unwrap().to_vec());
    out
}

pub(super) async fn good() -> Vec<Vec<u8>> {
    frames(1, StreamEnd::Complete).await
}

/// What the caller saw: items, then how it ended.
#[derive(Debug, PartialEq)]
pub(super) enum Seen {
    Item(u8),
    Unverified,
    Incomplete,
    Failed,
    Other(String),
}

pub(super) async fn consume_with(
    client: &CoseEnvelope,
    chunks: Vec<Vec<u8>>,
    consumption: StreamConsumption,
) -> Vec<Seen> {
    let verifier = client.chain_verifier(binding(1)).unwrap().unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::channel(64);
    let chunks = stream::iter(
        chunks
            .into_iter()
            .map(|c| Ok::<_, ClientError>(Bytes::from(c))),
    );
    let chain = ChainStream {
        verifier,
        consumption,
        tracker: None,
    };
    chain.pump(chunks, tx, std::convert::identity).await;
    let mut seen = Vec::new();
    while let Some(next) = rx.recv().await {
        seen.push(match next {
            Ok(item) => Seen::Item(item),
            Err(ClientError::Envelope(crate::EnvelopeError::Unverified)) => Seen::Unverified,
            Err(ClientError::Envelope(crate::EnvelopeError::StreamIncomplete)) => Seen::Incomplete,
            Err(ClientError::InvalidResponse(text)) if text.starts_with("signed stream failed") => {
                Seen::Failed
            }
            Err(other) => Seen::Other(other.to_string()),
        });
    }
    seen
}

pub(super) async fn consume(frames: Vec<Vec<u8>>, consumption: StreamConsumption) -> Vec<Seen> {
    consume_with(&client_pinning(&key(1)), frames, consumption).await
}

pub(super) use Seen::{Failed, Incomplete, Item, Unverified};

#[path = "streaming_chain_attacks.rs"]
mod attacks;
#[path = "streaming_chain_live.rs"]
mod live;

#[tokio::test]
async fn an_untouched_stream_yields_every_item_in_both_modes() {
    for mode in BOTH {
        assert_eq!(
            consume(good().await, mode).await,
            [Item(1), Item(2), Item(3)]
        );
    }
}
