//! The shared chain-mode and key-set vectors (ADR 0006 §6, §8; cratestack#1010).
//!
//! `tests/vectors/chain.json` and `keyset.json` hold hex only, so the wasm,
//! napi and TypeScript bindings check a signed stream and a pinned key set
//! against the same bytes Rust derived. This test re-derives both and compares;
//! it rewrites the files only under `CRATESTACK_COSE_WRITE_VECTORS=1`. Every
//! negative stream is also run through the real [`ChainVerifier`] here, so its
//! expected refusal is Rust's, not the file's say-so.

mod common;
#[path = "chain_vectors/resume.rs"]
mod resume;

use std::path::PathBuf;
use std::time::Duration;

use bytes::Bytes;
use common::{hex, response_to, rpc_request};
use cratestack_core::rpc::RpcErrorBody;
use cratestack_core::{Binding, StreamCadence, StreamEnd, StreamSealer};
use cratestack_cose::{
    ChainEnd, ChainError, ChainFrame, Checkpoint, CoseAlg, CoseVerifyKey, Ed25519Signer,
    ResumeCheckpoint,
    keyset::{encode_cose_keyset, pin_of},
};
use serde_json::{Value, json};

const ITEMS: [&[u8]; 3] = [
    &[0x01],
    &[0xa1, 0x61, 0x61, 0x02],
    &[0x63, 0x61, 0x62, 0x63],
];

async fn request() -> Vec<u8> {
    common::sealed_request(CoseAlg::Ed25519, &rpc_request())
        .await
        .to_vec()
}

fn bind(request: &[u8], status: u16) -> Binding<'static> {
    let mut bind = response_to(&rpc_request(), request, status);
    bind.payload_media_type = "application/cbor-seq".into();
    bind
}

/// 1, 2, checkpoint(2), 3, terminal(3): a checkpoint every second item.
async fn stream(request: &[u8], end: StreamEnd) -> Vec<Vec<u8>> {
    let cadence = StreamCadence {
        items: 2,
        bytes: usize::MAX,
        interval: Duration::from_secs(3600),
    };
    let server = common::server(CoseAlg::Ed25519, common::IAT);
    let mut sealer = server
        .chain_sealer(&bind(request, 200), cadence)
        .unwrap()
        .unwrap();
    let mut frames = Vec::new();
    for item in ITEMS {
        let sealed = sealer.seal_item(Bytes::from_static(item)).await.unwrap();
        frames.push(sealed.item.to_vec());
        frames.extend(sealed.checkpoint.map(|c| c.to_vec()));
    }
    frames.push(Box::new(sealer).finish(end).await.unwrap().to_vec());
    frames
}

/// What the real verifier makes of `frames`: its events, and the refusal (the
/// index of the frame it refused, `None` for `finish`, and the variant).
async fn run(
    request: &[u8],
    status: u16,
    frames: &[Vec<u8>],
) -> (Vec<Value>, Option<(Option<usize>, String)>) {
    let (events, refused, _) = run_from(request, status, frames, None).await;
    (events, refused)
}

/// [`run`], for the answer to a request that resumed `from` (cratestack#1019),
/// and the `seq` of the resumable checkpoint the verifier held after each frame.
async fn run_from(
    request: &[u8],
    status: u16,
    frames: &[Vec<u8>],
    from: Option<&ResumeCheckpoint>,
) -> (Vec<Value>, Option<(Option<usize>, String)>, Vec<Value>) {
    let client = common::client(CoseAlg::Ed25519, common::IAT, common::CTI_16);
    let mut verifier = match from {
        None => client.chain_verifier(bind(request, status)),
        Some(from) => client.resumed_chain_verifier(bind(request, status), from),
    }
    .unwrap()
    .unwrap();
    let mut events = Vec::new();
    let mut resumable = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        match verifier.frame(frame).await {
            Ok(ChainFrame::Item) => events.push(json!({"kind": "item"})),
            Ok(ChainFrame::Checkpoint(Checkpoint::Covers(covered))) => {
                events.push(json!({"kind": "covers", "covered": covered}));
            }
            Ok(ChainFrame::Checkpoint(Checkpoint::Terminal { covered, end })) => {
                events.push(match end {
                    ChainEnd::Complete => json!({"kind": "end", "covered": covered}),
                    ChainEnd::Failed(body) => {
                        json!({"kind": "end", "covered": covered, "failed": hex(&body)})
                    }
                });
            }
            Err(error) => return (events, Some((Some(index), variant(&error))), resumable),
        }
        resumable.push(json!(verifier.resume_checkpoint().map(|kept| kept.seq)));
    }
    match verifier.finish() {
        Ok(()) => (events, None, resumable),
        Err(error) => (events, Some((None, variant(&error))), resumable),
    }
}

fn variant(error: &ChainError) -> String {
    format!("{error:?}")
}

fn hexes(frames: &[Vec<u8>]) -> Vec<String> {
    frames.iter().map(|frame| hex(frame)).collect()
}

async fn positive(name: &str, request: &[u8], end: StreamEnd) -> Value {
    let frames = stream(request, end).await;
    let (events, refused) = run(request, 200, &frames).await;
    assert_eq!(refused, None, "{name} must verify");
    json!({"name": name, "status": 200, "frames": hexes(&frames), "events": events})
}

async fn negative(
    name: &str,
    request: &[u8],
    status: u16,
    frames: Vec<Vec<u8>>,
    expected: (Option<usize>, &str),
) -> Value {
    let (events, refused) = run(request, status, &frames).await;
    let refused = refused.unwrap_or_else(|| panic!("{name} must be refused"));
    assert_eq!(refused, (expected.0, expected.1.to_owned()), "{name}");
    json!({
        "name": name, "status": status, "frames": hexes(&frames), "events": events,
        "refused_at": expected.0, "error": expected.1,
    })
}

