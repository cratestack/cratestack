use serde_json::json;

use super::RpcErrorBody;

fn body() -> RpcErrorBody {
    RpcErrorBody {
        code: "unavailable".to_owned(),
        message: "try later".to_owned(),
        details: Some(json!({"zeta": 1, "a": [true, null, -2, 1.5], "bb": {"y": 0, "x": 1}})),
        extra: [("retry".to_owned(), json!(30))].into(),
    }
}

#[test]
fn the_same_body_is_the_same_bytes() {
    assert_eq!(
        body().to_deterministic_cbor(),
        body().to_deterministic_cbor()
    );
}

fn position(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap_or_else(|| panic!("{needle:02x?} not in {haystack:02x?}"))
}

#[test]
fn maps_are_in_deterministic_key_order_at_every_depth() {
    let encoded = body().to_deterministic_cbor();
    assert_eq!(encoded[0], 0xa4);
    // Top level: code, retry, details, message (shorter first, then bytewise).
    let order = [&b"code"[..], b"retry", b"details", b"message"].map(|key| position(&encoded, key));
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
    // `details`: a (1 byte) < bb (2) < zeta (4); `bb`: x < y.
    let details = &encoded[position(&encoded, b"details") + 7..];
    assert_eq!(&details[..4], &[0xa3, 0x61, b'a', 0x84]);
    let nested = [&b"zeta"[..], b"bb"].map(|key| position(details, key));
    assert!(nested[1] < nested[0]);
    assert!(position(details, b"x") < position(details, b"y"));
}

#[test]
fn a_body_round_trips_through_serde() {
    let decoded: RpcErrorBody =
        minicbor_serde::from_slice(&body().to_deterministic_cbor()).expect("decode");
    assert_eq!(decoded, body());
}
