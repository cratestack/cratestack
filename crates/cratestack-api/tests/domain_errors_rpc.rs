//! `DomainError` on the RPC binding, real generated `rpc_router` on a
//! loopback listener: a unary call answers the domain error's status and
//! extra headers with an `RpcErrorBody` whose `domainError` member carries
//! the application's code and body exactly; the real generated Rust client
//! reads it back as `RpcClientError::Domain`, unary, in a batch frame and as
//! the terminal error of a subscription. The REST half is
//! `domain_errors_rest.rs`.

mod domain_errors_support;

mod server {
    cratestack::include_server_schema!("tests/fixtures/domain_errors_rpc.cstack", db = None);
}

mod client {
    cratestack::include_client_schema!("tests/fixtures/domain_errors_rpc.cstack");
}

use cratestack::rpc::RpcErrorBody;
use cratestack::{CratestackCodec, CratestackContext, CratestackError, SubscriptionStream};
use cratestack_client_rust::{
    CborCodec, ClientConfig, CratestackClient, RpcClientError, SubscriptionTransport,
};
use domain_errors_support::{Anyone, BODY, CODE, assert_gone, error_for, serve};
use server::cratestack_schema as srv;
use srv::procedures::{send, ticks};

#[derive(Clone)]
struct Registry;

impl srv::procedures::ProcedureRegistry for Registry {
    async fn send(
        &self,
        _: &srv::Cratestack,
        _: &CratestackContext,
        args: send::Args,
        _: send::Authorized,
    ) -> Result<send::Output, CratestackError> {
        Err(error_for(&args.args.kind))
    }

    async fn ticks(
        &self,
        _: &srv::Cratestack,
        _: &CratestackContext,
        args: ticks::Args,
        _: ticks::Authorized,
    ) -> Result<SubscriptionStream<ticks::Output>, CratestackError> {
        let end = Err(error_for(&args.args.kind));
        Ok(Box::pin(cratestack::futures::stream::iter(vec![end])))
    }
}

type Client = client::cratestack_schema::client::Client<CborCodec>;

async fn serve_rpc() -> std::net::SocketAddr {
    serve(srv::axum::rpc_router(
        srv::Cratestack::builder().build(),
        Registry,
        (),
        cratestack_codec_cbor::CborCodec,
        Anyone,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    ))
    .await
}

async fn spawn(transport: SubscriptionTransport) -> Client {
    let addr = serve_rpc().await;
    let base = reqwest::Url::parse(&format!("http://{addr}")).unwrap();
    let config = ClientConfig::new(base).with_subscription_transport(transport);
    Client::new(CratestackClient::new(config, CborCodec))
}

fn args(kind: &str) -> client::cratestack_schema::procedures::send::Args {
    client::cratestack_schema::procedures::send::Args {
        args: client::cratestack_schema::Args { kind: kind.into() },
    }
}

#[tokio::test]
async fn a_unary_call_answers_the_status_and_carries_the_body_whole() {
    let addr = serve_rpc().await;
    let input = cratestack_codec_cbor::CborCodec
        .encode(&serde_json::json!({ "args": { "kind": "gone" } }))
        .unwrap();
    let response = reqwest::Client::new()
        .post(format!("http://{addr}/rpc/procedure.send"))
        .header("content-type", "application/cbor")
        .header("accept", "application/cbor")
        .body(input)
        .send()
        .await
        .expect("the HTTP round trip");
    assert_eq!(response.status().as_u16(), 410);
    let retry_after = response.headers().get("retry-after").cloned();
    assert_eq!(retry_after.unwrap().to_str().unwrap(), "120");
    let bytes = response.bytes().await.unwrap();
    let body: RpcErrorBody = cratestack_codec_cbor::CborCodec.decode(&bytes).unwrap();
    assert_eq!(
        (body.code.as_str(), body.message.as_str()),
        ("not_found", "Gone")
    );
    let domain = body.domain_error().expect("the domainError member");
    assert_eq!((domain.code(), domain.body()), (CODE, BODY));
}

#[tokio::test]
async fn the_generated_client_reads_a_domain_error() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let error = client.procedures().send(&args("gone")).await.unwrap_err();
    assert!(matches!(error, RpcClientError::Domain(_)), "{error:?}");
    assert_gone(error.domain_error());
    let plain = client.procedures().send(&args("x")).await.unwrap_err();
    assert_eq!(
        plain.remote().expect("remote").body.code,
        "invalid_argument"
    );
}

#[tokio::test]
async fn a_batch_frame_is_a_domain_error() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let (first, second) = (args("gone"), args("x"));
    let mut batch = client.batch();
    let one = client.procedures().send(&first).queue(&mut batch);
    let two = client.procedures().send(&second).queue(&mut batch);
    let mut results = batch.send().await.expect("the batch round trip");
    assert_gone(results.take(one).unwrap_err().domain_error());
    let two = results.take(two).unwrap_err();
    assert_eq!(two.remote().expect("remote").body.code, "invalid_argument");
}

#[tokio::test]
async fn a_stream_terminal_error_is_a_domain_error_over_sse_and_cbor_seq() {
    for transport in [SubscriptionTransport::Sse, SubscriptionTransport::CborSeq] {
        let client = spawn(transport).await;
        let ticks = client::cratestack_schema::procedures::ticks::Args {
            args: client::cratestack_schema::Args {
                kind: "gone".into(),
            },
        };
        let mut subscription = client.procedures().ticks(&ticks).await.unwrap();
        let mut found = None;
        while let Some(item) = subscription.recv().await {
            if let Err(error) = item {
                found = Some(RpcClientError::from(error));
                break;
            }
        }
        assert_gone(found.expect("the terminal error").domain_error());
    }
}
