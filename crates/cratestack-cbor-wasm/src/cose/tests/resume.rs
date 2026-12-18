//! Resuming a signed stream through `StreamOpener`, against the `resume`
//! section of `chain.json` (cratestack#1019).

use js_sys::Uint8Array;
use serde_json::Value;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::wasm_bindgen_test;

use super::super::StreamOpener;
use super::support::*;

fn code(error: &JsValue) -> (String, String) {
    (
        get(error, "code").as_string().unwrap(),
        get(error, "message").as_string().unwrap(),
    )
}

/// The kept checkpoint of the vector, as the `{ frame, seq, hash }` JS holds.
fn token(token: &Value) -> JsValue {
    let object = js_sys::Object::new();
    set(&object, "frame", bytes(token["frame"].as_str().unwrap()));
    set(&object, "seq", token["seq"].as_f64().unwrap());
    set(&object, "hash", bytes(token["hash"].as_str().unwrap()));
    object.into()
}

fn open(chain: &Value, resumed: bool, from: &JsValue) -> Result<StreamOpener, JsValue> {
    let (keys, unary): (Value, Value) = (KEYS.parse().unwrap(), UNARY.parse().unwrap());
    let case = unary["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == chain["request"])
        .unwrap();
    let sealed = if resumed {
        chain["resume"]["request"].as_str().unwrap()
    } else {
        case["cose"].as_str().unwrap()
    };
    envelope(&keys, "ed25519", None).open_stream(
        &binding(&case["binding"]),
        &unhex(sealed),
        200,
        Some("application/cbor-seq".to_owned()),
        from,
    )
}

#[wasm_bindgen_test]
fn the_opener_keeps_only_verified_checkpoints_and_the_resumed_stream_continues() {
    let chain: Value = CHAIN.parse().unwrap();
    let resume = &chain["resume"];
    let mut opener = open(&chain, false, &JsValue::UNDEFINED).unwrap();
    assert!(opener.resume_checkpoint().is_undefined());
    let frames = resume["first"]["frames"].as_array().unwrap();
    let after = resume["first"]["resumable_after"].as_array().unwrap();
    for (frame, expected) in frames.iter().zip(after) {
        opener.frame(&unhex(frame.as_str().unwrap())).unwrap();
        // No checkpoint is kept until one verifies: `undefined`, not an object.
        let kept = opener.resume_checkpoint();
        let seen = if kept.is_undefined() {
            None
        } else {
            get(&kept, "seq").as_f64()
        };
        assert_eq!(seen, expected.as_f64());
    }
    let kept = opener.resume_checkpoint();
    assert_eq!(
        get(&kept, "frame")
            .dyn_into::<Uint8Array>()
            .unwrap()
            .to_vec(),
        unhex(resume["kept"]["frame"].as_str().unwrap())
    );

    // A forged checkpoint is refused and kept as nothing.
    let mut forged = unhex(frames[5].as_str().unwrap());
    *forged.last_mut().unwrap() ^= 1;
    let mut fresh = open(&chain, false, &JsValue::UNDEFINED).unwrap();
    for frame in &frames[..5] {
        fresh.frame(&unhex(frame.as_str().unwrap())).unwrap();
    }
    assert_eq!(code(&fresh.frame(&forged).unwrap_err()).0, "rejected");
    assert!(fresh.resume_checkpoint().is_undefined());

    // The continuation verifies from the kept checkpoint, and only from it.
    let mut resumed = open(&chain, true, &kept).unwrap();
    assert_eq!(resumed.items(), 4.0);
    for frame in resume["positive"]["frames"].as_array().unwrap() {
        resumed.frame(&unhex(frame.as_str().unwrap())).unwrap();
    }
    resumed.finish().unwrap();
    for vector in resume["negative"].as_array().unwrap() {
        let from = if vector["seeded"].as_bool().unwrap() {
            token(&resume["kept"])
        } else {
            JsValue::UNDEFINED
        };
        let mut opener = open(&chain, true, &from).unwrap();
        let mut refused = None;
        for (index, frame) in vector["frames"].as_array().unwrap().iter().enumerate() {
            if let Err(error) = opener.frame(&unhex(frame.as_str().unwrap())) {
                assert_eq!(code(&error), ("rejected".to_owned(), String::new()));
                refused = Some(index as u64);
                break;
            }
        }
        if refused.is_none() {
            assert_eq!(code(&opener.finish().unwrap_err()).0, "rejected");
        }
        assert_eq!(refused, vector["refused_at"].as_u64(), "{}", vector["name"]);
    }
}

#[wasm_bindgen_test]
fn a_malformed_kept_checkpoint_is_misuse() {
    let chain: Value = CHAIN.parse().unwrap();
    for bad in [JsValue::from_str("x"), js_sys::Object::new().into()] {
        let error = open(&chain, true, &bad).err().unwrap();
        assert_eq!(code(&error).0, "misuse");
    }
}
