//! `transport rpc cbor_only`: the schema-level opt-out of every JSON route.

use crate::parse_schema;
use cratestack_core::{Schema, TransportStyle};

const MODEL: &str = "\nmodel Widget {\n  id Int @id\n}\n";

fn parse(transport: &str) -> Result<Schema, String> {
    parse_schema(&format!("{transport}\n{MODEL}")).map_err(|error| error.to_string())
}

#[test]
fn cbor_only_follows_transport_rpc() {
    let schema = parse("transport rpc cbor_only").expect("parses");
    assert_eq!(schema.transport, TransportStyle::Rpc);
    assert!(schema.cbor_only);
}

#[test]
fn a_schema_without_the_option_is_not_cbor_only() {
    assert!(!parse("transport rpc").expect("parses").cbor_only);
    assert!(!parse("transport rest").expect("parses").cbor_only);
    assert!(!parse("").expect("parses").cbor_only);
}

#[test]
fn rest_refuses_the_option_and_says_why() {
    let error = parse("transport rest cbor_only").expect_err("REST has no CBOR-only form");
    assert!(
        error.contains("`cbor_only` is an option of `transport rpc`"),
        "{error}"
    );
}

#[test]
fn an_unknown_option_is_refused() {
    let error = parse("transport rpc json_only").expect_err("unknown option");
    assert!(
        error.contains("unknown `transport` option `json_only`"),
        "{error}"
    );
}

#[test]
fn the_flag_does_not_serialize_when_unset_and_round_trips_when_set() {
    let plain = serde_json::to_value(parse("transport rpc").unwrap()).unwrap();
    assert!(plain.get("cbor_only").is_none());
    let only = serde_json::to_value(parse("transport rpc cbor_only").unwrap()).unwrap();
    assert_eq!(only["cbor_only"], true);
    let back: Schema = serde_json::from_value(only).unwrap();
    assert!(back.cbor_only);
}

#[test]
fn the_flag_changes_the_schema_identity_and_its_absence_does_not() {
    let plain = parse("transport rpc").unwrap();
    let only = parse("transport rpc cbor_only").unwrap();
    assert_ne!(
        cratestack_core::schema_digest(&plain),
        cratestack_core::schema_digest(&only)
    );
}
