//! `CompactStart`: an adaptive client waits for a compact answer, an
//! `Always` client sends compact from the first call and never goes back.

use cratestack_core::compact::{KeyNode, KeyStruct, KeyTables, OpKeys};
use reqwest::Method;

use super::CompactStart;
use crate::client::compact::CompactCall;
use crate::client::route::RouteRef;
use crate::config::ClientConfig;
use crate::{CborCodec, CratestackClient};

fn tables() -> KeyTables {
    KeyTables {
        types: vec![KeyStruct {
            fields: vec![("name".to_owned(), KeyNode::Opaque)],
        }],
        ops: vec![OpKeys {
            op: "POST /widgets".to_owned(),
            digest: [4; 32],
            request: KeyNode::Struct(0),
            response: KeyNode::Struct(0),
        }],
    }
}

fn client(start: Option<CompactStart>) -> CratestackClient<CborCodec> {
    let client = CratestackClient::new(
        ClientConfig::new("http://example.invalid".parse().expect("url")),
        CborCodec,
    )
    .with_compact_keys(tables());
    match start {
        Some(start) => client.with_compact_start(start),
        None => client,
    }
}

fn plan(client: &CratestackClient<CborCodec>) -> CompactCall {
    client
        .at(RouteRef::new("/widgets", &[]))
        .compact_call(&Method::POST, &[], true)
        .expect("the op is in the tables")
}

#[test]
fn the_default_waits_for_a_compact_answer() {
    assert_eq!(CompactStart::default(), CompactStart::Adaptive);
    assert!(!plan(&client(None)).send_compact);
    assert!(!plan(&client(Some(CompactStart::Adaptive))).send_compact);
}

#[test]
fn always_sends_compact_from_the_first_call() {
    assert!(plan(&client(Some(CompactStart::Always))).send_compact);
}

#[test]
fn always_is_not_turned_back_by_a_415_or_a_plain_answer() {
    let client = client(Some(CompactStart::Always));
    let call = plan(&client);
    call.note_failure(415);
    assert!(
        plan(&client).send_compact,
        "a 415 is returned, not a fallback"
    );
    call.state.set_compact(&call.op, false);
    assert!(plan(&client).send_compact, "a plain answer changes nothing");
}

#[test]
fn a_415_still_turns_an_adaptive_client_back() {
    let client = client(None);
    let call = plan(&client);
    call.state.set_compact(&call.op, true);
    assert!(plan(&client).send_compact);
    call.note_failure(415);
    assert!(!plan(&client).send_compact);
}

#[test]
fn without_compact_keys_the_start_changes_nothing() {
    let plain = CratestackClient::new(
        ClientConfig::new("http://example.invalid".parse().expect("url")),
        CborCodec,
    )
    .with_compact_start(CompactStart::Always);
    assert!(
        plain
            .at(RouteRef::new("/widgets", &[]))
            .compact_call(&Method::POST, &[], true)
            .is_none()
    );
}
