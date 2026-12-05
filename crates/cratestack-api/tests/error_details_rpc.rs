//! `CratestackError::with_details` on the RPC binding, real generated
//! `rpc_router` on a loopback listener, real generated Rust client: a unary
//! call, a batch frame and the terminal error of a subscription all carry
//! the details; an `Internal` error and oversized details carry none.
//! The REST half is `error_details_rest.rs`.

mod error_details_support;

mod server {
    cratestack::include_server_schema!("tests/fixtures/error_details_rpc.cstack", db = None);
}

mod client {
    cratestack::include_client_schema!("tests/fixtures/error_details_rpc.cstack");
}

use cratestack::{CratestackContext, CratestackError, SubscriptionStream};
use cratestack_client_rust::{
    CborCodec, ClientConfig, CratestackClient, RpcClientError, SubscriptionTransport,
};
use error_details_support::{Anyone, details, error_for, serve};
use server::cratestack_schema as srv;
use srv::procedures::{fail, ticks};

#[derive(Clone)]
struct Registry;

impl srv::procedures::ProcedureRegistry for Registry {
    async fn fail(
        &self,
        _: &srv::Cratestack,
        _: &CratestackContext,
        args: fail::Args,
        _: fail::Authorized,
    ) -> Result<fail::Output, CratestackError> {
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

async fn spawn(transport: SubscriptionTransport) -> Client {
    let router = srv::axum::rpc_router(
        srv::Cratestack::builder().build(),
        Registry,
        (),
        cratestack_codec_cbor::CborCodec,
        Anyone,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    );
    let addr = serve(router).await;
    let base = reqwest::Url::parse(&format!("http://{addr}")).unwrap();
    let config = ClientConfig::new(base).with_subscription_transport(transport);
    Client::new(CratestackClient::new(config, CborCodec))
}

fn args(kind: &str) -> client::cratestack_schema::procedures::fail::Args {
    client::cratestack_schema::procedures::fail::Args {
        args: client::cratestack_schema::Args { kind: kind.into() },
    }
}

fn ticks_args(kind: &str) -> client::cratestack_schema::procedures::ticks::Args {
    client::cratestack_schema::procedures::ticks::Args {
        args: client::cratestack_schema::Args { kind: kind.into() },
    }
}

fn remote(error: RpcClientError) -> cratestack_client_rust::RpcRemoteError {
    match error {
        RpcClientError::Remote(remote) => remote,
        other => panic!("expected a remote error, got {other:?}"),
    }
}

#[tokio::test]
async fn a_unary_error_carries_its_details() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let remote = remote(
        client
            .procedures()
            .fail(&args("validation"))
            .await
            .unwrap_err(),
    );
    assert_eq!(remote.status, 422);
    assert_eq!(remote.body.code, "invalid_argument");
    assert_eq!(remote.body.message, "bad name");
    assert_eq!(remote.body.details, Some(details()));
}

#[tokio::test]
async fn a_refusal_with_details_keeps_its_code_and_details() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let remote = remote(
        client
            .procedures()
            .fail(&args("forbidden"))
            .await
            .unwrap_err(),
    );
    assert_eq!(remote.body.code, "permission_denied");
    assert_eq!(remote.body.details, Some(details()));
}

#[tokio::test]
async fn an_error_without_details_reads_none() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let remote = remote(client.procedures().fail(&args("plain")).await.unwrap_err());
    assert_eq!(remote.body.details, None);
}

#[tokio::test]
async fn internal_errors_and_oversized_details_carry_none() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let internal = remote(
        client
            .procedures()
            .fail(&args("internal"))
            .await
            .unwrap_err(),
    );
    assert_eq!(internal.body.code, "internal");
    assert_eq!(internal.body.message, "internal error");
    assert_eq!(internal.body.details, None);
    let big = remote(client.procedures().fail(&args("big")).await.unwrap_err());
    assert_eq!(big.body.details, None);
}

#[tokio::test]
async fn a_batch_frame_error_carries_its_details() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let (first, second) = (args("conflict"), args("validation"));
    let mut batch = client.batch();
    let one = client.procedures().fail(&first).queue(&mut batch);
    let two = client.procedures().fail(&second).queue(&mut batch);
    let mut results = batch.send().await.expect("the batch round trip");
    let one = remote(results.take(one).unwrap_err());
    let two = remote(results.take(two).unwrap_err());
    assert_eq!(one.body.code, "conflict");
    assert_eq!(one.body.details, Some(details()));
    assert_eq!(two.body.code, "invalid_argument");
    assert_eq!(two.body.details, Some(details()));
}

async fn terminal_error(
    transport: SubscriptionTransport,
) -> cratestack_client_rust::RpcRemoteError {
    let client = spawn(transport).await;
    let mut subscription = client
        .procedures()
        .ticks(&ticks_args("validation"))
        .await
        .unwrap();
    while let Some(item) = subscription.recv().await {
        if let Err(error) = item {
            return remote(error.into());
        }
    }
    panic!("the subscription ended without its error");
}

#[tokio::test]
async fn a_stream_terminal_error_carries_its_details_over_sse() {
    let remote = terminal_error(SubscriptionTransport::Sse).await;
    assert_eq!(remote.body.code, "invalid_argument");
    assert_eq!(remote.body.details, Some(details()));
}

#[tokio::test]
async fn a_stream_terminal_error_carries_its_details_over_cbor_seq() {
    let remote = terminal_error(SubscriptionTransport::CborSeq).await;
    assert_eq!(remote.body.code, "invalid_argument");
    assert_eq!(remote.body.details, Some(details()));
}
