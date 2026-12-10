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
