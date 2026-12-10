//! Chain mode, the signing half (ADR 0006 §6, cratestack#1008): what one
//! sealer writes, checked by a verifier written here from the ADR's
//! formulas alone (the real verifier is cratestack#1009).

mod common;

use bytes::Bytes;
use common::{response_to, rpc_request};
use cratestack_core::rpc::{RPC_STREAM_CHECKPOINT_TAG, RpcErrorBody};
use cratestack_core::{Binding, CratestackError, StreamCadence, StreamEnd, StreamSealer};
use cratestack_cose::{CoseAlg, CoseEnvelope, external_aad};
use sha2::{Digest, Sha256};

/// What a checkpoint says, after its signature verified.
#[derive(Debug, PartialEq)]
struct Checkpoint {
    seq: u64,
    hash: [u8; 32],
    end: Option<Vec<u8>>,
}

fn bind() -> Binding<'static> {
    response_to(&rpc_request(), b"the sealed request", 200)
}

fn server() -> CoseEnvelope {
    common::server(CoseAlg::Ed25519, common::IAT)
}

fn sealer(cadence: StreamCadence) -> cratestack_cose::ChainSealer {
    server()
        .chain_sealer(&bind(), cadence)
        .expect("sealer")
        .expect("Sign1 seals a chain")
}

fn quiet() -> StreamCadence {
    StreamCadence {
        items: 1000,
        bytes: usize::MAX,
        interval: std::time::Duration::from_secs(60),
    }
}

/// `h₀`, `hᵢ` as the ADR writes them.
fn chain(bind: &Binding<'_>, items: &[&[u8]]) -> [u8; 32] {
    let mut hash: [u8; 32] = Sha256::digest(external_aad(bind).expect("aad")).into();
    for item in items {
        hash = Sha256::new()
            .chain_update(hash)
            .chain_update(item)
            .finalize()
            .into();
    }
    hash
}

/// Verify one checkpoint as a client would: `Tag(48901)`, then a Sign1
/// opened under `bind` with the server's key.
async fn verify(bytes: &[u8], bind: &Binding<'_>) -> Result<Checkpoint, CratestackError> {
    let mut tag = vec![0xd9];
    tag.extend(
        u16::try_from(RPC_STREAM_CHECKPOINT_TAG)
            .expect("16 bits")
            .to_be_bytes(),
    );
    assert!(bytes.starts_with(&tag), "not a Tag(48901): {bytes:02x?}");
    let inner = Bytes::copy_from_slice(&bytes[3..]);
    let opened = common::client(CoseAlg::Ed25519, common::IAT, common::CTI_16)
        .open_response(inner, bind)
        .await?;
    Ok(parse(&opened.payload))
}

fn parse(payload: &[u8]) -> Checkpoint {
    let elements = usize::from(payload[0] & 0x1f);
    assert_eq!(payload[0] >> 5, 4, "an array");
    let (seq, rest) = match payload[1] {
        head @ 0..=23 => (u64::from(head), &payload[2..]),
        0x18 => (u64::from(payload[2]), &payload[3..]),
        0x19 => (
            u64::from(u16::from_be_bytes([payload[2], payload[3]])),
            &payload[4..],
        ),
        other => panic!("test seq head {other:#x}"),
    };
    assert_eq!(&rest[..2], &[0x58, 32], "a 32-byte bstr");
    let hash = rest[2..34].try_into().expect("32 bytes");
    let end = (elements == 3).then(|| rest[34..].to_vec());
    assert_eq!(elements, 2 + usize::from(end.is_some()));
    Checkpoint { seq, hash, end }
}

async fn finish(sealer: cratestack_cose::ChainSealer, end: StreamEnd) -> Bytes {
    Box::new(sealer)
        .finish(end)
        .await
        .expect("terminal checkpoint")
}

#[tokio::test]
async fn a_complete_stream_ends_in_a_verified_terminal_checkpoint() {
    let mut sealer = sealer(quiet());
    for item in [&[1u8][..], &[2], &[0x62, b'h', b'i']] {
        let sealed = sealer
            .seal_item(Bytes::copy_from_slice(item))
            .await
            .expect("item");
        assert_eq!(sealed.item.as_ref(), item, "items stay bare");
        assert!(sealed.checkpoint.is_none());
    }
    let terminal = finish(sealer, StreamEnd::Complete).await;
    let checkpoint = verify(&terminal, &bind()).await.expect("verifies");
    assert_eq!(checkpoint.seq, 3);
    assert_eq!(
        checkpoint.hash,
        chain(&bind(), &[&[1], &[2], &[0x62, b'h', b'i']])
    );
    assert_eq!(checkpoint.end, Some(vec![0xf5]), "end: true");
}

#[tokio::test]
async fn an_empty_stream_still_has_its_terminal_checkpoint() {
    let terminal = finish(sealer(quiet()), StreamEnd::Complete).await;
    let checkpoint = verify(&terminal, &bind()).await.expect("verifies");
    assert_eq!((checkpoint.seq, checkpoint.hash), (0, chain(&bind(), &[])));
}

