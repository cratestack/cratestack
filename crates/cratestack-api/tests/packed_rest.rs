//! Packed bodies over the real generated server and Rust client, `transport
//! rest packed`.

mod srv {
    cratestack::include_server_schema!(
        "tests/fixtures/packed_rest.cstack",
        db = None,
        decimal = RustDecimal
    );
}
mod cli {
    cratestack::include_client_schema!("tests/fixtures/packed_rest.cstack", decimal = RustDecimal);
}

macro_rules! call {
    ($client:ident, $op:ident, $args:expr) => {
        $client.procedures().$op($args, &[]).await
    };
}

macro_rules! list {
    ($client:ident, $limit:expr) => {{
        let args = wire::procedures::rows::Args { limit: $limit };
        call!($client, rows, &args).unwrap()
    }};
}

include!("packed_support/cases.rs");

fn router() -> cratestack::axum::Router {
    schema::axum::router(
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
    let items = call!(client, ticks, &args).unwrap();
    assert_eq!(json(&items), json(&rows(3)));
    assert_eq!(log.lock().unwrap()[0].1, COMPACT_CBOR_SEQ);
}
