//! Chain mode, resuming (ADR 0006 §6, cratestack#1019): what a resumable
//! stream's checkpoints carry, and what `open_resume` accepts back.

mod common;

use bytes::Bytes;
use common::{response_to, rpc_request};
use cratestack_core::{
    Binding, CratestackError, ResumePoint, StreamCadence, StreamEnd, StreamSealer,
};
use cratestack_cose::{CoseAlg, CoseEnvelope, external_aad};
use sha2::{Digest, Sha256};

fn bind(body: &[u8]) -> Binding<'static> {
    response_to(&rpc_request(), body, 200)
}

fn every(items: u32) -> StreamCadence {
    StreamCadence {
        items,
        bytes: usize::MAX,
        interval: std::time::Duration::from_secs(60),
    }
}

fn server(alg: CoseAlg) -> CoseEnvelope {
    common::server(alg, common::IAT)
}

fn extend(hash: [u8; 32], item: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(hash)
        .chain_update(item)
        .finalize()
        .into()
}

fn h0(bind: &Binding<'_>) -> [u8; 32] {
    Sha256::digest(external_aad(bind).expect("aad")).into()
}

/// Two items sealed with `cursor` noted before each, the checkpoint after
/// the second.
async fn issued(server: &CoseEnvelope, bind: &Binding<'_>) -> Bytes {
    let mut sealer = server.chain_sealer(bind, every(2)).unwrap().unwrap();
    sealer.note_resume(Bytes::from_static(b"cursor-1"));
    sealer.seal_item(Bytes::from_static(&[1])).await.unwrap();
    sealer.note_resume(Bytes::from_static(b"cursor-2"));
    sealer
        .seal_item(Bytes::from_static(&[2]))
        .await
        .unwrap()
        .checkpoint
        .expect("due")
}

#[tokio::test]
async fn a_checkpoint_resumes_under_a_new_request_and_the_chain_continues() {
    for alg in [CoseAlg::Ed25519, CoseAlg::Esp256] {
        let server = server(alg);
        let first = bind(b"the first request");
        let checkpoint = issued(&server, &first).await;

        // A new request: another digest, the same operation.
        let second = bind(b"the resumed request");
        let point = server
            .open_resume(&second, &checkpoint)
            .await
            .unwrap()
            .expect("resumes");
        assert_eq!(point.seq, 2);
        assert_eq!(point.hash, extend(extend(h0(&first), &[1]), &[2]));
        assert_eq!(point.opaque.as_ref(), b"cursor-2");

        // The resumed chain continues the hash, and signs under `second`.
        let mut resumed = server
            .resumed_chain_sealer(&second, every(1), &point)
            .unwrap()
            .unwrap();
        resumed.note_resume(Bytes::from_static(b"cursor-3"));
        let sealed = resumed.seal_item(Bytes::from_static(&[3])).await.unwrap();
        let again = server
            .open_resume(&second, &sealed.checkpoint.expect("every item"))
            .await
            .unwrap()
            .expect("a resumed stream is resumable in turn");
        assert_eq!(again.seq, 3, "{alg:?}");
        assert_eq!(again.hash, extend(point.hash, &[3]), "{alg:?}");
        let end = Box::new(resumed).finish(StreamEnd::Complete).await.unwrap();
        assert!(
            server.open_resume(&second, &end).await.is_err(),
            "terminal: nothing to resume"
        );
    }
}

#[tokio::test]
async fn what_is_not_a_checkpoint_this_server_issued_for_this_operation_is_unauthorized() {
    let server = server(CoseAlg::Ed25519);
    let first = bind(b"first");
    let checkpoint = issued(&server, &first).await;
    let unauthorized = |result: Result<Option<ResumePoint>, CratestackError>, what: &str| {
        assert!(
            matches!(result, Err(CratestackError::Unauthorized(_))),
            "{what}: {result:?}"
        );
    };
    unauthorized(
        server.open_resume(&bind(b"x"), &checkpoint[1..]).await,
        "tag cut",
    );
    unauthorized(server.open_resume(&bind(b"x"), &[]).await, "empty");
    // Another operation: another route in the AAD.
    let mut other = bind(b"x");
    other.route = "procedure.other".into();
    unauthorized(
        server.open_resume(&other, &checkpoint).await,
        "another route",
    );
    let mut other = bind(b"x");
    other.contract_sha = common::other_contract_sha();
    unauthorized(
        server.open_resume(&other, &checkpoint).await,
        "another contract",
    );
    // A checkpoint of a stream whose producer gave no cursor.
    let mut bare = server.chain_sealer(&first, every(1)).unwrap().unwrap();
    let no_cursor = bare
        .seal_item(Bytes::from_static(&[1]))
        .await
        .unwrap()
        .checkpoint
        .unwrap();
    unauthorized(
        server.open_resume(&bind(b"x"), &no_cursor).await,
        "no cursor",
    );
    // Another server's checkpoint (another key, the same shape).
    let impostor = CoseEnvelope::server(
        CoseAlg::Ed25519.mode(),
        std::sync::Arc::new(cratestack_cose::Ed25519Signer::from_seed(
            &common::OTHER_ED25519_SEED,
        )),
        common::resolver(),
        std::sync::Arc::new(cratestack_core::InMemoryNonceStore::new()),
    )
    .build()
    .unwrap();
    let theirs = issued(&impostor, &first).await;
    unauthorized(
        server.open_resume(&bind(b"x"), &theirs).await,
        "another server's key",
    );
}

#[tokio::test]
async fn an_envelope_that_cannot_chain_or_does_not_know_its_key_cannot_resume() {
    let mac0 = common::server(CoseAlg::Hmac256_64, common::IAT);
    assert!(
        mac0.open_resume(&bind(b"x"), &[0xd9, 0xbf, 0x05])
            .await
            .unwrap()
            .is_none()
    );
    let sealer_less = mac0.chain_sealer(&bind(b"x"), every(1)).unwrap();
    assert!(sealer_less.is_none());
}
