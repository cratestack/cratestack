//! Chain mode, the verifying half (ADR 0006 §6, cratestack#1009): what
//! [`ChainVerifier`] accepts of a stream the real [`ChainSealer`] wrote, and
//! every way it must refuse a stream someone touched.

mod common;

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use common::{answering, rpc_request};
use cratestack_core::rpc::RpcErrorBody;
use cratestack_core::{Binding, StreamCadence, StreamEnd, StreamSealer};
use cratestack_cose::{
    ChainEnd, ChainError, ChainFrame, ChainVerifier, Checkpoint, CoseAlg, CoseEnvelope,
    Ed25519Signer, StaticVerifierResolver,
};

fn bind(digest: u8) -> Binding<'static> {
    answering(
        &rpc_request(),
        cratestack_cose::request_digest(&[digest]),
        200,
    )
}

fn cadence() -> StreamCadence {
    StreamCadence {
        items: 2,
        bytes: usize::MAX,
        interval: Duration::from_secs(3600),
    }
}

async fn sealed(bind: &Binding<'static>, end: StreamEnd) -> Vec<Vec<u8>> {
    let server = common::server(CoseAlg::Ed25519, common::IAT);
    let mut sealer = server.chain_sealer(bind, cadence()).unwrap().unwrap();
    let mut frames = Vec::new();
    for item in [[1u8], [2], [3]] {
        let sealed = sealer
            .seal_item(Bytes::copy_from_slice(&item))
            .await
            .unwrap();
        frames.push(sealed.item.to_vec());
        frames.extend(sealed.checkpoint.map(|c| c.to_vec()));
    }
    frames.push(Box::new(sealer).finish(end).await.unwrap().to_vec());
    frames
}

/// 1, 2, checkpoint(2), 3, terminal(3).
async fn stream() -> Vec<Vec<u8>> {
    let frames = sealed(&bind(1), StreamEnd::Complete).await;
    assert_eq!(frames.len(), 5);
    frames
}

fn verifier_for(client: &CoseEnvelope, bind: Binding<'static>) -> ChainVerifier {
    client.chain_verifier(bind).unwrap().expect("Sign1")
}

fn client() -> CoseEnvelope {
    common::client(CoseAlg::Ed25519, common::IAT, common::CTI_16)
}

/// The whole body through a fresh verifier, then `finish`.
async fn run_with(
    client: &CoseEnvelope,
    bind: Binding<'static>,
    frames: &[Vec<u8>],
) -> Result<Vec<ChainFrame>, ChainError> {
    let mut verifier = verifier_for(client, bind);
    let mut seen = Vec::new();
    for frame in frames {
        seen.push(verifier.frame(frame).await?);
    }
    verifier.finish()?;
    Ok(seen)
}

async fn run(frames: &[Vec<u8>]) -> Result<Vec<ChainFrame>, ChainError> {
    run_with(&client(), bind(1), frames).await
}

#[tokio::test]
async fn the_untouched_stream_verifies_and_ends_complete() {
    let seen = run(&stream().await).await.unwrap();
    assert_eq!(
        seen,
        [
            ChainFrame::Item,
            ChainFrame::Item,
            ChainFrame::Checkpoint(Checkpoint::Covers(2)),
            ChainFrame::Item,
            ChainFrame::Checkpoint(Checkpoint::Terminal {
                covered: 3,
                end: ChainEnd::Complete
            }),
        ]
    );
}

#[tokio::test]
async fn an_empty_stream_is_only_its_terminal_checkpoint() {
    let server = common::server(CoseAlg::Ed25519, common::IAT);
    let sealer = server.chain_sealer(&bind(1), cadence()).unwrap().unwrap();
    let terminal = Box::new(sealer).finish(StreamEnd::Complete).await.unwrap();
    let seen = run(&[terminal.to_vec()]).await.unwrap();
    assert_eq!(
        seen,
        [ChainFrame::Checkpoint(Checkpoint::Terminal {
            covered: 0,
            end: ChainEnd::Complete
        })]
    );
}

#[tokio::test]
async fn a_failed_stream_hands_back_the_signed_error_body() {
    let body = RpcErrorBody {
        code: "unavailable".to_owned(),
        message: "try later".to_owned(),
        ..RpcErrorBody::default()
    };
    let frames = sealed(&bind(1), StreamEnd::Failed(body.clone())).await;
    let seen = run(&frames).await.unwrap();
    assert_eq!(
        seen.last(),
        Some(&ChainFrame::Checkpoint(Checkpoint::Terminal {
            covered: 3,
            end: ChainEnd::Failed(Bytes::from(body.to_deterministic_cbor())),
        }))
    );
}

