//! `DateTime` on JSON and on CBOR (through `minicbor-serde`, the backend of
//! `cratestack-codec-cbor`). The text is `chrono`'s; on CBOR it is a text
//! string, major type 3, exactly as `chrono`'s `collect_str` made it.

use serde::{Deserialize, Serialize};

use super::DateTime;
use super::tests::AUTO_SI;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Row {
    at: DateTime,
    maybe: Option<DateTime>,
    many: Vec<DateTime>,
}

fn at(seconds: i64, nanos: u32) -> DateTime {
    DateTime::from_unix(seconds, nanos).unwrap()
}

#[test]
fn json_is_the_rfc_3339_string() {
    for (seconds, nanos, text) in AUTO_SI {
        let json = serde_json::to_string(&at(seconds, nanos)).unwrap();
        assert_eq!(json, format!("\"{text}\""));
        assert_eq!(
            serde_json::from_str::<DateTime>(&json).unwrap(),
            at(seconds, nanos)
        );
    }
}

#[test]
fn json_nests_in_options_and_lists() {
    let row = Row {
        at: at(1_767_323_045, 120_000_000),
        maybe: None,
        many: vec![at(0, 0), at(1, 1_000)],
    };
    let json = serde_json::to_string(&row).unwrap();
    assert_eq!(
        json,
        r#"{"at":"2026-01-02T03:04:05.120Z","maybe":null,"many":["1970-01-01T00:00:00Z","1970-01-01T00:00:01.000001Z"]}"#
    );
    assert_eq!(serde_json::from_str::<Row>(&json).unwrap(), row);
}

#[test]
fn json_refuses_a_number_and_a_text_without_an_offset() {
    assert!(serde_json::from_str::<DateTime>("1767323045").is_err());
    assert!(serde_json::from_str::<DateTime>("\"2026-01-02T03:04:05\"").is_err());
}

#[test]
fn cbor_is_a_major_type_3_text_string_of_the_same_text() {
    for (seconds, nanos, text) in AUTO_SI {
        let bytes = minicbor_serde::to_vec(at(seconds, nanos)).unwrap();
        // 20 bytes of text fit the header (0x60 | 20); 24 to 30 take 0x78 and
        // a length byte.
        let header: Vec<u8> = match u8::try_from(text.len()).unwrap() {
            short @ 0..=23 => vec![0x60 | short],
            long => vec![0x78, long],
        };
        assert_eq!(&bytes[..header.len()], header.as_slice(), "{text}");
        assert_eq!(&bytes[header.len()..], text.as_bytes(), "{text}");
        let back: DateTime = minicbor_serde::from_slice(&bytes).unwrap();
        assert_eq!(back, at(seconds, nanos));
    }
}

#[test]
fn cbor_refuses_an_integer() {
    let bytes = minicbor_serde::to_vec(1_767_323_045_i64).unwrap();
    assert!(minicbor_serde::from_slice::<DateTime>(&bytes).is_err());
}

#[test]
fn a_value_through_serde_json_value_keeps_its_text() {
    let value = serde_json::to_value(at(1_767_323_045, 123_000_000)).unwrap();
    assert_eq!(value, serde_json::json!("2026-01-02T03:04:05.123Z"));
    assert_eq!(
        serde_json::from_value::<DateTime>(value).unwrap(),
        at(1_767_323_045, 123_000_000)
    );
}
