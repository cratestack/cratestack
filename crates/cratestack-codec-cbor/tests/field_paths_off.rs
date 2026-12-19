//! Without the `field-paths` feature the codec decodes exactly the same
//! values, refuses exactly the same bytes, and words the error the same
//! way minus the field path. Run with `--no-default-features`.
#![cfg(not(feature = "field-paths"))]

use cratestack_codec_cbor::CborCodec;
use cratestack_core::CratestackCodec;
use serde::Deserialize;

#[derive(Debug, Deserialize, PartialEq)]
struct Row {
    #[serde(rename = "amountE8")]
    amount: String,
    list: Vec<u32>,
}

/// `{"amountE8": "7", "list": [1, 2]}`
const GOOD: &str = "a268616d6f756e7445386137646c697374820102";

fn unhex(text: &str) -> Vec<u8> {
    let text: String = text.split_whitespace().collect();
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn decoding_works_without_field_paths() {
    let row: Row = CborCodec.decode(&unhex(GOOD)).unwrap();
    assert_eq!(
        row,
        Row {
            amount: "7".into(),
            list: vec![1, 2]
        }
    );
}

#[test]
fn the_error_has_no_path_but_keeps_its_wording() {
    // `{"amountE8": "7", "list": [1, "x"]}`: the second list item is a string.
    let bytes = unhex("a268616d6f756e7445386137646c69737482016178");
    let error = CborCodec.decode::<Row>(&bytes).unwrap_err();
    assert_eq!(error.public_message(), "invalid request payload");
    let detail = error.detail().unwrap();
    assert!(
        detail.starts_with("failed to decode CBOR body: "),
        "{detail}"
    );
    assert!(!detail.contains("list"), "{detail}");
    assert!(!detail.contains("amountE8"), "{detail}");
}

#[test]
fn unconsumed_bytes_are_still_refused() {
    let mut bytes = unhex(GOOD);
    bytes.push(0xf6);
    let error = CborCodec.decode::<Row>(&bytes).unwrap_err();
    assert_eq!(
        error.detail().unwrap(),
        "failed to decode CBOR body: 1 byte left unconsumed after the value"
    );
}
