//! `@@open` does not loosen the server side: an embedded (and so a server)
//! enum has no `Unrecognized` variant and refuses an unknown ordinal in a
//! request body, as before.

use cratestack::include_embedded_schema;

include_embedded_schema!("tests/fixtures/open_enum_server_closed.cstack");

use cratestack_schema::Plan;

#[test]
fn an_open_enum_is_still_closed_on_the_server() {
    assert_eq!(serde_json::from_str::<Plan>("2").unwrap(), Plan::Pro);
    let refused = serde_json::from_str::<Plan>("9").expect_err("server refuses 9");
    assert!(
        refused.to_string().contains("unknown ordinal 9"),
        "{refused}"
    );
    assert!(Plan::__cratestack_from_ordinal(9).is_err());
    assert_eq!(serde_json::to_string(&Plan::Free).unwrap(), "1");
    // `ordinal()` keeps its plain `i16` signature on the closed type.
    let _: i16 = Plan::Pro.ordinal();
}
