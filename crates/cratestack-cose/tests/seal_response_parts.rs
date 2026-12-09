//! `seal_response_parts` seals an already-encoded payload without copying
//! it: `head ‖ payload ‖ tail`, byte for byte what `seal_response` returns
//! (cratestack#1076).

mod common;

use bytes::Bytes;
use common::{hex, rest_request, rpc_request};
use cratestack_cose::CoseAlg;

/// On both sides of every `bstr` head-length boundary (1, 2, 3 and 5 head
/// bytes), and empty.
const LENS: &[usize] = &[
    0, 1, 22, 23, 24, 25, 255, 256, 257, 65_535, 65_536, 65_537, 300_000,
];

fn payload_of(len: usize) -> Bytes {
    Bytes::from((0..len).map(|i| (i % 251) as u8).collect::<Vec<u8>>())
}

#[tokio::test]
async fn parts_joined_equal_seal_response_for_every_algorithm_and_size() {
    let response = common::response_to(&rest_request(), b"request", 200);
    for &alg in CoseAlg::ALL {
        let server = common::server(alg, common::IAT);
        let client = common::client(alg, common::IAT, common::CTI_16);
        for &len in LENS {
            let payload = payload_of(len);
            let sealed = server
                .seal_response(&payload, &response)
                .await
                .expect("seal_response");
            let parts = server
                .seal_response_parts(&payload, &response)
                .await
                .expect("seal_response_parts");
            let joined = parts.to_bytes(&payload);
            assert_eq!(joined, sealed, "{alg:?}, {len} bytes");
            assert_eq!(parts.len(), sealed.len(), "{alg:?}, {len} bytes");
            // The parts are the framing alone: nothing payload-sized in them.
            assert!(parts.head().len() + parts.tail().len() < 256, "{alg:?}");
            client
                .open_response(joined, &response)
                .await
                .unwrap_or_else(|e| panic!("{alg:?}, {len} bytes: {e:?}"));
        }
    }
}

/// Every positive response vector of `unary.json`, which the other seal
/// paths are pinned to as well.
#[tokio::test]
async fn parts_reproduce_every_response_vector() {
    let file: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/vectors/unary.json"
        ))
        .expect("vectors"),
    )
    .expect("json");
    let mut checked = 0;
    for case in file["cases"].as_array().expect("cases") {
        if case["direction"] == "request" {
            continue;
        }
        let name = case["name"].as_str().expect("name");
        let alg = CoseAlg::from_id(case["alg_id"].as_i64().expect("alg")).expect("known alg");
        let bind = common::binding_from_json(&case["binding"]);
        let payload = Bytes::from(common::unhex(case["payload"].as_str().expect("payload")));
        let parts = common::server(alg, common::IAT)
            .seal_response_parts(&payload, &bind)
            .await
            .expect(name);
        assert_eq!(
            hex(&parts.to_bytes(&payload)),
            case["cose"].as_str().expect("cose"),
            "{name}"
        );
        checked += 1;
    }
    assert!(checked >= 10, "only {checked} response vectors");
}

/// The parts do not hold the payload: dropping the caller's handle leaves
/// the payload's allocation to the caller alone, and the joined message is
/// the one place it is copied.
#[tokio::test]
async fn the_parts_neither_hold_nor_copy_the_payload() {
    let response = common::response_to(&rest_request(), b"request", 200);
    let server = common::server(CoseAlg::Ed25519, common::IAT);
    let payload = payload_of(100_000);
    let parts = server
        .seal_response_parts(&payload, &response)
        .await
        .expect("parts");
    let range = payload.as_ptr() as usize..payload.as_ptr() as usize + payload.len();
    for part in [parts.head(), parts.tail()] {
        assert!(!range.contains(&(part.as_ptr() as usize)));
        assert!(part.len() < 256);
    }
}

#[tokio::test]
async fn a_request_binding_is_refused() {
    let server = common::server(CoseAlg::Ed25519, common::IAT);
    let payload = Bytes::from_static(b"payload");
    let error = server
        .seal_response_parts(&payload, &rpc_request())
        .await
        .expect_err("a request binding must not seal a response");
    assert!(common::render(&error).contains("response with a request binding"));
}
