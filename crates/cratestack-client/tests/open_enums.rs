//! `@@open` enums in the generated Rust client: an ordinal the client was
//! not generated with decodes as `Unrecognized(n)` and can never be encoded;
//! an enum without `@@open` keeps refusing it.

use cratestack::{CborCodec, CratestackCodec, include_client_schema};

include_client_schema!("tests/fixtures/open_enums.cstack");

use cratestack_schema::models::Account;
use cratestack_schema::types::{Plan, Role};

#[test]
fn an_unknown_ordinal_of_an_open_enum_decodes_as_unrecognized() {
    let account: Account =
        serde_json::from_str(r#"{"id":1,"plan":9,"role":2}"#).expect("open enum tolerates 9");
    assert_eq!(account.plan, Plan::Unrecognized(9));
    assert_eq!(account.plan.unrecognized(), Some(9));
    assert_eq!(account.plan.ordinal(), None);
    assert_eq!(account.role, Role::Admin);

    // A reserved ordinal and an out-of-range one are unknown too.
    for wire in ["3", "-7", "70000"] {
        let plan: Plan = serde_json::from_str(wire).expect(wire);
        assert!(matches!(plan, Plan::Unrecognized(_)), "{wire}");
    }
    // Known values and names still decode to their variants.
    assert_eq!(serde_json::from_str::<Plan>("2").unwrap(), Plan::Pro);
    assert_eq!(
        serde_json::from_str::<Plan>(r#""Free""#).unwrap(),
        Plan::Free
    );
    // An unknown NAME is not an ordinal: still refused.
    assert!(serde_json::from_str::<Plan>(r#""Gold""#).is_err());
}

#[test]
fn one_unknown_value_does_not_fail_the_list() {
    let page: Vec<Account> = serde_json::from_str(
        r#"[{"id":1,"plan":1,"role":1},{"id":2,"plan":42,"role":1},{"id":3,"plan":2,"role":2}]"#,
    )
    .expect("a list with one unknown value decodes");
    assert_eq!(page[0].plan, Plan::Free);
    assert_eq!(page[1].plan, Plan::Unrecognized(42));
    assert_eq!(page[2].plan, Plan::Pro);
}

#[test]
fn the_cbor_codec_tolerates_it_too() {
    let codec = CborCodec;
    for (wire, expected) in [(9_u32, 9_i64), (70_000, 70_000)] {
        let bytes = codec.encode(&wire).expect("encode");
        let plan: Plan = codec.decode(&bytes).expect("decode");
        assert_eq!(plan, Plan::Unrecognized(expected));
    }
    let bytes = codec.encode(&-5_i64).expect("encode");
    assert_eq!(
        codec.decode::<Plan>(&bytes).expect("decode"),
        Plan::Unrecognized(-5)
    );
}

#[test]
fn a_closed_enum_still_refuses_an_unknown_ordinal() {
    let refused = serde_json::from_str::<Role>("9").expect_err("closed");
    assert!(
        refused.to_string().contains("unknown ordinal 9"),
        "{refused}"
    );
    assert!(
        serde_json::from_str::<Account>(r#"{"id":1,"plan":1,"role":9}"#).is_err(),
        "a closed field fails the whole reply"
    );
}

#[test]
fn encoding_unrecognized_is_an_error_and_known_values_round_trip() {
    let refused = serde_json::to_string(&Plan::Unrecognized(9)).expect_err("never sent");
    assert!(
        refused.to_string().contains("unrecognized `Plan`"),
        "{refused}"
    );
    assert!(CborCodec.encode(&Plan::Unrecognized(9)).is_err());

    assert_eq!(serde_json::to_string(&Plan::Pro).unwrap(), "2");
    assert_eq!(Plan::Pro.ordinal(), Some(2));
}
