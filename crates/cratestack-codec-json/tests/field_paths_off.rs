//! Without the `field-paths` feature the codec decodes exactly the same
//! values, refuses exactly the same bytes, and words the error the same
//! way minus the field path. Run with `--no-default-features`.
#![cfg(not(feature = "field-paths"))]

use cratestack_codec_json::JsonCodec;
use cratestack_core::CratestackCodec;
use serde::Deserialize;

#[derive(Debug, Deserialize, PartialEq)]
struct Row {
    #[serde(rename = "amountE8")]
    amount: String,
    list: Vec<u32>,
}

#[test]
fn decoding_works_without_field_paths() {
    let row: Row = JsonCodec
        .decode(br#"{"amountE8":"7","list":[1,2]}"#)
        .unwrap();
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
    let error = JsonCodec
        .decode::<Row>(br#"{"amountE8":"7","list":[1,"x"]}"#)
        .unwrap_err();
    assert_eq!(error.public_message(), "invalid request payload");
    let detail = error.detail().unwrap();
    assert!(
        detail.starts_with("failed to decode JSON body: "),
        "{detail}"
    );
    assert!(!detail.contains("list["), "{detail}");
    assert!(!detail.contains("amountE8"), "{detail}");
}

#[test]
fn trailing_data_is_still_refused() {
    let error = JsonCodec
        .decode::<Row>(br#"{"amountE8":"7","list":[]} 1"#)
        .unwrap_err();
    assert!(
        error
            .detail()
            .unwrap()
            .starts_with("failed to decode JSON body: "),
    );
}
