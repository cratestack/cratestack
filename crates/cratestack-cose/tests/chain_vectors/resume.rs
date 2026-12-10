//! The resumable half of `chain.json` (cratestack#1019): a stream a link
//! dropped, the checkpoint the client kept, and the continuation the server
//! sealed for the resumed request. Every expectation is run through the real
//! [`cratestack_cose::ChainVerifier`], seeded as `resumed_chain_verifier`
//! seeds it, so the bindings check Rust's verdicts.

use bytes::Bytes;
use cratestack_core::{StreamCadence, StreamEnd, StreamSealer};
use cratestack_cose::{ChainSealer, CoseAlg, ResumeCheckpoint};
use serde_json::{Value, json};

use super::common::{self, hex, rpc_request};
use super::{bind, hexes, request, run_from};

fn cadence() -> StreamCadence {
    StreamCadence {
        items: 2,
        bytes: usize::MAX,
        interval: std::time::Duration::from_secs(3600),
    }
}

/// Items `from..=to` (each the one-byte CBOR integer), each noting its cursor.
async fn seal(mut sealer: ChainSealer, from: u8, to: u8) -> (Vec<Vec<u8>>, ChainSealer) {
    let mut frames = Vec::new();
    for item in from..=to {
        sealer.note_resume(Bytes::from_static(b"cursor"));
        let sealed = sealer.seal_item(Bytes::copy_from_slice(&[item])).await;
        let sealed = sealed.expect("seal");
        frames.push(sealed.item.to_vec());
        frames.extend(sealed.checkpoint.map(|c| c.to_vec()));
    }
    (frames, sealer)
}

/// What the server answers to a request that resumed at `kept`: items
/// `kept.seq + 1..=6`, then the terminal checkpoint.
async fn continuation(second: &[u8], status: u16, kept: &ResumeCheckpoint) -> Vec<Vec<u8>> {
    let server = common::server(CoseAlg::Ed25519, common::IAT);
    let bind = bind(second, status);
    let point = server
        .open_resume(&bind, &kept.frame)
        .await
        .expect("open")
        .expect("resumes");
    let sealer = server
        .resumed_chain_sealer(&bind, cadence(), &point)
        .expect("sealer")
        .expect("Sign1");
    let (mut frames, sealer) = seal(sealer, kept.seq as u8 + 1, 6).await;
    frames.push(
        Box::new(sealer)
            .finish(StreamEnd::Complete)
            .await
            .unwrap()
            .to_vec(),
    );
    frames
}

fn token(kept: &ResumeCheckpoint) -> Value {
    json!({"frame": hex(&kept.frame), "seq": kept.seq, "hash": hex(&kept.hash)})
}

/// The checkpoint the client holds after `frames`, run from the top.
async fn kept_after(request: &[u8], frames: &[Vec<u8>]) -> ResumeCheckpoint {
    let client = common::client(CoseAlg::Ed25519, common::IAT, common::CTI_16);
    let mut verifier = client.chain_verifier(bind(request, 200)).unwrap().unwrap();
    for frame in frames {
        verifier.frame(frame).await.expect("verifies");
    }
    verifier.resume_checkpoint().expect("resumable").clone()
}

async fn case(
    name: &str,
    second: &[u8],
    frames: Vec<Vec<u8>>,
    seed: Option<&ResumeCheckpoint>,
    expected: Option<(Option<usize>, &str)>,
) -> Value {
    let (events, refused, _) = run_from(second, 200, &frames, seed).await;
    let expected = expected.map(|(at, error)| (at, error.to_owned()));
    assert_eq!(refused, expected, "{name}");
    let mut value = json!({
        "name": name, "status": 200, "frames": hexes(&frames), "events": events,
        "seeded": seed.is_some(),
    });
    if let Some((at, error)) = expected {
        value["refused_at"] = json!(at);
        value["error"] = json!(error);
    }
    value
}

pub(super) async fn vectors() -> Value {
    let first_request = request().await;
    let server = common::server(CoseAlg::Ed25519, common::IAT);
    let sealer = server
        .chain_sealer(&bind(&first_request, 200), cadence())
        .unwrap()
        .unwrap();
    // The link drops after item 5: checkpoints covered 2 and 4, no terminal.
    let (first, _) = seal(sealer, 1, 5).await;
    let (_, refused, resumable) = run_from(&first_request, 200, &first, None).await;
    // Every frame verifies; only the missing terminal checkpoint is refused.
    assert_eq!(refused, Some((None, "Incomplete".to_owned())));
    let kept = kept_after(&first_request, &first).await;
    assert_eq!(kept.seq, 4);
    let kept_early = kept_after(&first_request, &first[..3]).await;
    assert_eq!(kept_early.seq, 2);

    // The resumed call is a new sealed request, one second later.
    let second = common::sealed_request_at(CoseAlg::Ed25519, &rpc_request(), common::IAT + 1)
        .await
        .to_vec();
    let rest = continuation(&second, 200, &kept).await;
    assert_eq!(rest.len(), 4, "5, 6, checkpoint over 6, terminal");
    let from_earlier = continuation(&second, 200, &kept_early).await;
    let to_first_request = continuation(&first_request, 200, &kept).await;
    let mut tampered = rest.clone();
    tampered[0] = vec![0x09];
    let mut negatives = vec![
        case(
            "continuation-of-an-earlier-checkpoint",
            &second,
            from_earlier,
            Some(&kept),
            Some((Some(2), "Mismatch")),
        )
        .await,
        case(
            "continuation-sealed-for-the-first-request",
            &second,
            to_first_request,
            Some(&kept),
            Some((Some(2), "BadSignature")),
        )
        .await,
        case(
            "tampered-item",
            &second,
            tampered,
            Some(&kept),
            Some((Some(2), "Mismatch")),
        )
        .await,
        case(
            "unseeded-verifier",
            &second,
            rest.clone(),
            None,
            Some((Some(2), "Mismatch")),
        )
        .await,
    ];
    for cut in 0..rest.len() {
        negatives.push(
            case(
                &format!("cut-after-{cut}-frames"),
                &second,
                rest[..cut].to_vec(),
                Some(&kept),
                Some((None, "Incomplete")),
            )
            .await,
        );
    }
    json!({
        "_comment": "Resumable signed stream (ADR 0006 section 6, cratestack#1019). `first` is the chain of `chain.request` (every item noted a resume cursor, a checkpoint every 2 items) up to a dropped link: `resumable_after[i]` is the `seq` of the resumable checkpoint a verifier holds after frame i (null: none yet). `kept` is the last one, as `{ frame, seq, hash }`; `kept_early` the one over 2 items. `request` is the resumed call's sealed request (the unary request sealed at iat + 1, the same cti), which `Cratestack-Resume: base64url(kept.frame)` accompanied. `positive` is the server's continuation: a verifier seeded with `kept` yields only the items after `kept.seq`. Each `negative` is fed to a verifier seeded with `kept` (`seeded`: false, to an unseeded one) and refuses at frame `refused_at` (null: the stream ended without its terminal checkpoint) with `error`, a ChainError variant name a binding need not reproduce.",
        "request": hex(&second),
        "request_iat": common::IAT + 1,
        "first": {"frames": hexes(&first), "resumable_after": resumable},
        "kept": token(&kept),
        "kept_early": token(&kept_early),
        "positive": case("resumed", &second, rest, Some(&kept), None).await,
        "negative": negatives,
    })
}
