//! cratestack#1000: the Rust client's `RpcClient::batch_cbor_seq*` against
//! a real generated server over a socket: a round trip, a partial failure,
//! and a stream the server ends early with a typed error. No database.

use std::net::SocketAddr;

use cratestack::include_server_schema;
use cratestack::rpc::{RpcFrameValue, RpcRequest};
use cratestack::serde_json::json;
use cratestack::{AuthProvider, BATCH_MAX_ITEMS, CodecSet, CratestackContext, CratestackError};
use cratestack::{RequestContext, Value};
use cratestack_client_rust::{CborCodec as ClientCbor, ClientConfig, RpcClient, RpcClientError};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;

include_server_schema!("tests/fixtures/rpc_batch_cbor_seq.cstack", db = None);

#[derive(Clone, Default)]
struct Procedures;

impl cratestack_schema::procedures::ProcedureRegistry for Procedures {
    fn ping(
        &self,
        _db: &cratestack_schema::Cratestack,
        _ctx: &CratestackContext,
        args: cratestack_schema::procedures::ping::Args,
        _authorized: cratestack_schema::procedures::ping::Authorized,
    ) -> impl core::future::Future<
        Output = Result<cratestack_schema::procedures::ping::Output, CratestackError>,
    > + Send {
        async move { Ok(args.args) }
    }
}

#[derive(Clone)]
struct AllowAll;

impl AuthProvider for AllowAll {
    type Error = CratestackError;

    fn authenticate(
        &self,
        _request: &RequestContext<'_>,
    ) -> impl core::future::Future<Output = Result<CratestackContext, Self::Error>> + Send {
        core::future::ready(Ok(CratestackContext::authenticated([(
            "id".to_owned(),
            Value::Int(1),
        )])))
    }
}

async fn serve() -> (RpcClient<ClientCbor>, tokio::task::JoinHandle<()>) {
    let router = cratestack_schema::axum::rpc_router(
        cratestack_schema::Cratestack::builder().build(),
        Procedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        AllowAll,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("addr");
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.expect("serve");
    });
    let base = url::Url::parse(&format!("http://{addr}")).expect("url");
    (RpcClient::cbor(ClientConfig::new(base)), server)
}

fn ping(id: u64, op: &str, message: &str) -> RpcRequest {
    RpcRequest {
        id,
        op: op.to_owned(),
        input: RpcFrameValue::from(json!({ "args": { "message": message } })),
        idem: None,
    }
}

#[tokio::test]
async fn the_client_round_trips_a_cbor_seq_batch_with_a_partial_failure() {
    let (client, _server) = serve().await;
    let requests = [
        ping(1, "procedure.ping", "a"),
        ping(2, "procedure.missing", "b"),
        ping(3, "procedure.ping", "c"),
    ];
    let outcome = client.batch_cbor_seq(&requests).await.expect("batch");
    assert!(outcome.stream_error.is_none());
    let ids: Vec<u64> = outcome.frames.iter().map(|f| f.id).collect();
    assert_eq!(ids, [1, 2, 3]);
    let first: cratestack::serde_json::Value = outcome.frames[0].output.clone().unwrap().into();
    assert_eq!(first, json!({ "message": "a" }));
    assert_eq!(outcome.frames[1].error.as_ref().unwrap().code, "not_found");
    assert!(outcome.frames[2].error.is_none());
}

#[tokio::test]
async fn the_streaming_call_yields_each_answer_and_ends_on_the_server_error() {
    let (client, _server) = serve().await;
    let requests: Vec<RpcRequest> = (0..BATCH_MAX_ITEMS as u64 + 1)
        .map(|id| ping(id, "procedure.ping", "x"))
        .collect();
    let mut answers = client
        .batch_cbor_seq_streaming(&requests)
        .await
        .expect("open");
    let mut frames = 0;
    let error = loop {
        match answers
            .recv()
            .await
            .expect("the stream ends with an error item")
        {
            Ok(_) => frames += 1,
            Err(error) => break error,
        }
    };
    assert_eq!(frames, BATCH_MAX_ITEMS);
    let RpcClientError::Remote(remote) = error else {
        panic!("expected the server's typed error, got {error:?}");
    };
    assert_eq!(remote.body.code, "invalid_argument");
    assert!(remote.body.message.contains("maximum of 1000"));
    assert!(answers.recv().await.is_none());
}
