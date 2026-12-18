//! `transport rpc cbor_only` (cratestack#1380): the generated Dart client
//! never selects SSE or a JSON socket, and `auto` is `cborSeq`. The same
//! schema without the option keeps its fallback chain.

use cratestack_client_dart::{DartGeneratorConfig, generate_package};

fn sockets(cbor_only: bool) -> String {
    let source =
        std::fs::read_to_string("tests/fixtures/subscriptions_rpc.cstack").expect("fixture");
    let source = if cbor_only {
        assert!(source.contains("transport rpc\n"));
        source.replacen("transport rpc\n", "transport rpc cbor_only\n", 1)
    } else {
        source
    };
    let schema = cratestack_parser::parse_schema(&source).expect("fixture should parse");
    let package = generate_package(
        &schema,
        &DartGeneratorConfig {
            library_name: "subscriptions_client".to_owned(),
            ..DartGeneratorConfig::default()
        },
    )
    .expect("default template should render");
    package
        .files
        .iter()
        .find(|file| file.file_name == "lib/src/subscription_sockets.dart")
        .expect("sockets file generated")
        .contents
        .clone()
}

#[test]
fn a_cbor_only_client_pins_auto_to_cbor_seq_and_refuses_sse_and_sockets() {
    let sockets = sockets(true);
    assert!(
        sockets.contains(
            "CratestackSubscriptionTransport.cborSeq ||\n    CratestackSubscriptionTransport.auto =>\n      http(true),"
        ),
        "{sockets}"
    );
    assert!(sockets.contains("code: 'cbor_only',"));
    for gone in [
        "cratestackSubscribeSse",
        "_cratestackOpenWebSocket",
        "_cratestackJsonProtocol",
        "web_socket_channel",
        "subscription_webtransport",
        "_cratestackDeferred",
    ] {
        assert!(
            !sockets.contains(gone),
            "`{gone}` is still emitted:\n{sockets}"
        );
    }
}

#[test]
fn without_the_option_the_chain_is_what_it_was() {
    let sockets = sockets(false);
    assert!(sockets.contains("(cborSeq ? cratestackSubscribeCborSeq : cratestackSubscribeSse)("));
    assert!(sockets.contains(
        "CratestackSubscriptionTransport.auto when options.credentials == null => sse(),"
    ));
    assert!(!sockets.contains("cbor_only"));
}
