//! `DomainError` on the REST binding, real generated `router` on a loopback
//! listener: the decisive test is a raw HTTP call, whose status and body must
//! be the application's exactly, byte for byte, with no envelope around it.
//! The real generated Rust client then reads the same answer, unary and as
//! the terminal error of a subscription, as `ClientError::Domain`, and an
//! idempotent retry replays it unchanged. The RPC half is
//! `domain_errors_rpc.rs`.

mod domain_errors_support;
#[path = "compact_support/idempotency.rs"]
mod idempotency_store;

mod server {
    cratestack::include_server_schema!("tests/fixtures/domain_errors_rest.cstack", db = None);
}

mod client {
    cratestack::include_client_schema!("tests/fixtures/domain_errors_rest.cstack");
}

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use cratestack::axum::extract::Request;
use cratestack::axum::middleware::{Next, from_fn};
use cratestack::{CratestackCodec, CratestackContext, CratestackError, SubscriptionStream};
use cratestack_client_rust::{
    CborCodec, ClientConfig, ClientError, CratestackClient, SubscriptionTransport,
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

fn router() -> cratestack::axum::Router {
    srv::axum::router(
        srv::Cratestack::builder().build(),
        Registry,
        (),
        cratestack_codec_cbor::CborCodec,
        Anyone,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    )
}

type Client = client::cratestack_schema::client::Client<CborCodec>;

async fn spawn(transport: SubscriptionTransport) -> Client {
    let addr = serve(router()).await;
    let base = reqwest::Url::parse(&format!("http://{addr}")).unwrap();
    let config = ClientConfig::new(base).with_subscription_transport(transport);
    Client::new(CratestackClient::new(config, CborCodec))
}

/// A raw `POST /$procs/send`, as any HTTP client sends it.
async fn post(addr: std::net::SocketAddr, kind: &str, key: Option<&str>) -> reqwest::Response {
    let body = cratestack_codec_cbor::CborCodec
        .encode(&serde_json::json!({ "args": { "kind": kind } }))
        .unwrap();
    let mut request = reqwest::Client::new()
        .post(format!("http://{addr}/$procs/send"))
        .header("content-type", "application/cbor")
        .header("accept", "application/cbor")
        .header("authorization", "Bearer t");
    if let Some(key) = key {
        request = request.header("idempotency-key", key);
    }
    request
        .body(body)
        .send()
        .await
        .expect("the HTTP round trip")
}

fn header(response: &reqwest::Response, name: &str) -> Option<String> {
    let value = response.headers().get(name)?;
    Some(value.to_str().ok()?.to_owned())
}

/// The decisive test: status and bytes exactly the application's.
async fn assert_raw_gone(response: reqwest::Response) {
    assert_eq!(response.status().as_u16(), 410);
    assert_eq!(
        header(&response, "content-type").as_deref(),
        Some("application/json")
    );
    assert_eq!(
        header(&response, "cratestack-domain-error").as_deref(),
        Some(CODE)
    );
    assert_eq!(header(&response, "retry-after").as_deref(), Some("120"));
    let bytes = response.bytes().await.expect("the body");
    assert_eq!(
        bytes.as_ref(),
        BODY.as_bytes(),
        "the body must be passed through unchanged"
    );
}

#[tokio::test]
async fn a_procedure_answers_the_application_status_and_body_byte_for_byte() {
    let addr = serve(router()).await;
    assert_raw_gone(post(addr, "gone", None).await).await;
    let plain = post(addr, "bad_gateway", None).await;
    assert_eq!(plain.status().as_u16(), 502);
    assert_eq!(
        header(&plain, "content-type").as_deref(),
        Some("text/plain")
    );
    assert_eq!(plain.bytes().await.unwrap().as_ref(), b"upstream down");
}

#[tokio::test]
async fn the_generated_client_reads_a_domain_error() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let args = client::cratestack_schema::procedures::send::Args {
        args: client::cratestack_schema::Args {
            kind: "gone".into(),
        },
    };
    let error = client.procedures().send(&args, &[]).await.unwrap_err();
    assert!(matches!(error, ClientError::Domain(_)), "{error:?}");
    assert_gone(error.domain_error());
    assert!(!format!("{error} {error:?}").contains("24 hours"));
}

#[tokio::test]
async fn an_ordinary_error_keeps_the_envelope() {
    let client = spawn(SubscriptionTransport::Sse).await;
    let args = client::cratestack_schema::procedures::send::Args {
        args: client::cratestack_schema::Args { kind: "x".into() },
    };
    let error = client.procedures().send(&args, &[]).await.unwrap_err();
    assert_eq!(
        error.remote_error().expect("an envelope").code,
        "VALIDATION_ERROR"
    );
    assert!(error.domain_error().is_none());
}

async fn terminal_error(transport: SubscriptionTransport) -> ClientError {
    let client = spawn(transport).await;
    let args = client::cratestack_schema::procedures::ticks::Args {
        args: client::cratestack_schema::Args {
            kind: "gone".into(),
        },
    };
    let mut subscription = client.procedures().ticks(&args).await.unwrap();
    while let Some(item) = subscription.recv().await {
        if let Err(error) = item {
            return error;
        }
    }
    panic!("the subscription ended without its error");
}

#[tokio::test]
async fn a_stream_terminal_error_is_a_domain_error_over_sse_and_cbor_seq() {
    for transport in [SubscriptionTransport::Sse, SubscriptionTransport::CborSeq] {
        assert_gone(terminal_error(transport).await.domain_error());
    }
}

#[tokio::test]
async fn an_idempotent_retry_replays_the_domain_error_unchanged() {
    let executed = Arc::new(AtomicUsize::new(0));
    let counter = executed.clone();
    let router = router()
        .layer(from_fn(move |request: Request, next: Next| {
            let counter = counter.clone();
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                next.run(request).await
            }
        }))
        .layer(
            cratestack_axum::idempotency::IdempotencyLayer::new(
                Arc::new(idempotency_store::InMemoryIdempotencyStore::default()),
                std::time::Duration::from_secs(3600),
            )
            .with_principal_fingerprint(|_| "domain-test-principal".to_owned()),
        );
    let addr = serve(router).await;
    assert_raw_gone(post(addr, "gone", Some("key-1")).await).await;
    assert_raw_gone(post(addr, "gone", Some("key-1")).await).await;
    assert_eq!(executed.load(Ordering::SeqCst), 1, "the retry is a replay");
}
