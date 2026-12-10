//! Chain mode under attack (ADR 0006 §6, "Test plan: Streams"): what a
//! verifier must reject, each cut from a real server answer on both
//! transports. A mutation is applied to the wire frames; the verifier is
//! `chain_support::verify`.

use std::time::Duration;

use cratestack_core::StreamCadence;

use super::chain_support::*;
use super::chain_verify::*;
use super::support::*;

/// Three items, a checkpoint after each pair and the terminal one.
pub const CADENCE: StreamCadence = StreamCadence {
    items: 2,
    bytes: usize::MAX,
    interval: Duration::from_secs(3600),
};

pub struct Served {
    pub surface: Surface,
    pub frames: Vec<Vec<u8>>,
    pub digest: cratestack_core::RequestDigest,
}

impl Served {
    pub async fn new(surface: Surface) -> Self {
        let router = surface.router(surface.layer(CADENCE), numbers(3));
        let (request, digest) = surface.request(COSE_SEQ).await;
        let answer = send(&router, request).await;
        let frames = frames(&answer.body);
        // 1, 2, checkpoint(2), 3, terminal(3).
        assert_eq!(frames.len(), 5, "{surface:?}");
        Self {
            surface,
            frames,
            digest,
        }
    }

    pub async fn verify(&self, frames: &[Vec<u8>]) -> Result<Opened, Fail> {
        self.verify_as(frames, &client_envelope()).await
    }

    pub async fn verify_as(
        &self,
        frames: &[Vec<u8>],
        client: &cratestack_cose::CoseEnvelope,
    ) -> Result<Opened, Fail> {
        let body = frames.concat();
        verify(
            &body,
            &self.surface.call(),
            self.digest,
            http::StatusCode::OK,
            client,
        )
        .await
    }
}

pub async fn each_surface(check: impl AsyncFn(Served)) {
    for surface in [Surface::Rest, Surface::Rpc] {
        check(Served::new(surface).await).await;
    }
}

#[tokio::test]
async fn the_untouched_stream_verifies() {
    each_surface(async |served| {
        let opened = served.verify(&served.frames).await.expect("control");
        assert_eq!((opened.items.len(), opened.checkpoints), (3, 2));
    })
    .await;
}

#[tokio::test]
async fn a_tampered_item_breaks_the_chain() {
    each_surface(async |served| {
        let mut frames = served.frames.clone();
        frames[1] = vec![0x09]; // 2 becomes 9: still one valid CBOR item.
        assert_eq!(
            served.verify(&frames).await.unwrap_err(),
            Fail::ChainMismatch
        );
    })
    .await;
}

#[tokio::test]
async fn a_dropped_item_breaks_the_chain() {
    each_surface(async |served| {
        let mut frames = served.frames.clone();
        frames.remove(1);
        assert_eq!(
            served.verify(&frames).await.unwrap_err(),
            Fail::ChainMismatch
        );
    })
    .await;
}

#[tokio::test]
async fn a_reordered_pair_of_items_breaks_the_chain() {
    each_surface(async |served| {
        let mut frames = served.frames.clone();
        frames.swap(0, 1);
        assert_eq!(
            served.verify(&frames).await.unwrap_err(),
            Fail::ChainMismatch
        );
    })
    .await;
}

#[tokio::test]
async fn an_injected_item_breaks_the_chain() {
    each_surface(async |served| {
        let mut frames = served.frames.clone();
        frames.insert(3, vec![0x07]);
        assert_eq!(
            served.verify(&frames).await.unwrap_err(),
            Fail::ChainMismatch
        );
    })
    .await;
}

#[tokio::test]
async fn a_stream_without_its_terminal_checkpoint_is_incomplete() {
    each_surface(async |served| {
        // Cut cleanly after the last item, and cut after the middle checkpoint.
        for keep in [4, 3, 2, 0] {
            assert_eq!(
                served.verify(&served.frames[..keep]).await.unwrap_err(),
                Fail::Incomplete,
                "{keep} frames"
            );
        }
        // Cut inside the terminal checkpoint: not even a whole frame.
        let mut cut = served.frames[..4].concat();
        cut.extend_from_slice(&served.frames[4][..served.frames[4].len() - 3]);
        let verdict = verify(
            &cut,
            &served.surface.call(),
            served.digest,
            http::StatusCode::OK,
            &client_envelope(),
        )
        .await;
        assert_eq!(verdict.unwrap_err(), Fail::Malformed);
    })
    .await;
}