#[tokio::test]
async fn a_failed_stream_carries_the_error_body_in_the_terminal_checkpoint() {
    let body = RpcErrorBody {
        code: "unavailable".to_owned(),
        message: "try later".to_owned(),
        ..RpcErrorBody::default()
    };
    let mut sealer = sealer(quiet());
    sealer
        .seal_item(Bytes::from_static(&[1]))
        .await
        .expect("item");
    let terminal = finish(sealer, StreamEnd::Failed(body.clone())).await;
    let checkpoint = verify(&terminal, &bind()).await.expect("verifies");
    assert_eq!(checkpoint.end, Some(body.to_deterministic_cbor()));
}

#[tokio::test]
async fn the_item_and_byte_cadences_emit_checkpoints_covering_what_came_before() {
    let mut by_items = sealer(StreamCadence {
        items: 2,
        ..quiet()
    });
    assert!(
        by_items
            .seal_item(Bytes::from_static(&[1]))
            .await
            .unwrap()
            .checkpoint
            .is_none()
    );
    let due = by_items
        .seal_item(Bytes::from_static(&[2]))
        .await
        .unwrap()
        .checkpoint;
    let checkpoint = verify(&due.expect("due at 2 items"), &bind())
        .await
        .unwrap();
    assert_eq!((checkpoint.seq, checkpoint.end), (2, None));
    assert_eq!(checkpoint.hash, chain(&bind(), &[&[1], &[2]]));
    assert!(
        by_items.checkpoint_now().await.unwrap().is_none(),
        "nothing uncovered"
    );

    let mut by_bytes = sealer(StreamCadence {
        bytes: 3,
        ..quiet()
    });
    assert!(
        by_bytes
            .seal_item(Bytes::from_static(&[1, 2]))
            .await
            .unwrap()
            .checkpoint
            .is_none()
    );
    assert!(
        by_bytes
            .seal_item(Bytes::from_static(&[3]))
            .await
            .unwrap()
            .checkpoint
            .is_some()
    );

    let mut by_time = sealer(quiet());
    by_time.seal_item(Bytes::from_static(&[9])).await.unwrap();
    let now = by_time
        .checkpoint_now()
        .await
        .unwrap()
        .expect("one uncovered item");
    assert_eq!(verify(&now, &bind()).await.unwrap().seq, 1);
    // The terminal checkpoint's seq keeps counting; it never restarts.
    let terminal = finish(by_time, StreamEnd::Complete).await;
    assert_eq!(verify(&terminal, &bind()).await.unwrap().seq, 1);
}

#[tokio::test]
async fn the_same_stream_is_the_same_bytes_and_a_different_order_is_a_different_chain() {
    let run = |items: [&'static [u8]; 2]| async move {
        let mut sealer = sealer(quiet());
        for item in items {
            sealer.seal_item(Bytes::from_static(item)).await.unwrap();
        }
        finish(sealer, StreamEnd::Complete).await
    };
    let forward = run([&[1], &[2]]).await;
    assert_eq!(
        forward,
        run([&[1], &[2]]).await,
        "Ed25519 and the encoding are deterministic"
    );
    let swapped = run([&[2], &[1]]).await;
    assert_ne!(
        verify(&forward, &bind()).await.unwrap().hash,
        verify(&swapped, &bind()).await.unwrap().hash
    );
}

#[tokio::test]
async fn a_checkpoint_does_not_verify_for_another_request_status_or_key() {
    let terminal = finish(sealer(quiet()), StreamEnd::Complete).await;
    verify(&terminal, &bind()).await.expect("control");
    let other_request = response_to(&rpc_request(), b"another request", 200);
    let other_status = response_to(&rpc_request(), b"the sealed request", 500);
    let other_route = Binding {
        route: "model.Payment.refund".into(),
        ..bind()
    };
    for wrong in [other_request, other_status, other_route] {
        assert!(matches!(
            verify(&terminal, &wrong).await,
            Err(CratestackError::Unauthorized(_))
        ));
    }
    // The wrong key: a client that pins another server key.
    let pinned_elsewhere = CoseEnvelope::client(
        cratestack_cose::CoseMode::Sign1,
        common::signer(CoseAlg::Ed25519),
        std::sync::Arc::new(cratestack_cose::StaticVerifierResolver::new().with_key(
            cratestack_cose::Ed25519Signer::from_seed(&common::OTHER_ED25519_SEED).verify_key(),
        )),
    )
    .build()
    .unwrap();
    let inner = Bytes::copy_from_slice(&terminal[3..]);
    assert!(
        pinned_elsewhere
            .open_response(inner, &bind())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn one_flipped_bit_anywhere_in_a_checkpoint_fails() {
    let terminal = finish(sealer(quiet()), StreamEnd::Complete).await;
    for index in 3..terminal.len() {
        let mut forged = terminal.to_vec();
        forged[index] ^= 1;
        assert!(
            verify(&forged, &bind()).await.is_err(),
            "byte {index} was not covered"
        );
    }
}

#[test]
fn only_a_server_sealing_sign1_for_a_response_makes_a_chain() {
    let mac0 = common::server(CoseAlg::Hmac256_256, common::IAT);
    assert!(
        mac0.chain_sealer(&bind(), quiet())
            .expect("not misuse")
            .is_none()
    );
    let client = common::client(CoseAlg::Ed25519, common::IAT, common::CTI_16);
    assert!(client.chain_sealer(&bind(), quiet()).is_err());
    assert!(
        server().chain_sealer(&rpc_request(), quiet()).is_err(),
        "a request binding"
    );
}
