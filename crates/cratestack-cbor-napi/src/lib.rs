//! Native N-API bindings exposing `cratestack-codec-cbor`'s `CborCodec`
//! (`crates/cratestack-codec-cbor`) to Node, for `@cratestack/cbor-node`
//! (issue #286, epic #285). This crate contains no CBOR wire-format logic
//! of its own — [`encode_value`]/[`decode_bytes`] call straight into
//! `CborCodec`; see [`js_value`] for the JS/Rust value mapping this
//! boundary needs (notably `Uint8Array`/`ArrayBuffer` <-> CBOR byte
//! string, cratestack#783), which is boundary translation, not a
//! `CborCodec` concern.
//!
//! **Why the pure `encode_value`/`decode_bytes` split exists:** napi's
//! `Uint8Array`/`Error` FFI types (used by the `#[napi]`-decorated
//! functions in [`addon`] below) reference real `napi_*` C symbols —
//! `napi_create_string_utf8`, `napi_reference_unref`, etc. — that only
//! resolve when the compiled `.node` addon is `dlopen`'d by an actual
//! running Node process, which provides them. A bare `cargo test` binary
//! has no such runtime, so any *reachable* code path that constructs or
//! drops those types fails at link time (confirmed empirically — see the
//! PR description). Rust's linker dead-strips code nothing calls, so
//! keeping the actual encode/decode logic in ordinary functions with no
//! napi types in their signature — with `addon::encode`/`addon::decode`
//! as thin marshaling shells around them — lets `cargo test -p
//! cratestack-cbor-napi` exercise the real logic directly, while the FFI
//! shell itself is proven by the JS/vitest suite in
//! `packages/cratestack-cbor-node`, which genuinely loads the addon
//! inside Node.
//!
//! `#[napi(catch_unwind)]` on both `addon` entry points converts an
//! unexpected Rust panic (e.g. a latent bug surfacing deep in a dependency
//! on adversarial input) into a catchable JS exception instead of aborting
//! the whole Node process — napi-derive only wraps a function body in
//! `std::panic::catch_unwind` when this attribute is present; it is
//! opt-in, not the default. Malformed CBOR input on the *ordinary* error
//! path never needs to reach that: `minicbor-serde`/`CborCodec::decode`
//! already return `Result`, and `#[napi]` functions returning
//! `napi::Result<T>` propagate `Err` as a normal, catchable JS exception
//! on their own — `catch_unwind` is defense in depth for panics
//! specifically, not what turns `Result::Err` into a JS exception (that
//! part just works, verified by this crate's own tests below).

mod compact_keys;
mod js_value;

use cratestack_codec_cbor::CborCodec;
use cratestack_core::{CratestackCodec, CratestackError, Value};

use js_value::JsCborValue;

/// Encodes a bridged JS value to CBOR bytes via `CborCodec`. No napi
/// types in the signature — see the module docs for why that matters for
/// testing.
fn encode_value(value: &Value) -> Result<Vec<u8>, CratestackError> {
    CborCodec.encode(value)
}

/// Decodes CBOR bytes to a bridged JS value via `CborCodec`, refusing input
/// nested deeper than `max_depth` arrays/maps/tags (default
/// `DEFAULT_MAX_DECODE_DEPTH`; cratestack#1315). The depth is counted
/// explicitly before any recursive decode, so hostile input is a catchable
/// error, never a native stack overflow.
fn decode_bytes(bytes: &[u8], max_depth: Option<usize>) -> Result<Value, CratestackError> {
    cratestack_codec_cbor::decode_with_max_depth(
        bytes,
        max_depth.unwrap_or(cratestack_codec_cbor::DEFAULT_MAX_DECODE_DEPTH),
    )
}

#[cfg(not(target_arch = "wasm32"))]
mod addon {
    use napi::bindgen_prelude::Uint8Array;
    use napi_derive::napi;

    use crate::{JsCborValue, decode_bytes, encode_value};
    use cratestack_codec_cbor::CborCodec;
    use cratestack_core::{CratestackCodec, CratestackError};

    fn to_napi_error(error: CratestackError) -> napi::Error {
        napi::Error::new(napi::Status::GenericFailure, error.to_string())
    }