#[tokio::test]
async fn a_tampered_item_breaks_the_chain() {
    let mut frames = stream().await;
    frames[1] = vec![0x09];
    assert_eq!(run(&frames).await.unwrap_err(), ChainError::Mismatch);
}

#[tokio::test]
async fn a_dropped_item_breaks_the_chain() {
    let mut frames = stream().await;
    frames.remove(1);
    assert_eq!(run(&frames).await.unwrap_err(), ChainError::Mismatch);
}

#[tokio::test]
async fn a_reordered_pair_of_items_breaks_the_chain() {
    let mut frames = stream().await;
    frames.swap(0, 1);
    assert_eq!(run(&frames).await.unwrap_err(), ChainError::Mismatch);
}

#[tokio::test]
async fn an_injected_item_breaks_the_chain() {
    let mut frames = stream().await;
    frames.insert(1, vec![0x07]);
    assert_eq!(run(&frames).await.unwrap_err(), ChainError::Mismatch);
}

#[tokio::test]
async fn a_stream_without_its_terminal_checkpoint_is_incomplete() {
    let frames = stream().await;
    // Cut at every boundary, including the empty body.
    for len in 0..frames.len() {
        assert_eq!(
            run(&frames[..len]).await.unwrap_err(),
            ChainError::Incomplete,
            "cut at {len}"
        );
    }
}

#[tokio::test]
async fn a_checkpoint_of_another_response_is_refused() {
    let other = sealed(&bind(2), StreamEnd::Complete).await;
    let mut frames = stream().await;
    // The same items, so the hash would match: only the binding differs.
    frames[4] = other[4].clone();
    assert_eq!(run(&frames).await.unwrap_err(), ChainError::BadSignature);
    // Another status is another binding too.
    let mut not_found = bind(1);
    not_found.response.as_mut().unwrap().status = 404;
    assert_eq!(
        run_with(&client(), not_found, &stream().await)
            .await
            .unwrap_err(),
        ChainError::BadSignature
    );
}

#[tokio::test]
async fn a_stream_signed_by_another_key_is_refused() {
    let pinned = Ed25519Signer::from_seed(&common::OTHER_ED25519_SEED);
    let client = CoseEnvelope::client(
        CoseAlg::Ed25519.mode(),
        common::signer(CoseAlg::Ed25519),
        Arc::new(StaticVerifierResolver::new().with_key(pinned.verify_key())),
    )
    .build()
    .unwrap();
    assert_eq!(
        run_with(&client, bind(1), &stream().await)
            .await
            .unwrap_err(),
        ChainError::BadSignature
    );
}

#[tokio::test]
async fn a_repeated_checkpoint_does_not_advance() {
    let mut frames = stream().await;
    frames.insert(3, frames[2].clone());
    assert_eq!(run(&frames).await.unwrap_err(), ChainError::Sequence);
}

#[tokio::test]
async fn nothing_may_follow_the_terminal_checkpoint() {
    for extra in [vec![0x04], stream().await[2].clone()] {
        let mut frames = stream().await;
        frames.push(extra);
        assert_eq!(run(&frames).await.unwrap_err(), ChainError::Trailing);
    }
}

#[tokio::test]
async fn an_unsigned_error_item_is_a_forgery() {
    let mut frames = stream().await;
    frames.truncate(2);
    frames.push(vec![0xd9, 0xbf, 0x04, 0xa0]);
    assert_eq!(run(&frames).await.unwrap_err(), ChainError::UnsignedError);
}

#[tokio::test]
async fn an_item_that_is_a_cose_sign1_is_an_item_not_a_checkpoint() {
    let server = common::server(CoseAlg::Ed25519, common::IAT);
    let mut sealer = server.chain_sealer(&bind(1), cadence()).unwrap().unwrap();
    // A real COSE_Sign1 (tag 18) as a data item: what a signed payload in a
    // list would be.
    let nested = common::sealed_request(CoseAlg::Ed25519, &rpc_request()).await;
    let sealed = sealer.seal_item(nested.clone()).await.unwrap();
    let terminal = Box::new(sealer).finish(StreamEnd::Complete).await.unwrap();
    let frames = [sealed.item.to_vec(), terminal.to_vec()];
    let seen = run(&frames).await.unwrap();
    assert_eq!(seen[0], ChainFrame::Item);
}

#[tokio::test]
async fn a_mac0_envelope_cannot_verify_a_chain() {
    let client = common::client(CoseAlg::Hmac256_64, common::IAT, common::CTI_16);
    assert!(client.chain_verifier(bind(1)).unwrap().is_none());
}

#[tokio::test]
async fn a_verifier_for_a_request_binding_or_a_server_is_misuse() {
    assert!(client().chain_verifier(rpc_request()).is_err());
    let server = common::server(CoseAlg::Ed25519, common::IAT);
    assert!(server.chain_verifier(bind(1)).is_err());
}
