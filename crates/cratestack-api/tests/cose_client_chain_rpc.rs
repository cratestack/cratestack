//! A signed `@stream` over the generated RPC client in both consumption
//! modes (cratestack#1009), against the generated `rpc_router` behind an
//! `EnvelopeLayer` in chain mode, with a hop that attacks the stream. The
//! REST twin is `cose_client_chain_rest.rs`; the cases are shared
//! (`chain_cases!`).

mod compact_support;
mod cose_client_chain_support;
mod cose_client_support;

use compact_support::Anonymous;
use cose_client_chain_support::{Mutation, Seen};
use cratestack::{CodecSet, CratestackContext, CratestackError};
use cratestack_client_rust::{EnvelopeError, RpcClientError, StreamConsumption};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;

mod srv {
    cratestack::include_server_schema!("tests/fixtures/compact_rpc.cstack", db = None);
}
mod cli {
    cratestack::include_client_schema!("tests/fixtures/compact_rpc.cstack");
}

use cli::cratestack_schema as client_schema;
use srv::cratestack_schema as schema;

compact_procedures!(srv);

async fn serve(mutation: Mutation) -> std::net::SocketAddr {
    let router = schema::axum::rpc_router(
        schema::Cratestack::builder().build(),
        Procedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        Anonymous,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    );
    cose_client_chain_support::serve(router, schema::axum::envelope_layer, mutation).await
}

async fn ticks(addr: std::net::SocketAddr, mode: StreamConsumption, count: i64) -> Vec<Seen> {
    let runtime = cose_client_support::runtime(
        addr,
        cose_client_support::client_envelope(
            cose_client_support::Kind::Ed25519,
            cose_client_support::AUDIENCE,
        ),
    )
    .with_stream_consumption(mode);
    let client = client_schema::client::Client::new(runtime);
    let args = client_schema::procedures::ticks::Args { count };
    let mut items = match client
        .rpc()
        .call_streaming::<_, client_schema::Item>("procedure.ticks", &args)
        .await
    {
        Ok(items) => items,
        Err(error) => return vec![Seen::Other(error.to_string())],
    };
    let mut seen = Vec::new();
    while let Some(next) = items.recv().await {
        seen.push(match next {
            Ok(item) => Seen::Item(item.id),
            Err(RpcClientError::Envelope(EnvelopeError::Unverified)) => Seen::Unverified,
            Err(RpcClientError::Envelope(EnvelopeError::StreamIncomplete)) => Seen::Incomplete,
            Err(other) => Seen::Other(other.to_string()),
        });
    }
    seen
}

chain_cases!();