    /// `"application/cbor"`, mirrored from `CborCodec::CONTENT_TYPE`.
    /// Exposed as a function (rather than duplicating the literal on the
    /// TypeScript side) so the two can't drift.
    #[napi]
    pub fn content_type() -> &'static str {
        CborCodec::CONTENT_TYPE
    }

    /// Encodes an arbitrary JS value to CBOR bytes. A `Uint8Array` (or
    /// Node `Buffer`, or `ArrayBuffer`) becomes a CBOR byte string
    /// (RFC 8949 major type 2).
    ///
    /// `ts_arg_type`/`ts_return_type`: napi-derive names an unrecognised
    /// Rust type verbatim in the generated `native.d.mts`, which for
    /// `JsCborValue` would be a TypeScript type that doesn't exist. The
    /// declared surface is `unknown`, matching this addon's TypeScript
    /// wrapper (`packages/cratestack-cbor-node/src/index.ts`) and the
    /// `CratestackRpcCodec` contract it satisfies. `serde_json::Value`
    /// used to produce `any` here; `unknown` is the same shape, minus the
    /// escape hatch.
    #[napi(catch_unwind)]
    pub fn encode(#[napi(ts_arg_type = "unknown")] value: JsCborValue) -> napi::Result<Uint8Array> {
        encode_value(&value.0)
            .map(Uint8Array::from)
            .map_err(to_napi_error)
    }

    /// Decodes CBOR bytes to a JS value; a CBOR byte string comes back as
    /// a `Uint8Array`. Malformed input returns a catchable `Error` —
    /// never a native crash. See [`encode`] for the `ts_return_type`
    /// rationale.
    ///
    /// `max_depth` bounds array/map/tag nesting (default 128); deeper input
    /// throws an `Error` whose message contains "nesting too deep".
    #[napi(catch_unwind, ts_return_type = "unknown")]
    pub fn decode(bytes: Uint8Array, max_depth: Option<u32>) -> napi::Result<JsCborValue> {
        decode_bytes(bytes.as_ref(), max_depth.map(|depth| depth as usize))
            .map(JsCborValue)
            .map_err(to_napi_error)
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod compact;
mod cose;

#[cfg(not(target_arch = "wasm32"))]
pub use addon::*;
#[cfg(not(target_arch = "wasm32"))]
pub use compact::CompactKeys;
#[cfg(not(target_arch = "wasm32"))]
pub use cose::{
    ClientEnvelope, PendingSeal, StreamEventOutput, StreamOpener, canonical_query,
    contract_header_value, pinned_server_keys_of,
};

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// `serde_json::Value::from` -> `cratestack_core::Value`, so the
    /// fixtures below can stay written as readable `json!` literals. This
    /// is the same conversion `JsCborValue`'s napi bridge applies to
    /// scalars, so it is not test-only sleight of hand — it is the real
    /// path a JS number/string/bool/null takes.
    fn value(json: serde_json::Value) -> Value {
        Value::from_plain_json(json)
    }

    #[test]
    fn content_type_matches_codec_constant() {
        assert_eq!(CborCodec::CONTENT_TYPE, "application/cbor");
    }

    #[test]
    fn encode_then_decode_round_trips_through_the_wrapper_functions_directly() {
        // Exercises the exact logic napi's `encode`/`decode` delegate to
        // (not just the underlying CborCodec in isolation), per the
        // ticket's "unit tests on the napi wrapper functions directly".
        let input = value(json!({"cratestack": ["cool", "stack"], "n": 42}));
        let bytes = encode_value(&input).expect("encode should succeed");
        let decoded = decode_bytes(&bytes, None).expect("decode should succeed");
        assert_eq!(decoded, input);
    }

    #[test]
    fn bytes_round_trip_through_the_wrapper_functions_directly() {
        // cratestack#783: the shape that used to be unrepresentable at
        // this boundary at all. `0x44` is CBOR major type 2, length 4.
        let input = Value::Bytes(vec![1, 2, 3, 4]);
        let bytes = encode_value(&input).expect("encode should succeed");
        assert_eq!(bytes, vec![0x44, 0x01, 0x02, 0x03, 0x04]);
        assert_eq!(
            decode_bytes(&bytes, None).expect("decode should succeed"),
            input,
            "a byte string must decode back as bytes, not as a list"
        );
    }

    #[test]
    fn top_level_none_round_trips_as_cbor_null() {
        // The single most important test per the ticket: proves this
        // wrapper preserves cratestack-codec-cbor's documented
        // `Option::None` -> CBOR null (`0xf6`) behavior, not the
        // `serialize_unit` empty-array (`0x80`) quirk its own test suite
        // warns about.
        let bytes = encode_value(&Value::Null).expect("encode null should succeed");
        assert_eq!(bytes, vec![0xf6]);
        let decoded = decode_bytes(&bytes, None).expect("decode should succeed");
        assert_eq!(decoded, Value::Null);
    }

    #[test]
    fn malformed_cbor_bytes_return_an_error_not_a_panic() {
        // 0x1b announces an 8-byte unsigned integer but supplies none —
        // truncated/malformed input `minicbor` rejects with an error
        // rather than panicking. `addon::decode` maps this `Err` through
        // `napi::Result`, which napi-rs propagates as a catchable JS
        // exception (see module docs); `#[napi(catch_unwind)]` covers the
        // panic case beyond this, which isn't reachable from `cargo test`
        // (no napi runtime here to catch into) and is instead covered by
        // the JS/vitest suite in packages/cratestack-cbor-node.
        let malformed = [0x1b];
        let result = decode_bytes(&malformed, None);
        assert!(result.is_err(), "malformed CBOR must error, not panic");
    }

    #[test]
    fn deeply_nested_input_errors_instead_of_overflowing_the_stack() {
        // cratestack#1315: ~8000 `0x81` headers used to SIGSEGV the process.
        let mut bytes = vec![0x81; 100_000];
        bytes.push(0x01);
        let error = decode_bytes(&bytes, None).expect_err("must refuse");
        assert!(error.to_string().contains("nesting too deep"), "{error}");
        // A caller-chosen limit applies, exactly at the boundary.
        let mut five = vec![0x81; 5];
        five.push(0x01);
        assert!(decode_bytes(&five, Some(5)).is_ok());
        assert!(decode_bytes(&five, Some(4)).is_err());
        // Still usable afterwards.
        assert!(decode_bytes(&[0x01], None).is_ok());
    }

    #[test]
    fn fixture_bytes_shared_with_the_js_cross_language_test_stay_correct() {
        // These exact hex fixtures are independently re-asserted in
        // packages/cratestack-cbor-node/tests/codec.test.ts's
        // "cross-language fixtures" suite — the JS side hardcodes the
        // same hex strings and checks the *compiled Node addon*
        // (encode_value/decode_bytes below, wrapped by real napi FFI)
        // produces/consumes them identically. Two tests independently
        // asserting the same wire bytes from two ends of the FFI
        // boundary is what "byte-identical to the Rust CborCodec" (not
        // just same-language round-trips) actually proves; if this test
        // ever needs to change, the JS one needs the matching update.
        //
        // They are also the regression guard for cratestack#783's change
        // of bridge type: swapping `serde_json::Value` for
        // `cratestack_core::Value` had to leave every byte-free payload
        // byte-identical, and these are the fixtures that prove it.
        assert_eq!(
            hex(&encode_value(&value(json!(["cool", "stack"]))).expect("encode")),
            "8264636f6f6c65737461636b"
        );
        assert_eq!(
            hex(&encode_value(&value(
                json!({"cratestack": ["cool", "stack"], "n": 42, "ok": true})
            ))
            .expect("encode")),
            "a36a6372617465737461636b8264636f6f6c65737461636b616e182a626f6bf5"
        );
        assert_eq!(
            hex(&encode_value(&value(json!({"a": null, "b": [1, null, "x"]}))).expect("encode")),
            "a26161f661628301f66178"
        );
    }

    /// ADR 0019 D2: a `BigInt` travels as a CBOR text string (major type
    /// 3) holding the canonical decimal form. Tuples are
    /// `(decimal, exact CBOR hex of {"amountE8": <decimal>})`. The same
    /// five hex strings sit, byte-identical, in the other copies of this
    /// table: `cratestack-cbor-wasm`'s `value_bridge.rs`,
    /// `cratestack-client-flutter`'s `cbor/mod.rs` and
    /// `dart/verify_round_trip.dart`, `dart-packages/cratestack_cbor`'s
    /// `test/shared_fixtures.dart`, and the three vitest suites under
    /// `packages/cratestack-cbor{,-node,-web}/tests`. Each was computed
    /// by hand from RFC 8949 (`0xa1` map of one pair, `0x68` + the
    /// 8-byte key, then `0x60 | len` + the ASCII digits) and
    /// cross-checked with an independent encoder.
    const BIGINT_FIXTURES: [(&str, &str); 5] = [
        (
            "9223372036854775807",
            "a168616d6f756e7445387339323233333732303336383534373735383037",
        ),
        (
            "-9223372036854775808",
            "a168616d6f756e744538742d39323233333732303336383534373735383038",
        ),
        (
            "9007199254740993",
            "a168616d6f756e7445387039303037313939323534373430393933",
        ),
        ("0", "a168616d6f756e7445386130"),
        ("-1", "a168616d6f756e744538622d31"),
    ];

    fn unhex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("valid hex"))
            .collect()
    }

    #[test]
    fn bigint_text_string_fixtures_stay_byte_exact_in_both_directions() {
        // A text string is just a string to this bridge, so a `BigInt`
        // needs no bridge change; this pins that it stays true. Both
        // directions, so neither side can quietly widen the decimal into
        // an integer or round it through a double.
        for (decimal, expected_hex) in BIGINT_FIXTURES {
            let input = value(json!({ "amountE8": decimal }));

            let bytes = encode_value(&input).expect("encode");
            assert_eq!(hex(&bytes), expected_hex, "encode {decimal}");
            // `0xa1` (map of one), `0x68` + 8 key bytes, then the value
            // header at index 10: major type 3, never 0/1 (integer).
            assert_eq!(bytes[10] >> 5, 3, "{decimal} must be a text string");

            let decoded = decode_bytes(&unhex(expected_hex), None).expect("decode");
            assert_eq!(decoded, input, "decode {decimal}");
            let Value::Map(fields) = decoded else {
                panic!("fixture for {decimal} must decode to a map");
            };
            assert_eq!(
                fields.get("amountE8"),
                Some(&Value::String(decimal.to_owned())),
                "{decimal} must come back as the exact string, not a number"
            );
        }
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
}
