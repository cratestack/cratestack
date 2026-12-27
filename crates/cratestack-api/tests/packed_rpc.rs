//! Packed bodies over the real generated server and Rust client, `transport
//! rpc packed`.

mod srv {
    cratestack::include_server_schema!(
        "tests/fixtures/packed_rpc.cstack",
        db = None,
        decimal = RustDecimal
    );
}
mod cli {
    cratestack::include_client_schema!("tests/fixtures/packed_rpc.cstack", decimal = RustDecimal);
}

macro_rules! call {
    ($client:ident, $op:ident, $args:expr) => {
        $client.procedures().$op($args).await
    };
}

/// The rows of a list: the RPC client hands them on one by one.
macro_rules! list {
    ($client:ident, $limit:expr) => {{
        let args = wire::procedures::rows::Args { limit: $limit };
        let mut items = $client.procedures().rows(&args).await.unwrap();
        let mut rows = Vec::new();
        while let Some(item) = items.recv().await {
            rows.push(item.unwrap());
        }
        rows
    }};
}

include!("packed_support/cases.rs");

fn router() -> cratestack::axum::Router {
    schema::axum::rpc_router(
        schema::Cratestack::builder().build(),
        Procedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        Anonymous,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    )
}

/// A `@stream` has no packed body: it goes on with compact keys.
#[tokio::test]
async fn a_stream_uses_compact_keys_beside_packed() {
    let (base, log) = spawn().await;
    let client = client(&base, Some(CompactStart::Always));
    let args = wire::procedures::ticks::Args { limit: 3 };
    let mut ticks = call!(client, ticks, &args).unwrap();
    let mut items = Vec::new();
    while let Some(item) = ticks.recv().await {
        items.push(item.unwrap());
    }
    assert_eq!(json(&items), json(&rows(3)));
    assert_eq!(log.lock().unwrap()[0].1, COMPACT_CBOR_SEQ);
}
