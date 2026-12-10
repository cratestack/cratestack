//! A resumable stream's checkpoints carry a `resume` token (cratestack#1019);
//! the client's chain verifier (cratestack#1009) reads them as ordinary ones.

mod common;

use bytes::Bytes;
use common::{response_to, rpc_request};
use cratestack_core::{StreamCadence, StreamEnd, StreamSealer};
use cratestack_cose::{ChainEnd, ChainFrame, Checkpoint, CoseAlg};

#[tokio::test]
async fn a_checkpoint_carrying_a_resume_token_verifies_as_an_ordinary_one() {
    let bind = response_to(&rpc_request(), b"body", 200);
    let server = common::server(CoseAlg::Ed25519, common::IAT);
    let cadence = StreamCadence {
        items: 2,
        bytes: usize::MAX,
        interval: std::time::Duration::from_secs(60),
    };
    let mut sealer = server.chain_sealer(&bind, cadence).unwrap().unwrap();
    let mut frames = Vec::new();
    for item in [[1u8], [2], [3]] {
        sealer.note_resume(Bytes::from_static(b"cursor"));
        let sealed = sealer
            .seal_item(Bytes::copy_from_slice(&item))
            .await
            .unwrap();
        frames.push(sealed.item.to_vec());
        frames.extend(sealed.checkpoint.map(|c| c.to_vec()));
    }
    frames.push(
        Box::new(sealer)
            .finish(StreamEnd::Complete)
            .await
            .unwrap()
            .to_vec(),
    );

    let client = common::client(CoseAlg::Ed25519, common::IAT, common::CTI_16);
    let mut verifier = client.chain_verifier(bind).unwrap().expect("Sign1");
    let mut seen = Vec::new();
    for frame in &frames {
        seen.push(verifier.frame(frame).await.expect("verifies"));
    }
    verifier.finish().expect("ends");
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

/// Items 1..=`n` sealed with a cursor, every `every` items a checkpoint;
/// returns the frames (items and checkpoints) in wire order.
async fn sealed(
    mut sealer: cratestack_cose::ChainSealer,
    items: std::ops::RangeInclusive<u8>,
) -> (Vec<Vec<u8>>, cratestack_cose::ChainSealer) {
    let mut frames = Vec::new();
    for item in items {
        sealer.note_resume(Bytes::from_static(b"cursor"));
        let sealed = sealer.seal_item(Bytes::copy_from_slice(&[item])).await;
        let sealed = sealed.unwrap();
        frames.push(sealed.item.to_vec());
        frames.extend(sealed.checkpoint.map(|c| c.to_vec()));
    }
    (frames, sealer)
}

fn cadence() -> StreamCadence {
    StreamCadence {
        items: 2,
        bytes: usize::MAX,
        interval: std::time::Duration::from_secs(60),
    }
}

#[tokio::test]
async fn a_verifier_keeps_the_last_resumable_checkpoint_and_the_resumed_chain_verifies() {
    let server = common::server(CoseAlg::Ed25519, common::IAT);
    let client = common::client(CoseAlg::Ed25519, common::IAT, common::CTI_16);
    let first = response_to(&rpc_request(), b"first", 200);
    let (frames, _) = sealed(
        server.chain_sealer(&first, cadence()).unwrap().unwrap(),
        1..=5,
    )
    .await;

    // The client got everything up to the checkpoint over 4 (then the link
    // dropped, before the terminal one).
    let mut verifier = client.chain_verifier(first.clone()).unwrap().unwrap();
    assert!(verifier.resume_checkpoint().is_none());
    for frame in &frames {
        verifier.frame(frame).await.expect("verifies");
    }
    let kept = verifier
        .resume_checkpoint()
        .expect("a resumable checkpoint")
        .clone();
    assert_eq!(kept.seq, 4);

    // The server takes it back under a new request and continues.
    let second = response_to(&rpc_request(), b"second", 200);
    let point = server
        .open_resume(&second, &kept.frame)
        .await
        .unwrap()
        .expect("resumes");
    let resumed = server
        .resumed_chain_sealer(&second, cadence(), &point)
        .unwrap()
        .unwrap();
    let (mut rest, resumed) = sealed(resumed, 5..=6).await;
    rest.push(
        Box::new(resumed)
            .finish(StreamEnd::Complete)
            .await
            .unwrap()
            .to_vec(),
    );

    let mut verifier = client
        .resumed_chain_verifier(second.clone(), &kept)
        .unwrap()
        .expect("Sign1");
    assert_eq!(verifier.resume_checkpoint(), Some(&kept));
    let mut seen = Vec::new();
    for frame in &rest {
        seen.push(verifier.frame(frame).await.expect("continues"));
    }
    verifier.finish().expect("ends");
    assert_eq!(
        seen.last(),
        Some(&ChainFrame::Checkpoint(Checkpoint::Terminal {
            covered: 6,
            end: ChainEnd::Complete
        }))
    );

    // A verifier that starts from the top does not take the continuation.
    let mut fresh = client.chain_verifier(second).unwrap().unwrap();
    let mut failed = false;
    for frame in &rest {
        failed |= fresh.frame(frame).await.is_err();
    }
    assert!(
        failed,
        "the continuation only verifies from the kept checkpoint"
    );
}
