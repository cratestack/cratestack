//! What the client module emits for `Procedures` / `FakeProcedures`, on
//! both transports, as rendered token text.

use std::collections::BTreeSet;

use quote::ToTokens;

use crate::client::generate_client_module;
use cratestack_core::TransportStyle;

const SCHEMA: &str = "\
type PingArgs {\n  note String\n}\n\
type Reply {\n  note String\n}\n\
procedure ping(args: PingArgs): Reply\n\
procedure ticks(args: PingArgs): Reply[]\n";

fn render(source: &str, transport: TransportStyle) -> String {
    let schema = cratestack_parser::parse_schema(source).expect("fixture schema should parse");
    generate_client_module(
        &schema.models,
        &schema.procedures,
        &[],
        transport,
        &BTreeSet::new(),
    )
    .expect("client module should generate")
    .to_token_stream()
    .to_string()
}

#[test]
fn rpc_emits_the_trait_with_a_stream_method_and_a_fake() {
    let rendered = render(SCHEMA, TransportStyle::Rpc);
    assert!(
        rendered.contains("pub trait Procedures : Send + Sync"),
        "{rendered}"
    );
    assert!(
        rendered.contains("pub trait Procedures {"),
        "wasm32 half — {rendered}"
    );
    assert!(rendered.contains("impl < C > Procedures for ProceduresClient < C >"));
    assert!(rendered.contains("pub struct FakeProcedures"));
    assert!(rendered.contains("pub fn on_ping"));
    assert!(rendered.contains("pub fn on_ticks"));
    assert!(
        rendered.contains("replay_stream"),
        "stream fake replays a Vec"
    );
    assert!(rendered.contains("RpcClientError :: unimplemented"));
}

#[test]
fn rest_emits_the_trait_with_empty_headers_and_the_rest_error() {
    let rendered = render(SCHEMA, TransportStyle::Rest);
    assert!(
        rendered.contains("pub trait Procedures : Send + Sync"),
        "{rendered}"
    );
    assert!(
        rendered.contains("ProceduresClient :: ping (self , args , & [])"),
        "{rendered}"
    );
    assert!(rendered.contains("ClientError :: unimplemented"));
    assert!(
        !rendered.contains("replay_stream"),
        "REST has no stream method"
    );
}

#[test]
fn a_schema_without_procedures_still_gets_an_empty_trait_and_fake() {
    for transport in [TransportStyle::Rest, TransportStyle::Rpc] {
        let rendered = render("", transport);
        assert!(rendered.contains("pub trait Procedures"), "{rendered}");
        assert!(rendered.contains("pub struct FakeProcedures"), "{rendered}");
    }
}
