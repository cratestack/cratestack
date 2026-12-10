//! `@stream(resumable)` over the generated RPC client (cratestack#1019): a
//! stream dropped at 80% resumes with exactly the remaining items, and the
//! chain continues to verify. The REST twin is `cose_client_resume_rest.rs`;
//! the cases are shared (`resume_cases!`).

mod compact_support;
mod cose_client_resume_support;
mod cose_client_support;

use compact_support::Anonymous;
use cose_client_resume_support::{End, Read, Stream};
use cratestack::{CodecSet, CratestackContext, CratestackError};
use cratestack_client_rust::{EnvelopeError, RpcClientError};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;

mod srv {
    cratestack::include_server_schema!("tests/fixtures/cose_client_resume_rpc.cstack", db = None);
}
mod cli {
    cratestack::include_client_schema!("tests/fixtures/cose_client_resume_rpc.cstack");
}

use cli::cratestack_schema as client_schema;
use srv::cratestack_schema as schema;

resume_procedures!(srv);

async fn serve(cut_after: Option<usize>) -> std::net::SocketAddr {
    let router = schema::axum::rpc_router(
        schema::Cratestack::builder().build(),
        Procedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        Anonymous,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    );
    cose_client_resume_support::serve_resumable(router, schema::axum::envelope_layer, cut_after)
        .await
}

async fn read(
    runtime: cratestack_client_rust::CratestackClient,
    which: Stream,
    count: i64,
) -> Read {
    let client = client_schema::client::Client::new(runtime);
    use client_schema::procedures;
    let opened = match which {
        Stream::Feed => {
            let args = procedures::feed::Args { count };
            client
                .rpc()
                .call_streaming::<_, client_schema::Item>("procedure.feed", &args)
                .await
        }
        Stream::Other => {
            let args = procedures::other::Args { count };
            client
                .rpc()
                .call_streaming::<_, client_schema::Item>("procedure.other", &args)
                .await
        }
        Stream::Plain => {
            let args = procedures::plain::Args { count };
            client
                .rpc()
                .call_streaming::<_, client_schema::Item>("procedure.plain", &args)
                .await
        }
    };
    let mut items = match opened {
        Ok(items) => items,
        Err(error) => {
            return Read {
                ids: vec![],
                end: End::Failed(error.to_string()),
            };
        }
    };
    let mut ids = Vec::new();
    let mut end = End::Complete;
    while let Some(next) = items.recv().await {
        match next {
            Ok(item) => ids.push(item.id),
            Err(RpcClientError::Envelope(EnvelopeError::StreamIncomplete)) => end = End::Incomplete,
            Err(RpcClientError::Envelope(EnvelopeError::Unverified)) => end = End::Unverified,
            Err(other) => end = End::Failed(other.to_string()),
        }
    }
    Read { ids, end }
}

resume_cases!();
