//! Signed streams and pinned key sets through the pure binding, against
//! `chain.json` and `keyset.json` (issue #1010).

use super::super::stream::{Event, Opener};
use super::support::*;

/// The vector's request, its binding, and a client that trusts the server key.
fn open(chain: &serde_json::Value, status: u16) -> Result<Opener, super::super::fail::Fail> {
    let (keys, unary) = (keys(), unary());
    let case = unary["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == chain["request"])
        .unwrap();
    envelope(&keys, chain["key"].as_str().unwrap(), None)
        .unwrap()
        .open_stream(
            &binding(&case["binding"]),
            &hex_field(case, "cose"),
            status,
            Some("application/cbor-seq"),
            None,
        )
}

fn event(value: &serde_json::Value) -> Event {
    match value["kind"].as_str().unwrap() {
        "item" => Event::Item,
        "covers" => Event::Covers(value["covered"].as_u64().unwrap()),
        _ => Event::End {
            covered: value["covered"].as_u64().unwrap(),
            failed: value["failed"].as_str().map(unhex),
        },
    }
}

fn chain() -> serde_json::Value {
    CHAIN.parse().unwrap()
}

#[test]
fn every_positive_stream_yields_the_vector_events() {
    let chain = chain();
    for vector in chain["positive"].as_array().unwrap() {
        let mut opener = open(&chain, 200).unwrap();
        for (frame, expected) in vector["frames"]
            .as_array()
            .unwrap()
            .iter()
            .zip(vector["events"].as_array().unwrap())
        {
            let got = opener.frame(&unhex(frame.as_str().unwrap())).unwrap();
            assert_eq!(got, event(expected), "{}", vector["name"]);
        }
        opener.finish().unwrap();
    }
}

#[test]
fn every_negative_stream_is_rejected_where_rust_refused_it() {
    let chain = chain();
    for vector in chain["negative"].as_array().unwrap() {
        let status = vector["status"].as_u64().unwrap() as u16;
        let mut opener = open(&chain, status).unwrap();
        let mut refused = None;
        for (index, frame) in vector["frames"].as_array().unwrap().iter().enumerate() {
            if let Err(error) = opener.frame(&unhex(frame.as_str().unwrap())) {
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
fn a_stream_not_named_cbor_seq_a_mac0_client_and_a_spent_opener_are_refused() {
    let (keys, unary, chain) = (keys(), unary(), chain());
    let case = &unary["cases"][0];
    let sealed = hex_field(case, "cose");
    let bound = binding(&case["binding"]);
    let ed = envelope(&keys, "ed25519", None).unwrap();
    for named in [None, Some("application/cbor")] {
        let error = ed
            .open_stream(&bound, &sealed, 200, named, None)
            .err()
            .unwrap();
        assert_eq!((error.code, error.message.as_str()), ("rejected", ""));
    }
    let mac0 = envelope(&keys, "hmac-256-64", None).unwrap();
    let error = mac0
        .open_stream(&bound, &sealed, 200, Some("application/cbor-seq"), None)
        .err()
        .unwrap();
    assert_eq!(error.code, "misuse");
    // After a refusal the opener takes nothing more.
    let mut opener = open(&chain, 200).unwrap();
    assert!(opener.frame(&[0xd9, 0xbf, 0x04, 0xa0]).is_err());
    assert_eq!(opener.frame(&[0x01]).unwrap_err().code, "misuse");
}

#[test]
fn the_key_set_narrows_to_the_pinned_keys() {
    let set: serde_json::Value = KEYSET.parse().unwrap();
    let keyset = hex_field(&set, "keyset");
    let keys = keys();
    let pin = |name: &str| set["pins"][name].as_str().unwrap().to_owned();
    let got =
        super::super::pinned::pinned_server_keys(&keyset, &[pin("ed25519"), pin("p256")]).unwrap();
    assert_eq!(got.len(), 2);
    let mut by_alg = got.iter().map(|key| (key.alg.as_str(), key.bytes.clone()));
    assert_eq!(
        by_alg.next(),
        Some(("ed25519", hex_field(&keys["ed25519"], "public")))
    );
    assert_eq!(
        by_alg.next(),
        Some((
            "esp256",
            hex_field(&keys["p256"], "public_sec1_uncompressed")
        ))
    );
    // An unpinned key in the set is not trusted; no pinned key at all is misuse.
    let one = super::super::pinned::pinned_server_keys(&keyset, &[pin("ed25519_other")]).unwrap();
    assert_eq!(one.len(), 1);
    for (set_bytes, pins) in [
        (keyset.clone(), vec!["A".repeat(43)]),
        (keyset.clone(), vec!["not a pin".to_owned()]),
        (vec![0xa0], vec![pin("ed25519")]),
    ] {
        let error = super::super::pinned::pinned_server_keys(&set_bytes, &pins)
            .err()
            .unwrap();
        assert_eq!(error.code, "misuse");
    }
}
