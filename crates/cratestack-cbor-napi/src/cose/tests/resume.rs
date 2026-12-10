//! Resuming a signed stream through the pure binding, against the `resume`
//! section of `chain.json` (cratestack#1019): the checkpoint a verifier keeps,
//! the opener seeded from it, and a continuation that is not the one asked for.

use cratestack_cose::ResumeCheckpoint;
use serde_json::Value;

use super::super::fail::Fail;
use super::super::stream::{Event, Opener, checkpoint};
use super::support::*;

fn chain() -> Value {
    CHAIN.parse().unwrap()
}

fn kept(token: &Value) -> ResumeCheckpoint {
    checkpoint(
        &hex_field(token, "frame"),
        token["seq"].as_f64().unwrap(),
        &hex_field(token, "hash"),
    )
    .unwrap()
}

/// The stream answering `request` (the unary request, or the resumed one).
fn open(request: Option<&Value>, from: Option<&ResumeCheckpoint>) -> Result<Opener, Fail> {
    let (keys, unary, chain) = (keys(), unary(), chain());
    let case = unary["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == chain["request"])
        .unwrap();
    let sealed = match request {
        Some(request) => unhex(request.as_str().unwrap()),
        None => hex_field(case, "cose"),
    };
    envelope(&keys, "ed25519", None).unwrap().open_stream(
        &binding(&case["binding"]),
        &sealed,
        200,
        Some("application/cbor-seq"),
        from,
    )
}

fn frame(opener: &mut Opener, text: &Value) -> Result<Event, Fail> {
    opener.frame(&unhex(text.as_str().unwrap()))
}

#[test]
fn the_opener_keeps_a_checkpoint_only_once_it_verified() {
    let chain = chain();
    let resume = &chain["resume"];
    let mut opener = open(None, None).unwrap();
    assert_eq!(opener.resume_checkpoint(), None);
    let frames = resume["first"]["frames"].as_array().unwrap();
    let after = resume["first"]["resumable_after"].as_array().unwrap();
    for (text, expected) in frames.iter().zip(after) {
        frame(&mut opener, text).unwrap();
        let seen = opener.resume_checkpoint().map(|kept| kept.seq);
        assert_eq!(seen, expected.as_u64());
    }
    assert_eq!(opener.resume_checkpoint(), Some(kept(&resume["kept"])));
}

#[test]
fn a_refused_checkpoint_is_never_kept() {
    let chain = chain();
    let resume = &chain["resume"];
    let frames = resume["first"]["frames"].as_array().unwrap();
    // The checkpoint over 4 items, with a byte of its signature flipped.
    let mut forged = unhex(frames[5].as_str().unwrap());
    *forged.last_mut().unwrap() ^= 1;
    let mut opener = open(None, None).unwrap();
    for text in &frames[..5] {
        frame(&mut opener, text).unwrap();
    }
    assert_eq!(opener.resume_checkpoint().map(|kept| kept.seq), Some(2));
    let error = opener.frame(&forged).unwrap_err();
    assert_eq!((error.code, error.message.as_str()), ("rejected", ""));
    // Nothing from the refused frame, and nothing at all once spent.
    assert_eq!(opener.resume_checkpoint(), None);
}

#[test]
fn a_resumed_stream_verifies_and_yields_only_the_later_items() {
    let chain = chain();
    let resume = &chain["resume"];
    let from = kept(&resume["kept"]);
    let positive = &resume["positive"];
    let mut opener = open(Some(&resume["request"]), Some(&from)).unwrap();
    assert_eq!(opener.items(), 4, "the count starts at the kept checkpoint");
    let mut items = 0;
    for text in positive["frames"].as_array().unwrap() {
        if frame(&mut opener, text).unwrap() == Event::Item {
            items += 1;
        }
    }
    assert_eq!(items, 2, "items 5 and 6 only");
    opener.finish().unwrap();
}

#[test]
fn a_continuation_that_is_not_the_asked_for_one_is_rejected_where_rust_refused_it() {
    let chain = chain();
    let resume = &chain["resume"];
    for vector in resume["negative"].as_array().unwrap() {
        let from = vector["seeded"]
            .as_bool()
            .unwrap()
            .then(|| kept(&resume["kept"]));
        let mut opener = open(Some(&resume["request"]), from.as_ref()).unwrap();
        let mut refused = None;
        for (index, text) in vector["frames"].as_array().unwrap().iter().enumerate() {
            if let Err(error) = frame(&mut opener, text) {
                assert_eq!((error.code, error.message.as_str()), ("rejected", ""));
                refused = Some(index as u64);
                break;
            }
        }
        if refused.is_none() {
            let error = opener.finish().expect_err("cut stream");
            assert_eq!((error.code, error.message.as_str()), ("rejected", ""));
        }
        assert_eq!(refused, vector["refused_at"].as_u64(), "{}", vector["name"]);
    }
}

#[test]
fn a_kept_checkpoint_with_another_hash_or_count_does_not_continue_the_chain() {
    let chain = chain();
    let resume = &chain["resume"];
    let good = kept(&resume["kept"]);
    let mut wrong_hash = good.clone();
    wrong_hash.hash[0] ^= 1;
    let mut wrong_seq = good.clone();
    wrong_seq.seq += 1;
    for from in [wrong_hash, wrong_seq] {
        let mut opener = open(Some(&resume["request"]), Some(&from)).unwrap();
        let refused = resume["positive"]["frames"]
            .as_array()
            .unwrap()
            .iter()
            .any(|text| frame(&mut opener, text).is_err());
        assert!(refused, "{from:?}");
    }
}

#[test]
fn a_malformed_kept_checkpoint_is_misuse() {
    for (frame, seq, hash) in [
        (&[0xd9u8][..], -1.0, &[0u8; 32][..]),
        (&[0xd9][..], 1.5, &[0u8; 32][..]),
        (&[0xd9][..], f64::NAN, &[0u8; 32][..]),
        (&[0xd9][..], 1.0, &[0u8; 31][..]),
        (&[][..], 1.0, &[0u8; 32][..]),
    ] {
        assert_eq!(checkpoint(frame, seq, hash).unwrap_err().code, "misuse");
    }
}
