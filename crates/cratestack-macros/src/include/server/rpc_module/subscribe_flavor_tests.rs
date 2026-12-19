//! What `transport rpc cbor_only` changes in the generated RPC module
//! (cratestack#1380), and that a schema without it is untouched.

use quote::quote;

use super::build_rpc_module;

fn module(ops: bool, cbor_only: bool) -> String {
    let ops = if ops {
        vec![quote! { "procedure.readings" }]
    } else {
        Vec::new()
    };
    build_rpc_module(true, &[], &ops, &quote! { dispatcher }, cbor_only).to_string()
}

#[test]
fn cbor_only_without_a_subscription_op_mounts_no_subscribe_route() {
    let module = module(false, true);
    assert!(!module.contains("RPC_SUBSCRIBE_PATH"), "{module}");
    assert!(!module.contains("rpc_subscribe_dispatch"), "{module}");
    assert!(module.contains("CborOnlyLayer"), "{module}");
}

#[test]
fn cbor_only_with_a_subscription_op_negotiates_cbor_seq_and_refuses_in_cbor() {
    let module = module(true, true);
    assert!(module.contains("RPC_SUBSCRIBE_PATH"), "{module}");
    assert!(
        module.contains("negotiate_cbor_only_subscribe_binding"),
        "{module}"
    );
    assert!(
        module.contains("encode_cbor_only_subscribe_error"),
        "{module}"
    );
    assert!(module.contains("serve_cbor_only_subscription"), "{module}");
    assert!(!module.contains("negotiate_subscribe_binding"), "{module}");
    assert!(!module.contains("encode_subscribe_error"), "{module}");
    assert!(module.contains("CborOnlyLayer"), "{module}");
}

#[test]
fn without_the_option_the_module_is_what_it_was() {
    for ops in [false, true] {
        let module = module(ops, false);
        assert!(module.contains("RPC_SUBSCRIBE_PATH"), "{module}");
        assert!(!module.contains("CborOnlyLayer"), "{module}");
        assert!(!module.contains("cbor_only"), "{module}");
    }
}
