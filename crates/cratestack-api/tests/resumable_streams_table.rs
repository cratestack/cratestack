//! `RESUMABLE_STREAMS` (cratestack#1019): the generated table lists exactly
//! the procedures a schema marks `@stream(resumable)`, keyed by the op key
//! the contract tables use, on a REST and an RPC schema alike. A plain
//! `@stream`, a buffered list and a unary procedure have no row, and a
//! schema with no mark emits an empty table.

use cratestack::is_resumable_stream;

#[cfg(feature = "cose")]
mod cose_support;

mod rpc {
    cratestack::include_server_schema!("tests/fixtures/resumable_streams_rpc.cstack", db = None);
}

mod rest {
    cratestack::include_server_schema!("tests/fixtures/resumable_streams_rest.cstack", db = None);
}

mod unmarked {
    cratestack::include_server_schema!(
        "tests/fixtures/subscription_procedure_no_database.cstack",
        db = None
    );
}

#[test]
fn an_rpc_schema_lists_exactly_the_resumable_stream() {
    assert_eq!(
        rpc::cratestack_schema::RESUMABLE_STREAMS,
        &["procedure.feed"]
    );
}

#[test]
fn a_rest_schema_lists_exactly_the_resumable_stream() {
    assert_eq!(
        rest::cratestack_schema::RESUMABLE_STREAMS,
        &["POST /$procs/feed"]
    );
}

#[test]
fn a_route_finds_its_row_the_way_the_contract_tables_do() {
    let rpc = rpc::cratestack_schema::RESUMABLE_STREAMS;
    assert!(is_resumable_stream(rpc, "POST", "procedure.feed"));
    assert!(!is_resumable_stream(rpc, "POST", "procedure.live"));
    let rest = rest::cratestack_schema::RESUMABLE_STREAMS;
    assert!(is_resumable_stream(rest, "POST", "/$procs/feed"));
    assert!(!is_resumable_stream(rest, "GET", "/$procs/feed"));
    assert!(!is_resumable_stream(rest, "POST", "/$procs/live"));
}

#[test]
fn every_listed_key_has_a_contract_row() {
    for (table, contracts) in [
        (
            rpc::cratestack_schema::RESUMABLE_STREAMS,
            rpc::cratestack_schema::ACCEPTED_CONTRACTS,
        ),
        (
            rest::cratestack_schema::RESUMABLE_STREAMS,
            rest::cratestack_schema::ACCEPTED_CONTRACTS,
        ),
    ] {
        for key in table {
            assert!(contracts.iter().any(|(k, _)| k == key), "{key}");
        }
    }
}

#[test]
fn a_schema_with_no_mark_emits_an_empty_table() {
    assert!(unmarked::cratestack_schema::RESUMABLE_STREAMS.is_empty());
}

/// The generated `envelope_layer(..)` hands the table to the layer: dropping
/// `.resumable_streams(super::RESUMABLE_STREAMS)` from the emitted body
/// leaves the layer's count at zero (the layer's `Debug` reports it).
#[cfg(feature = "cose")]
#[test]
fn the_generated_envelope_layer_stores_the_table() {
    use cose_support::{AUDIENCE, server_envelope};
    use cratestack::envelope_layer::EnvelopeMode;

    for shown in [
        format!(
            "{:?}",
            rpc::cratestack_schema::axum::envelope_layer(
                server_envelope(),
                EnvelopeMode::Required,
                AUDIENCE
            )
            .build()
            .expect("layer")
        ),
        format!(
            "{:?}",
            rest::cratestack_schema::axum::envelope_layer(
                server_envelope(),
                EnvelopeMode::Required,
                AUDIENCE
            )
            .build()
            .expect("layer")
        ),
    ] {
        assert!(shown.contains("resumable_streams: 1"), "{shown}");
    }
}
