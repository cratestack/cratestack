//! `CompactStart` against the real generated RPC server (ADR 0025 §4): the
//! generated `Client::with_compact_keys_starting(.., Always)` sends its very
//! first request body compact, where the adaptive client sends it named.

mod compact_support;

use std::sync::{Arc, Mutex};

use compact_support::Anonymous;
use cratestack::axum::extract::Request;
use cratestack::axum::middleware::{Next, from_fn};
use cratestack::compact::COMPACT_CBOR;
use cratestack::{CodecSet, CratestackContext, CratestackError};
use cratestack_client_rust::{ClientConfig, CompactStart, CratestackClient};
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

/// The request `Content-Type` of every call served.
type Sent = Arc<Mutex<Vec<String>>>;

async fn spawn() -> (std::net::SocketAddr, Sent) {
    let sent = Sent::default();
    let seen = sent.clone();
    let router = schema::axum::rpc_router(
        schema::Cratestack::builder().build(),
        Procedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        Anonymous,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    )
    .layer(from_fn(move |request: Request, next: Next| {
        let seen = seen.clone();
        async move {
            let content_type = request
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_owned();
            seen.lock().unwrap().push(content_type);
            next.run(request).await
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { cratestack::axum::serve(listener, router).await.unwrap() });
    (addr, sent)
}

fn order() -> client_schema::Order {
    client_schema::Order {
        id: 7,
        name: "ada".to_owned(),
        note: None,
        address: client_schema::Address {
            street: "main".to_owned(),
            city: "oslo".to_owned(),
        },
        tags: vec!["a".to_owned()],
    }
}

async fn first_request_type(start: Option<CompactStart>) -> String {
    let (addr, sent) = spawn().await;
    let base = reqwest::Url::parse(&format!("http://{addr}")).unwrap();
    let runtime = CratestackClient::cbor(ClientConfig::new(base));
    let client = match start {
        Some(start) => client_schema::client::Client::with_compact_keys_starting(runtime, start),
        None => client_schema::client::Client::with_compact_keys(runtime),
    };
    let args = client_schema::procedures::echo_order::Args { order: order() };
    let back = client.procedures().echo_order(&args).await.unwrap();
    assert_eq!(back.address.city, "oslo");
    sent.lock().unwrap()[0].clone()
}

#[tokio::test]
async fn always_sends_the_first_body_compact() {
    assert_eq!(
        first_request_type(Some(CompactStart::Always)).await,
        COMPACT_CBOR
    );
}

#[tokio::test]
async fn adaptive_sends_the_first_body_named() {
    assert_eq!(first_request_type(None).await, "application/cbor");
    assert_eq!(
        first_request_type(Some(CompactStart::Adaptive)).await,
        "application/cbor"
    );
}
