//! The generated Rust client says whether its schema is `transport rpc
//! cbor_only` in every subscription target it builds (cratestack#1380), so the
//! runtime never opens one over SSE.

use std::collections::BTreeSet;

use quote::ToTokens;

use super::generate_client_module_with;

const SCHEMA: &str = "\
transport rpc\n\
type Args {\n  n Int\n}\n\
type Tick {\n  n Int\n}\n\
model Note {\n  id Int @id\n  @@allow(\"read\", true)\n  @@emit(created)\n  @@subscribe\n}\n\
subscription procedure ticks(args: Args): Tick\n  @allow(true)\n";

fn render(cbor_only: bool) -> String {
    let schema = cratestack_parser::parse_schema(SCHEMA).expect("fixture parses");
    generate_client_module_with(
        &schema.models,
        &schema.procedures,
        &schema.subscription_procedures,
        schema.transport,
        &BTreeSet::new(),
        cbor_only,
    )
    .expect("client module generates")
    .to_token_stream()
    .to_string()
}

#[test]
fn both_subscription_methods_carry_the_flag() {
    let flagged = render(true);
    assert_eq!(flagged.matches("cbor_only : true").count(), 2, "{flagged}");
    assert!(!flagged.contains("cbor_only : false"));
    let plain = render(false);
    assert_eq!(plain.matches("cbor_only : false").count(), 2, "{plain}");
}