async fn chain_json() -> Value {
    let request = request().await;
    let frames = stream(&request, StreamEnd::Complete).await;
    assert_eq!(frames.len(), 5);
    let failure = RpcErrorBody {
        code: "unavailable".to_owned(),
        message: "try later".to_owned(),
        ..RpcErrorBody::default()
    };
    let other = stream(
        &common::sealed_request_at(CoseAlg::Ed25519, &rpc_request(), 1).await,
        StreamEnd::Complete,
    )
    .await;
    let mut tampered = frames.clone();
    tampered[1] = vec![0x09];
    let mut dropped = frames.clone();
    dropped.remove(1);
    let mut reordered = frames.clone();
    reordered.swap(0, 1);
    let mut injected = frames.clone();
    injected.insert(1, vec![0x07]);
    let mut repeated = frames.clone();
    repeated.insert(3, frames[2].clone());
    let mut trailing = frames.clone();
    trailing.push(vec![0x04]);
    let mut forged = frames.clone();
    forged.truncate(2);
    forged.push(vec![0xd9, 0xbf, 0x04, 0xa0]);
    let mut spliced = frames.clone();
    spliced[4] = other[4].clone();
    let mut negatives = vec![
        negative(
            "tampered-item",
            &request,
            200,
            tampered,
            (Some(2), "Mismatch"),
        )
        .await,
        negative(
            "dropped-item",
            &request,
            200,
            dropped,
            (Some(1), "Mismatch"),
        )
        .await,
        negative(
            "reordered-items",
            &request,
            200,
            reordered,
            (Some(2), "Mismatch"),
        )
        .await,
        negative(
            "injected-item",
            &request,
            200,
            injected,
            (Some(3), "Mismatch"),
        )
        .await,
        negative(
            "repeated-checkpoint",
            &request,
            200,
            repeated,
            (Some(3), "Sequence"),
        )
        .await,
        negative(
            "data-after-terminal",
            &request,
            200,
            trailing,
            (Some(5), "Trailing"),
        )
        .await,
        negative(
            "unsigned-error-item",
            &request,
            200,
            forged,
            (Some(2), "UnsignedError"),
        )
        .await,
        negative(
            "checkpoint-of-another-response",
            &request,
            200,
            spliced,
            (Some(4), "BadSignature"),
        )
        .await,
        negative(
            "another-status",
            &request,
            404,
            frames.clone(),
            (Some(2), "BadSignature"),
        )
        .await,
    ];
    for cut in 0..frames.len() {
        negatives.push(
            negative(
                &format!("cut-after-{cut}-frames"),
                &request,
                200,
                frames[..cut].to_vec(),
                (None, "Incomplete"),
            )
            .await,
        );
    }
    json!({
        "_comment": "Chain-mode (signed stream) vectors, ADR 0006 section 6. The server key is keys.json `ed25519`; the request is the unary case `request`, whose `cose` bytes the response binding hashes; the chain's payload type is application/cbor-seq. Checkpoint cadence: every 2 items. A verifier fed each `frames` entry in order yields `events` (item / covers / end); a negative one refuses at frame `refused_at` (null: the stream ended without its terminal checkpoint) with `error`, a variant name of cratestack-cose's ChainError that a binding need not reproduce (it reports a coarse rejection).",
        "key": "ed25519",
        "request": "rpc-request-sign1-ed25519-cti16",
        "positive": [
            positive("complete", &request, StreamEnd::Complete).await,
            positive("failed", &request, StreamEnd::Failed(failure)).await,
        ],
        "negative": negatives,
        "resume": resume::vectors().await,
    })
}

fn keyset_json() -> Value {
    let ed = common::ed25519().verify_key();
    let other = Ed25519Signer::from_seed(&common::OTHER_ED25519_SEED).verify_key();
    let p256 = common::p256().verify_key();
    let published: Vec<CoseVerifyKey> = vec![ed.clone(), p256.clone(), other.clone()];
    json!({
        "_comment": "A published COSE_KeySet (ADR 0006 section 8) and the pins (RFC 9679 thumbprints, unpadded base64url) a client took at enrolment. `keyset` holds `ed25519`, `p256` and `ed25519_other` of keys.json; a pinned resolver keeps only the pinned ones.",
        "keyset": hex(&encode_cose_keyset(&published).expect("encode")),
        "pins": {
            "ed25519": pin_of(&ed), "p256": pin_of(&p256), "ed25519_other": pin_of(&other),
        },
    })
}

fn check_or_write(name: &str, value: &Value) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/vectors")
        .join(name);
    let rendered = serde_json::to_string_pretty(value).expect("json") + "\n";
    if std::env::var("CRATESTACK_COSE_WRITE_VECTORS").as_deref() == Ok("1") {
        std::fs::write(&path, &rendered).expect("write vectors");
    }
    let on_disk: Value = serde_json::from_str(
        &std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{} missing: {error}", path.display())),
    )
    .expect("vector json");
    assert_eq!(&on_disk, value, "{name} does not match the derived vectors");
}

#[tokio::test]
async fn checked_in_chain_and_keyset_vectors_match() {
    check_or_write("chain.json", &chain_json().await);
    check_or_write("keyset.json", &keyset_json());
}

#[tokio::test]
async fn the_chain_request_is_the_unary_request_case() {
    let unary: Value = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/vectors/unary.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let case = unary["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "rpc-request-sign1-ed25519-cti16")
        .unwrap();
    assert_eq!(case["cose"], hex(&request().await));
}
