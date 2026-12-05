//! The generated `client::Procedures` trait and `FakeProcedures` on a
//! streaming (`T[]`) procedure: the fake replays its items through the same
//! channel type the real client returns, and the real client implements the
//! trait, checked against the real server.

use std::sync::Arc;

use cratestack_client_rust::{ClientConfig, CratestackClient, RpcClientError};
use cratestack_codec_cbor::CborCodec;
use rpc_streaming_client_rust_example::{
    StaticAuthId,
    cratestack_schema::{
        self, Tick, TickerArgs,
        client::{FakeProcedures, Procedures},
        procedures::ticks,
    },
};
use url::Url;

fn args(start: i64, count: i64) -> ticks::Args {
    ticks::Args {
        args: TickerArgs { start, count },
    }
}

async fn drain(procedures: &dyn Procedures, args: &ticks::Args) -> Vec<Tick> {
    let mut stream = procedures.ticks(args).await.expect("stream opens");
    let mut items = Vec::new();
    while let Some(item) = stream.recv().await {
        items.push(item.expect("item"));
    }
    items
}

#[test]
fn the_trait_is_dyn_compatible() {
    let _: Arc<dyn Procedures> = Arc::new(FakeProcedures::new());
}

#[tokio::test]
async fn the_fake_stream_yields_the_items_in_order_then_ends() {
    let fake = FakeProcedures::new().on_ticks(|args| {
        Ok((0..args.args.count)
            .map(|index| Tick {
                index,
                value: args.args.start + index,
            })
            .collect())
    });
    let procedures: &dyn Procedures = &fake;

    let items = drain(procedures, &args(10, 3)).await;
    let seen: Vec<_> = items.iter().map(|tick| (tick.index, tick.value)).collect();
    assert_eq!(seen, [(0, 10), (1, 11), (2, 12)]);
}

#[tokio::test]
async fn the_fake_returns_a_handler_error_before_the_stream_opens() {
    let fake = FakeProcedures::new().on_ticks(|_| Err(RpcClientError::BadInput("no".to_owned())));
    let result = Procedures::ticks(&fake, &args(0, 1)).await;
    assert!(matches!(result, Err(RpcClientError::BadInput(_))));
}

#[tokio::test]
async fn a_procedure_without_a_handler_is_unimplemented() {
    let fake = FakeProcedures::new();
    let error = Procedures::ticks(&fake, &args(0, 1))
        .await
        .expect_err("no handler");
    match error {
        RpcClientError::Remote(remote) => assert_eq!(remote.body.code, "unimplemented"),
        other => panic!("expected the unimplemented error, got {other:?}"),
    }
}

#[tokio::test]
async fn the_real_client_implements_the_trait() {
    let (base_url, _server) = spawn_real_server().await;
    let runtime = CratestackClient::new(ClientConfig::new(base_url), CborCodec)
        .with_request_authorizer(Arc::new(StaticAuthId(1)));
    let client = cratestack_schema::client::Client::new(runtime);
    let procedures = client.procedures();
    let procedures: &dyn Procedures = &procedures;

    let items = drain(procedures, &args(100, 4)).await;
    let values: Vec<_> = items.iter().map(|tick| tick.value).collect();
    assert_eq!(values, [100, 101, 102, 103]);
}

async fn spawn_real_server() -> (Url, tokio::task::JoinHandle<()>) {
    let app = rpc_streaming_example::build_router();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener should bind");
    let address = listener.local_addr().expect("listener address");
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.expect("server should run");
    });
    let base_url = Url::parse(&format!("http://{address}/")).expect("base URL parses");
    (base_url, handle)
}
