//! More attacks on chain mode (cratestack#1008): the key, the terminal
//! checkpoint, a splice from another response, and the two tag look-alikes.

use cratestack_cose::Ed25519Signer;

use super::chain_attacks::{CADENCE, Served, each_surface};
use super::chain_support::*;
use super::chain_verify::*;
use super::support::*;

#[tokio::test]
async fn a_checkpoint_signed_by_another_key_is_rejected() {
    each_surface(async |served| {
        let other = Ed25519Signer::from_seed(&std::array::from_fn(|i| 0x20 + i as u8));
        assert_eq!(
            served
                .verify_as(&served.frames, &client_pinning(other))
                .await
                .unwrap_err(),
            Fail::BadSignature
        );
    })
    .await;
}

#[tokio::test]
async fn a_forged_unsigned_error_in_place_of_the_terminal_checkpoint_is_rejected() {
    each_surface(async |served| {
        let mut frames = served.frames.clone();
        // `Tag(48900, {"code": "internal", "message": "x"})`.
        let mut forged = vec![0xd9, 0xbf, 0x04, 0xa2];
        forged.extend_from_slice(b"\x64code\x68internal\x67message\x61x");
        *frames.last_mut().unwrap() = forged;
        assert_eq!(
            served.verify(&frames).await.unwrap_err(),
            Fail::UnsignedError
        );
    })
    .await;
}

#[tokio::test]
async fn items_after_the_terminal_checkpoint_are_rejected() {
    each_surface(async |served| {
        let mut frames = served.frames.clone();
        frames.push(vec![0x05]);
        assert_eq!(served.verify(&frames).await.unwrap_err(), Fail::Trailing);
    })
    .await;
}

/// A checkpoint is bound to its own request: the terminal checkpoint of
/// another answer, spliced on, fails its signature.
#[tokio::test]
async fn a_checkpoint_from_another_response_is_rejected() {
    for surface in [Surface::Rest, Surface::Rpc] {
        let (one, other) = (Served::new(surface).await, Served::new(surface).await);
        assert_ne!(one.digest, other.digest);
        let mut frames = one.frames.clone();
        *frames.last_mut().unwrap() = other.frames.last().unwrap().clone();
        assert_eq!(
            one.verify(&frames).await.unwrap_err(),
            Fail::BadSignature,
            "{surface:?}"
        );
    }
}

/// A checkpoint is told from data by its tag: an item that is itself a
/// tagged COSE_Sign1 (`18([h'', {}, h'', h''])`) is data, and is hashed and
/// released like any other.
#[tokio::test]
async fn a_cose_sign1_item_is_data_not_a_checkpoint() {
    let sign1_item = vec![0xd2, 0x84, 0x40, 0xa0, 0x40, 0x40];
    for surface in [Surface::Rest, Surface::Rpc] {
        let router = surface.router(surface.layer(CADENCE), raw(vec![sign1_item.clone()]));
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
        assert_eq!(opened.items, std::slice::from_ref(&sign1_item));
        assert_eq!(opened.checkpoints, 1);
    }
}

/// The reverse: an item that leads with the checkpoint tag would be read as
/// a checkpoint, so the server will not sign it as data. The stream ends in
/// a signed error instead.
#[tokio::test]
async fn an_item_leading_with_the_checkpoint_tag_ends_the_stream_in_a_signed_error() {
    let lookalike = vec![0xd9, 0xbf, 0x05, 0x01];
    for surface in [Surface::Rest, Surface::Rpc] {
        let router = surface.router(
            surface.layer(CADENCE),
            raw(vec![vec![1], lookalike.clone(), vec![3]]),
        );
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
        assert_eq!(opened.items, [vec![1u8]]);
        assert_eq!(opened.end, End::Failed("internal".to_owned()));
    }
}
