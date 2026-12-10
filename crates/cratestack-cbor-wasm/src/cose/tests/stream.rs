//! Signed streams and pinned key sets through `StreamOpener`, against
//! `chain.json` and `keyset.json` (issue #1010).

use js_sys::{Array, Uint8Array};
use serde_json::Value;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::wasm_bindgen_test;

use super::super::{StreamOpener, pinned_server_keys};
use super::support::*;

fn code(error: &JsValue) -> (String, String) {
    (
        get(error, "code").as_string().unwrap(),
        get(error, "message").as_string().unwrap(),
    )
}

fn open(chain: &Value, status: u16) -> StreamOpener {
    let (keys, unary): (Value, Value) = (KEYS.parse().unwrap(), UNARY.parse().unwrap());
    let case = unary["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == chain["request"])
        .unwrap();
    envelope(&keys, chain["key"].as_str().unwrap(), None)
        .open_stream(
            &binding(&case["binding"]),
            &unhex(case["cose"].as_str().unwrap()),
            status,
            Some("application/cbor-seq".to_owned()),
            &JsValue::UNDEFINED,
        )
        .map_err(|e| format!("{e:?}"))
        .expect("opener")
}

#[wasm_bindgen_test]
fn every_positive_stream_yields_the_vector_events() {
    let chain: Value = CHAIN.parse().unwrap();
    for vector in chain["positive"].as_array().unwrap() {
        let mut opener = open(&chain, 200);
        let frames = vector["frames"].as_array().unwrap();
        for (frame, expected) in frames.iter().zip(vector["events"].as_array().unwrap()) {
            let got = opener.frame(&unhex(frame.as_str().unwrap())).unwrap();
            assert_eq!(get(&got, "kind").as_string().unwrap(), expected["kind"]);
            assert_eq!(get(&got, "covered").as_f64(), expected["covered"].as_f64());
            let failed = get(&got, "failed");
            match expected["failed"].as_str() {
                Some(hex) => assert_eq!(
                    failed.dyn_into::<Uint8Array>().unwrap().to_vec(),
                    unhex(hex)
                ),
                None => assert!(failed.is_undefined()),
            }
        }
        opener.finish().unwrap();
    }
}

#[wasm_bindgen_test]
fn every_negative_stream_is_rejected_where_rust_refused_it() {
    let chain: Value = CHAIN.parse().unwrap();
    for vector in chain["negative"].as_array().unwrap() {
        let mut opener = open(&chain, vector["status"].as_u64().unwrap() as u16);
        let mut refused = None;
        for (index, frame) in vector["frames"].as_array().unwrap().iter().enumerate() {
            if let Err(error) = opener.frame(&unhex(frame.as_str().unwrap())) {
                assert_eq!(code(&error), ("rejected".to_owned(), String::new()));
                refused = Some(index as u64);
                break;
            }
        }
        if refused.is_none() {
            let error = opener.finish().expect_err("cut stream");
            assert_eq!(code(&error), ("rejected".to_owned(), String::new()));
        }
        assert_eq!(refused, vector["refused_at"].as_u64(), "{}", vector["name"]);
    }
}

#[wasm_bindgen_test]
fn a_stream_not_named_cbor_seq_a_mac0_client_and_a_spent_opener_are_refused() {
    let (keys, unary, chain): (Value, Value, Value) = (
        KEYS.parse().unwrap(),
        UNARY.parse().unwrap(),
        CHAIN.parse().unwrap(),
    );
    let case = &unary["cases"][0];
    let sealed = unhex(case["cose"].as_str().unwrap());
    let bound = binding(&case["binding"]);
    let ed = envelope(&keys, "ed25519", None);
    for named in [None, Some("application/cbor".to_owned())] {
        let error = ed
            .open_stream(&bound, &sealed, 200, named, &JsValue::UNDEFINED)
            .err()
            .unwrap();
        assert_eq!(code(&error), ("rejected".to_owned(), String::new()));
    }
    let mac0 = envelope(&keys, "hmac-256-64", None);
    let error = mac0
        .open_stream(
            &bound,
            &sealed,
            200,
            Some("application/cbor-seq".to_owned()),
            &JsValue::UNDEFINED,
        )
        .err()
        .unwrap();
    assert_eq!(code(&error).0, "misuse");
    let mut opener = open(&chain, 200);
    assert!(opener.frame(&[0xd9, 0xbf, 0x04, 0xa0]).is_err());
    assert_eq!(code(&opener.frame(&[0x01]).unwrap_err()).0, "misuse");
}

#[wasm_bindgen_test]
fn the_key_set_narrows_to_the_pinned_keys() {
    let set: Value = KEYSET.parse().unwrap();
    let keyset = unhex(set["keyset"].as_str().unwrap());
    let pins = |names: &[&str]| -> JsValue {
        names
            .iter()
            .map(|name| JsValue::from_str(set["pins"][*name].as_str().unwrap()))
            .collect::<Array>()
            .into()
    };
    let got = Array::from(&pinned_server_keys(&keyset, &pins(&["ed25519", "p256"])).unwrap());
    assert_eq!(got.length(), 2);
    assert_eq!(get(&got.get(0), "alg").as_string().unwrap(), "ed25519");
    assert_eq!(get(&got.get(1), "alg").as_string().unwrap(), "esp256");
    let none: JsValue = Array::of1(&JsValue::from_str(&"A".repeat(43))).into();
    assert_eq!(
        code(&pinned_server_keys(&keyset, &none).unwrap_err()).0,
        "misuse"
    );
    assert_eq!(
        code(&pinned_server_keys(&[0xa0], &pins(&["ed25519"])).unwrap_err()).0,
        "misuse"
    );
}
