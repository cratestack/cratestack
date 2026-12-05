//! `CratestackError::with_details` on the REST binding, real generated
//! `router` on a loopback listener, real generated Rust client: a unary
//! call and the terminal error of a subscription carry the details; an
//! `Internal` error and oversized details carry none. REST has no
//! procedure batch (`BatchItemError` has no `details` member, see the
//! changelog). The RPC half is `error_details_rest.rs`.

mod error_details_support;

mod server {
    cratestack::include_server_schema!("tests/fixtures/error_details_rest.cstack", db = None);
}

mod client {
    cratestack::include_client_schema!("tests/fixtures/error_details_rest.cstack");
}

use cratestack::{CratestackContext, CratestackError, SubscriptionStream};
use cratestack_client_rust::{
    CborCodec, ClientConfig, ClientError, CratestackClient, SubscriptionTransport,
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
    let router = srv::axum::router(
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

/// The status and the decoded envelope of a remote error.
fn remote(error: ClientError) -> (u16, cratestack::CratestackErrorResponse) {
    match error {
        ClientError::Remote {
            status,
            error: Some(error),
            ..
        } => (status.as_u16(), *error),
        other => panic!("expected a remote error with an envelope, got {other:?}"),
    }
}

fn plain(details: Option<serde_json::Value>) -> Option<cratestack::Value> {
    details.map(cratestack::Value::from_plain_json)
}

#[tokio::test]
async fn a_unary_error_carries_its_details() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let remote = remote(
        client
            .procedures()
            .fail(&args("validation"), &[])
            .await
            .unwrap_err(),
    );
    assert_eq!(remote.0, 422);
    assert_eq!(remote.1.code, "VALIDATION_ERROR");
    assert_eq!(remote.1.message, "bad name");
    assert_eq!(remote.1.details, plain(Some(details())));
}

#[tokio::test]
async fn a_refusal_with_details_keeps_its_code_and_details() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let remote = remote(
        client
            .procedures()
            .fail(&args("forbidden"), &[])
            .await
            .unwrap_err(),
    );
    assert_eq!(remote.1.code, "FORBIDDEN");
    assert_eq!(remote.1.details, plain(Some(details())));
}

#[tokio::test]
async fn an_error_without_details_reads_none() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let remote = remote(
        client
            .procedures()
            .fail(&args("plain"), &[])
            .await
            .unwrap_err(),
    );
    assert_eq!(remote.1.details, None);
}

#[tokio::test]
async fn internal_errors_and_oversized_details_carry_none() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let internal = remote(
        client
            .procedures()
            .fail(&args("internal"), &[])
            .await
            .unwrap_err(),
    );
    assert_eq!(internal.1.code, "INTERNAL_ERROR");
    assert_eq!(internal.1.message, "internal error");
    assert_eq!(internal.1.details, None);
    let big = remote(
        client
            .procedures()
            .fail(&args("big"), &[])
            .await
            .unwrap_err(),
    );
    assert_eq!(big.1.details, None);
}

async fn terminal_error(
    transport: SubscriptionTransport,
) -> (u16, cratestack::CratestackErrorResponse) {
    let client = spawn(transport).await;
    let mut subscription = client
        .procedures()
        .ticks(&ticks_args("validation"))
        .await
        .unwrap();
    while let Some(item) = subscription.recv().await {
        if let Err(error) = item {
            return remote(error);
        }
    }
    panic!("the subscription ended without its error");
}

#[tokio::test]
async fn a_stream_terminal_error_carries_its_details_over_sse() {
    let remote = terminal_error(SubscriptionTransport::Sse).await;
    assert_eq!(remote.1.details, plain(Some(details())));
}

#[tokio::test]
async fn a_stream_terminal_error_carries_its_details_over_cbor_seq() {
    let remote = terminal_error(SubscriptionTransport::CborSeq).await;
    assert_eq!(remote.1.details, plain(Some(details())));
}
